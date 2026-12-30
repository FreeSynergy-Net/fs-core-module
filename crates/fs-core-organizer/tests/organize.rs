//! Row: the contract is object safe, and a refusal is an answer.

#![cfg(unix)]

use fs_core_organizer::{LinkedHost, Organize, StartRefused};
use fs_core_value::{CheckedName, ProgramName};

/// Knows one program and starts nothing for it.
struct One;

impl Organize for One {
    fn start(&self, program: &ProgramName) -> Result<LinkedHost, StartRefused> {
        if program.as_str() == "calendars" {
            Ok(LinkedHost::empty())
        } else {
            Err(StartRefused::UnknownProgram)
        }
    }
}

fn name(text: &str) -> ProgramName {
    ProgramName::parse(text).expect("a test name is a kebab word")
}

#[test]
fn a_trait_object_starts_a_known_program_and_refuses_an_unknown_one_as_an_answer() {
    let organizer: &dyn Organize = &One;
    let host = organizer
        .start(&name("calendars"))
        .expect("a known program starts");
    assert_eq!(host.names(), Vec::<&str>::new());
    assert!(matches!(
        organizer.start(&name("notes")),
        Err(StartRefused::UnknownProgram)
    ));
}
