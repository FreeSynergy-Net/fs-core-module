//! Rows of the installed list as a registry list: the live view, the entry log, replaced and removed modules, the update hook input and the declared forms.
//!
//! Pattern: Conformance rows - one test per rule; the folders are made in a private temporary folder under the target folder of the build.

#![cfg(unix)]

mod support;

use std::path::Path;

use fs_core_module::installed::{Cause, FormsRefusal, Installed, PackageRefusal};
use fs_core_module::update::ModuleFact;
use fs_core_registry::Action;
use fs_core_registry::live::ViewEventKind;
use support::{module, name, scratch};

fn open(root: &Path) -> Installed {
    Installed::open(root, 1).unwrap()
}

/// I-9: the list is a registry list: a revision, an entry log, and a live view that tells readers when it changes; a read that changes
/// nothing changes nothing.
#[test]
fn i9_the_list_is_a_registry_list_with_a_live_view() {
    let dir = scratch();
    module(dir.path(), "tasks", "1.0.0", None);
    let mut installed = open(dir.path());
    let view = installed.view();
    let events = view.subscribe();
    let first = view.read(1).unwrap();
    assert_eq!(first.value.len(), 1);
    assert_eq!(installed.revision(), 1);
    assert_eq!(installed.refresh(2), Ok(0), "nothing changed");
    assert!(events.try_recv().is_err());
    module(dir.path(), "notes", "0.1.0", None);
    assert_eq!(installed.refresh(3), Ok(1));
    assert_eq!(events.try_recv().unwrap().kind, ViewEventKind::Changed);
    let second = view.read(3).unwrap();
    assert_eq!(second.value.len(), 2);
    assert_eq!(
        first.value.len(),
        1,
        "a read taken earlier stays what it was"
    );
    assert!(second.revision > first.revision);
    let log: Vec<_> = installed
        .log()
        .map(|l| (l.action, l.key.clone(), l.at_ms))
        .collect();
    assert_eq!(
        log,
        [
            (Action::Registered, "tasks".to_owned(), Some(1)),
            (Action::Registered, "notes".to_owned(), Some(3)),
        ]
    );
}

/// I-10: a removed module and a module with a new version are seen at the next read: removed (log), replaced (removed then registered).
#[test]
fn i10_a_removed_and_an_updated_module_are_seen() {
    let dir = scratch();
    module(dir.path(), "tasks", "1.0.0", None);
    module(dir.path(), "notes", "0.1.0", None);
    let mut installed = open(dir.path());
    std::fs::remove_dir_all(dir.path().join("notes")).unwrap();
    std::fs::write(
        dir.path().join("tasks/module.toml"),
        "name = \"tasks\"\nversion = \"1.1.0\"\n",
    )
    .unwrap();
    assert_eq!(installed.refresh(9), Ok(2));
    let list: Vec<_> = installed
        .list()
        .map(|m| (m.name.to_string(), m.version.clone()))
        .collect();
    assert_eq!(list, [("tasks".to_owned(), "1.1.0".to_owned())]);
    let actions: Vec<_> = installed
        .log()
        .skip(2)
        .map(|l| (l.action, l.key.clone()))
        .collect();
    assert_eq!(
        actions,
        [
            (Action::Removed, "notes".to_owned()),
            (Action::Removed, "tasks".to_owned()),
            (Action::Registered, "tasks".to_owned()),
        ]
    );
}

/// I-11: the update hook gets its facts from the list: a name and the service file of every module.
#[test]
fn i11_the_update_hook_input_comes_from_the_list() {
    let dir = scratch();
    module(dir.path(), "tasks", "1.0.0", None);
    let facts = open(dir.path()).facts();
    assert_eq!(
        facts,
        [ModuleFact {
            name: "tasks".to_owned(),
            service: Some(dir.path().join("tasks/service")),
        }]
    );
}

/// I-12: the declared forms come from the package data; none without a forms file; read again every time.
#[test]
fn i12_the_declared_forms_come_from_the_package_data() {
    let dir = scratch();
    let forms = "[[form]]\nname = \"task\"\nversion = \"1.0.0\"\n\n[[form]]\nname = \"task-list\"\nversion = \"2.1.0\"\n";
    let home = module(dir.path(), "tasks", "1.0.0", Some(forms));
    module(dir.path(), "notes", "0.1.0", None);
    let installed = open(dir.path());
    let declared = installed.declared_forms(&name("tasks")).unwrap();
    assert_eq!(
        declared
            .iter()
            .map(|f| (f.name.as_str(), f.version.as_str()))
            .collect::<Vec<_>>(),
        [("task", "1.0.0"), ("task-list", "2.1.0")]
    );
    assert_eq!(installed.declared_forms(&name("notes")), Ok(Vec::new()));
    assert_eq!(
        installed.declared_forms(&name("absent")),
        Err(FormsRefusal::NotInstalled)
    );
    std::fs::write(
        home.join("forms.toml"),
        "[[form]]\nname = \"changed\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    assert_eq!(
        installed.declared_forms(&name("tasks")).unwrap()[0].name,
        "changed"
    );
}

