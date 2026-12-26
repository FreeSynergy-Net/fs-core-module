//! Rows of the command declarations: the file `catalog/commands.json` of a module, read through the trusted open.
//!
//! Pattern: Conformance rows - one test per rule; the module folders are made in a private temporary folder under the target folder of the build.

#![cfg(unix)]

mod support;

use std::ffi::CString;
use std::path::Path;

use fs_core_module::declaration::{CommandDeclaration, CommandDeclarations as _};
use fs_core_module::installed::Installed;
use fs_core_value::{ActivityKind, CheckedName as _, CommandWord, ModuleName};
use support::{module, scratch};

const SAMPLE: &str = r#"{
  "catalog_version": "1.0.0",
  "commands": [
    { "access": "read", "activity": "View", "capability": "workflow.get",
      "help": { "text": "workflow.help.get", "topic": "workflow-get" },
      "label": "workflow.cmd.get", "object": "Workflow", "params": [], "reads": "get" },
    { "access": "read", "activity": "View", "capability": "workflow.list",
      "label": "workflow.cmd.list", "object": "Workflow",
      "params": [ { "hint": "h", "label": "l", "min": 1, "order": 1, "path": "limit", "type": "number" } ],
      "reads": "list" }
  ],
  "contract": "workflow"
}"#;

fn entry(capability: &str, object: &str) -> String {
    format!(r#"{{ "capability": "{capability}", "object": "{object}", "activity": "View" }}"#)
}

fn commands(entries: &[String]) -> String {
    format!(r#"{{ "commands": [ {} ] }}"#, entries.join(", "))
}

/// A module `workflow` whose `catalog/commands.json` is `text`; the opened list.
fn installed_with(root: &Path, text: &str) -> Installed {
    let home = module(root, "workflow", "1.0.0", None);
    std::fs::create_dir(home.join("catalog")).unwrap();
    std::fs::write(home.join("catalog/commands.json"), text).unwrap();
    Installed::open(root, 1).unwrap()
}

fn ask(installed: &Installed, module: &str, word: &str) -> Option<CommandDeclaration> {
    installed.declaration(
        &ModuleName::parse(module).unwrap(),
        &CommandWord::parse(word).unwrap(),
    )
}

fn kind_and_activity(found: Option<CommandDeclaration>) -> Option<(String, ActivityKind)> {
    found.map(|d| (d.kind.to_string(), d.activity))
}

#[test]
fn the_sample_gives_kind_and_activity_of_a_declared_word() {
    let dir = scratch();
    let installed = installed_with(dir.path(), SAMPLE);
    let found = ask(&installed, "workflow", "get").unwrap();
    assert_eq!(found.word.to_string(), "get");
    assert_eq!(
        kind_and_activity(Some(found)),
        Some(("Workflow".into(), ActivityKind::View))
    );
    assert!(ask(&installed, "workflow", "list").is_some());
}

#[test]
fn a_word_that_is_not_in_the_file_gives_none() {
    let dir = scratch();
    let installed = installed_with(dir.path(), SAMPLE);
    assert_eq!(ask(&installed, "workflow", "delete"), None);
}

#[test]
fn a_module_that_is_not_installed_gives_none() {
    let dir = scratch();
    let installed = installed_with(dir.path(), SAMPLE);
    assert_eq!(ask(&installed, "notes", "get"), None);
}

#[test]
fn a_symlinked_commands_file_gives_none() {
    let dir = scratch();
    let installed = installed_with(dir.path(), SAMPLE);
    let catalog = dir.path().join("workflow/catalog");
    std::fs::write(catalog.join("real.json"), SAMPLE).unwrap();
    std::fs::remove_file(catalog.join("commands.json")).unwrap();
    std::os::unix::fs::symlink(catalog.join("real.json"), catalog.join("commands.json")).unwrap();
    assert_eq!(ask(&installed, "workflow", "get"), None);
}

#[test]
fn a_pipe_named_commands_json_gives_none_without_waiting() {
    let dir = scratch();
    let installed = installed_with(dir.path(), SAMPLE);
    let path = dir.path().join("workflow/catalog/commands.json");
    std::fs::remove_file(&path).unwrap();
    let c_path = CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: `c_path` is a valid NUL-terminated path that lives for the whole call.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    assert_eq!(ask(&installed, "workflow", "get"), None);
}

#[test]
fn a_file_of_one_byte_over_the_limit_gives_none_and_the_limit_itself_is_read() {
    let dir = scratch();
    let padding = |total: usize| {
        let mut text = commands(&[entry("workflow.get", "Workflow")]);
        text.push_str(&" ".repeat(total - text.len()));
        text
    };
    let installed = installed_with(dir.path(), &padding(64 * 1024));
    assert!(ask(&installed, "workflow", "get").is_some());
    let file = dir.path().join("workflow/catalog/commands.json");
    std::fs::write(&file, padding(64 * 1024 + 1)).unwrap();
    assert_eq!(ask(&installed, "workflow", "get"), None);
}

#[test]
fn a_capability_twice_refuses_the_whole_file() {
    let dir = scratch();
    let text = commands(&[
        entry("workflow.get", "Workflow"),
        entry("workflow.list", "Workflow"),
        entry("workflow.get", "Workflow"),
    ]);
    let installed = installed_with(dir.path(), &text);
    assert_eq!(ask(&installed, "workflow", "get"), None);
    assert_eq!(ask(&installed, "workflow", "list"), None);
}

#[test]
fn a_bad_capability_or_entry_is_left_out_and_the_others_stay() {
    let dir = scratch();
    let text = commands(&[
        entry("workflow", "Workflow"),
        entry("workflow.a.b", "Workflow"),
        entry("notes.get", "Workflow"),
        entry("workflow.Bad", "Workflow"),
        entry("workflow.get", "not a kind"),
        r#"{ "capability": "workflow.view", "object": "Workflow" }"#.to_owned(),
        entry("workflow.list", "Workflow"),
    ]);
    let installed = installed_with(dir.path(), &text);
    for word in ["get", "view", "a", "bad"] {
        assert_eq!(ask(&installed, "workflow", word), None, "{word}");
    }
    assert!(ask(&installed, "workflow", "list").is_some());
}

#[test]
fn text_that_is_not_json_or_has_no_commands_array_gives_none() {
    let dir = scratch();
    let installed = installed_with(dir.path(), "commands: []");
    assert_eq!(ask(&installed, "workflow", "get"), None);
    let file = dir.path().join("workflow/catalog/commands.json");
    std::fs::write(&file, r#"{ "commands": {} }"#).unwrap();
    assert_eq!(ask(&installed, "workflow", "get"), None);
}

#[test]
fn extra_fields_are_ignored() {
    let dir = scratch();
    let text = r#"{ "extra": 1, "commands": [ { "capability": "workflow.get", "object": "Workflow",
        "activity": "View", "access": 7, "reads": null, "label": [], "help": "x", "params": "y", "more": {} } ] }"#;
    let installed = installed_with(dir.path(), text);
    assert!(ask(&installed, "workflow", "get").is_some());
}

