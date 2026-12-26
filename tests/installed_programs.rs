//! Rows of the programs listed by `Installed` next to the modules: read through the judged handle, skipped ones reported.
//!
//! Pattern: Conformance rows - folders are made in a private temporary folder under the target folder of the build.

#![cfg(unix)]

mod support;

use fs_core_module::installed::Installed;
use support::{module, scratch};

fn program(root: &std::path::Path, folder: &str, declared: &str) {
    let home = root.join(folder);
    std::fs::create_dir(&home).unwrap();
    std::fs::write(
        home.join("program.toml"),
        format!(
            "format = \"fs-program/1\"\n[program]\nname = \"{declared}\"\nversion = \"0.1.0\"\ntitle = \"t\"\nicon = \"i\"\n\n[[frontend]]\nname = \"main\"\ndescription = \"main.toml\"\nstart = true\n"
        ),
    )
    .unwrap();
}

#[test]
fn programs_are_listed_sorted_next_to_modules_and_a_bad_one_is_skipped() {
    let dir = scratch();
    module(dir.path(), "tasks-module", "1.0.0", None);
    program(dir.path(), "tasks", "tasks");
    program(dir.path(), "notes", "notes");
    program(dir.path(), "liar", "other");
    let installed = Installed::open(dir.path(), 1).unwrap();
    let found = installed.programs().unwrap();
    let names: Vec<String> = found.names.iter().map(ToString::to_string).collect();
    assert_eq!(names, ["notes", "tasks"]);
    assert_eq!(found.skipped.len(), 1);
    assert_eq!(found.skipped[0].folder, "liar");
    assert_eq!(found.skipped[0].cause, "program-name-mismatch");
}
