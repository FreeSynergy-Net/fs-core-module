//! Rows of the programs listed by `Installed` next to the modules: read through the judged handle, skipped ones reported.
//!
//! Pattern: Conformance rows - folders are made in a private temporary folder under the target folder of the build.

#![cfg(unix)]

mod support;

use fs_core_module::installed::{Installed, ProgramsListRefusal};
use fs_core_module::programs::ProgramsRefusal;
use support::{module, scratch};

fn program(root: &std::path::Path, folder: &str, declared: &str) {
    let home = root.join(folder);
    std::fs::create_dir(&home).unwrap();
    std::fs::write(
        home.join("program.toml"),
        format!(
            "format = \"fsp/1\"\nrole = \"program\"\n[program]\nname = \"{declared}\"\nversion = \"0.1.0\"\ntitle = \"t\"\nicon = \"i\"\n\n[[frontend]]\nname = \"main\"\ndescription = \"main.toml\"\nstart = true\n"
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

fn many(count: usize, bad: usize) -> tempfile::TempDir {
    let dir = scratch();
    for index in 0..count {
        let name = format!(
            "p{}x{}",
            char::from(b'a' + u8::try_from(index / 8).unwrap()),
            index % 8
        );
        program(dir.path(), &name, if index < bad { "other" } else { &name });
    }
    dir
}

#[test]
fn sixty_four_program_folders_are_listed() {
    let dir = many(64, 3);
    let found = Installed::open(dir.path(), 1).unwrap().programs().unwrap();
    assert_eq!(found.names.len() + found.skipped.len(), 64);
}

#[test]
fn sixty_five_program_folders_are_refused_and_skipped_ones_count() {
    for bad in [0, 65] {
        let dir = many(65, bad);
        let refused = Installed::open(dir.path(), 1)
            .unwrap()
            .programs()
            .unwrap_err();
        assert_eq!(
            refused,
            ProgramsListRefusal::Programs(ProgramsRefusal::ProgramTooMany)
        );
    }
}