fn entry_with(capability: &str, activity: &str) -> String {
    format!(r#"{{ "capability": "{capability}", "object": "Workflow", "activity": "{activity}" }}"#)
}

#[test]
fn an_unknown_activity_word_leaves_the_entry_out_and_the_others_stay() {
    let dir = scratch();
    let text = commands(&[
        entry_with("workflow.get", "view"),
        entry_with("workflow.list", "Viewing"),
        r#"{ "capability": "workflow.show", "object": "Workflow", "activity": 7 }"#.to_owned(),
        entry_with("workflow.find", "Read"),
    ]);
    let installed = installed_with(dir.path(), &text);
    for word in ["get", "list", "show"] {
        assert_eq!(ask(&installed, "workflow", word), None, "{word}");
    }
    assert_eq!(
        ask(&installed, "workflow", "find").map(|d| d.activity),
        Some(ActivityKind::Read)
    );
}

#[test]
fn every_word_of_the_closed_list_is_read_through_a_file() {
    let dir = scratch();
    let words: Vec<String> = (0..ActivityKind::ALL.len())
        .map(|index| format!("word{}", char::from(b'a' + u8::try_from(index).unwrap())))
        .collect();
    let entries: Vec<String> = ActivityKind::ALL
        .iter()
        .zip(&words)
        .map(|(kind, word)| entry_with(&format!("workflow.{word}"), kind.as_str()))
        .collect();
    assert_eq!(entries.len(), 17);
    let installed = installed_with(dir.path(), &commands(&entries));
    for (kind, word) in ActivityKind::ALL.iter().zip(&words) {
        assert_eq!(
            ask(&installed, "workflow", word).map(|d| d.activity),
            Some(*kind),
            "{word}"
        );
    }
}
