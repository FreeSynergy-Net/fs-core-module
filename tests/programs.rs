//! Rows of the declared programs: the pure function from (folder name, text) pairs to sorted names, and its refusals.
//!
//! Pattern: Conformance rows - one test per rule, on plain text; no file is read.

use fs_core_module::programs::{
    MAX_PROGRAMS, PROGRAM_ENTRY_MAX, ProgramsRefusal, declared_programs,
};

fn text(name: &str) -> String {
    format!(
        "format = \"fsp/1\"\nrole = \"program\"\n[program]\nname = \"{name}\"\nversion = \"0.1.0\"\ntitle = \"t\"\nicon = \"i\"\n\n[[frontend]]\nname = \"main\"\ndescription = \"main.toml\"\nstart = true\n"
    )
}

fn pairs(names: &[&str]) -> Vec<(String, String)> {
    names.iter().map(|n| ((*n).to_owned(), text(n))).collect()
}

fn names_of(entries: Vec<(String, String)>) -> Vec<String> {
    declared_programs(entries)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn two_good_programs_give_two_sorted_names() {
    assert_eq!(names_of(pairs(&["tasks", "notes"])), ["notes", "tasks"]);
}

#[test]
fn the_order_of_the_entries_does_not_change_the_list() {
    let a = names_of(pairs(&["alpha", "beta", "gamma"]));
    assert_eq!(a, names_of(pairs(&["gamma", "alpha", "beta"])));
    assert_eq!(a, names_of(pairs(&["beta", "gamma", "alpha"])));
}

#[test]
fn zero_entries_is_an_empty_list() {
    assert_eq!(names_of(Vec::new()), Vec::<String>::new());
}

#[test]
fn a_folder_with_another_case_than_the_name_is_refused() {
    let refused = declared_programs([("Notes", text("notes"))]).unwrap_err();
    assert_eq!(refused.code(), "program-name-mismatch");
}

#[test]
fn a_folder_that_is_not_the_name_is_refused() {
    let refused = declared_programs([("other", text("notes"))]).unwrap_err();
    assert!(matches!(
        refused,
        ProgramsRefusal::ProgramNameMismatch { .. }
    ));
}

#[test]
fn the_same_name_twice_is_refused() {
    let refused =
        declared_programs([("notes", text("notes")), ("notes", text("notes"))]).unwrap_err();
    assert_eq!(refused.code(), "program-twice");
}

#[test]
fn sixty_four_programs_are_accepted_and_sixty_five_refused() {
    let many = |count: usize| -> Vec<(String, String)> {
        (0..count)
            .map(|i| {
                let name = format!(
                    "program-{}",
                    char::from(b'a' + u8::try_from(i / 8).unwrap())
                ) + &format!("x{}", char::from(b'a' + u8::try_from(i % 8).unwrap()));
                (name.clone(), text(&name))
            })
            .collect()
    };
    assert_eq!(
        declared_programs(many(MAX_PROGRAMS)).unwrap().len(),
        MAX_PROGRAMS
    );
    let refused = declared_programs(many(MAX_PROGRAMS + 1)).unwrap_err();
    assert_eq!(refused.code(), "program-too-many");
}

#[test]
fn a_text_of_exactly_the_limit_is_accepted_and_one_more_is_refused() {
    let mut exact = text("notes");
    exact.push_str(&"#".repeat(PROGRAM_ENTRY_MAX - exact.len()));
    assert_eq!(exact.len(), PROGRAM_ENTRY_MAX);
    assert_eq!(
        declared_programs([("notes", exact.as_str())])
            .unwrap()
            .len(),
        1
    );
    exact.push('#');
    let refused = declared_programs([("notes", exact.as_str())]).unwrap_err();
    assert_eq!(refused.code(), "program-entry-too-large");
}

#[test]
fn one_syntax_error_refuses_the_whole_call() {
    let mut entries = pairs(&["alpha", "beta"]);
    entries.push(("broken".to_owned(), "not a program file".to_owned()));
    let refused = declared_programs(entries).unwrap_err();
    assert_eq!(refused.code(), "fsp-syntax");
}

#[test]
fn a_hostile_folder_name_never_shows_raw() {
    let folder = "a/../\u{1b}[31m\nevil\u{202E}";
    for refused in [
        declared_programs([(folder, text("notes"))]).unwrap_err(),
        declared_programs([(folder, "bad".to_owned())]).unwrap_err(),
        declared_programs([(folder, "x".repeat(PROGRAM_ENTRY_MAX + 1))]).unwrap_err(),
    ] {
        let shown = refused.to_string();
        assert!(
            shown.contains("evil"),
            "the name is still readable: {shown}"
        );
        assert!(
            !shown.chars().any(|c| c.is_control() || c == '\u{202E}'),
            "{shown:?}"
        );
    }
}
