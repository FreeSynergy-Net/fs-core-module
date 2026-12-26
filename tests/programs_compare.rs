//! Rows of the comparison of the installed programs with the declared programs.
//!
//! Pattern: Conformance rows - plain lists in, the difference out; the two lists are compared, never merged.

use fs_core_module::programs::compare_programs;
use fs_core_value::{CheckedName as _, ProgramName};

fn list(names: &[&str]) -> Vec<ProgramName> {
    names
        .iter()
        .map(|n| ProgramName::parse(n).unwrap())
        .collect()
}

#[test]
fn an_extra_installed_program_is_named_and_not_clean() {
    let difference = compare_programs(&list(&["notes", "spy"]), &list(&["notes"]));
    assert!(!difference.is_clean());
    assert_eq!(difference.installed_only, list(&["spy"]));
    assert_eq!(difference.declared_only, list(&[]));
}

#[test]
fn a_declared_program_that_is_not_installed_is_named() {
    let difference = compare_programs(&list(&["notes"]), &list(&["notes", "tasks"]));
    assert!(!difference.is_clean());
    assert_eq!(difference.declared_only, list(&["tasks"]));
    assert_eq!(difference.installed_only, list(&[]));
}

#[test]
fn equal_lists_are_clean_in_any_order() {
    assert!(compare_programs(&list(&["a1", "b1"]), &list(&["b1", "a1"])).is_clean());
    assert!(compare_programs(&[], &[]).is_clean());
}