/// I-12b: the forms text is the file as read; empty without a forms file; a module that is not installed is refused.
#[test]
fn i12b_the_forms_text_is_the_file_as_read() {
    let dir = scratch();
    let forms = "[[form]]\nname = \"task\"\nversion = \"1.0.0\"\n";
    module(dir.path(), "tasks", "1.0.0", Some(forms));
    module(dir.path(), "notes", "0.1.0", None);
    let installed = open(dir.path());
    assert_eq!(
        installed.forms_text(&name("tasks")).unwrap(),
        forms.as_bytes()
    );
    assert_eq!(installed.forms_text(&name("notes")), Ok(Vec::new()));
    assert_eq!(
        installed.forms_text(&name("absent")),
        Err(FormsRefusal::NotInstalled)
    );
}

/// I-13: a forms file with a flaw is refused with its word, a link in its place is never followed.
#[test]
fn i13_a_flawed_forms_file_is_refused() {
    let dir = scratch();
    let home = module(dir.path(), "tasks", "1.0.0", Some(""));
    let installed = open(dir.path());
    let refused = |text: &str| {
        std::fs::write(home.join("forms.toml"), text).unwrap();
        installed.declared_forms(&name("tasks"))
    };
    let package = |p| Err(FormsRefusal::Package(p));
    assert_eq!(
        refused("[[form]]\nname = \"a\"\nversion = \"1\"\ncolor = \"x\"\n"),
        package(PackageRefusal::UnknownKey)
    );
    assert_eq!(
        refused("[[form]]\nname = \"A\"\nversion = \"1\"\n"),
        package(PackageRefusal::BadName)
    );
    assert_eq!(
        refused("[[form]]\nname = \"a\"\n"),
        package(PackageRefusal::Missing)
    );
    assert_eq!(
        refused("[[form]]\nname = \"a\"\nversion = 1\n"),
        package(PackageRefusal::WrongType)
    );
    assert_eq!(
        refused(
            "[[form]]\nname = \"a\"\nversion = \"1\"\n[[form]]\nname = \"a\"\nversion = \"2\"\n"
        ),
        package(PackageRefusal::Forms)
    );
    assert_eq!(refused("form = 3\n"), package(PackageRefusal::WrongType));
    assert_eq!(refused("= ="), package(PackageRefusal::Syntax));
    std::fs::remove_file(home.join("forms.toml")).unwrap();
    std::os::unix::fs::symlink(
        dir.path().join("tasks/module.toml"),
        home.join("forms.toml"),
    )
    .unwrap();
    assert_eq!(
        installed.declared_forms(&name("tasks")),
        Err(FormsRefusal::Folder(Cause::NotAFile))
    );
}

/// I-14: an entry the registry refuses is not lost silently: a writer the write rule does not name gets every add and every removal
/// refused, and each one is in `skipped()` with the registry's refusal code; the list stays as it was.
#[test]
fn i14_an_entry_the_registry_refuses_is_reported() {
    let dir = scratch();
    module(dir.path(), "tasks", "1.0.0", None);
    module(dir.path(), "notes", "0.1.0", None);
    let mut installed = open(dir.path());
    // replace one (remove then add refused), remove one (refused) and add one (refused)
    std::fs::write(
        dir.path().join("tasks/module.toml"),
        "name = \"tasks\"\nversion = \"1.1.0\"\n",
    )
    .unwrap();
    std::fs::remove_dir_all(dir.path().join("notes")).unwrap();
    module(dir.path(), "extra", "0.2.0", None);
    assert_eq!(installed.refresh_as("intruder", 5), Ok(0));
    let refused: Vec<_> = installed
        .skipped()
        .iter()
        .map(|s| (s.folder.as_str(), s.cause))
        .collect();
    assert_eq!(
        refused,
        [
            ("notes", "registry-write-not-allowed"),
            ("extra", "registry-write-not-allowed"),
            ("tasks", "registry-write-not-allowed"),
        ]
    );
    let list: Vec<_> = installed
        .list()
        .map(|m| (m.name.to_string(), m.version.clone()))
        .collect();
    assert_eq!(
        list,
        [
            ("notes".to_owned(), "0.1.0".to_owned()),
            ("tasks".to_owned(), "1.0.0".to_owned())
        ]
    );
    // the host itself still writes, and the report is gone
    assert_eq!(installed.refresh(6), Ok(3));
    assert_eq!(installed.skipped(), []);
}
