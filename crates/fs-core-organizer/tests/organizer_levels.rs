//! Rows of the levels of a linked module: the host's handshake (the same function as for a separate module) runs over the in-process
//! pair and judges the level the made module says: right, too old, too new.

#![cfg(unix)]

mod linked_fakes;

use std::path::PathBuf;

use fs_core_module::run::{EnsureError, Levels, handshake};
use fs_core_organizer::{Start, link};
use linked_fakes::{Quiet, Rule, Stamper, module, name};

fn shaken(level: u32) -> Result<u32, EnsureError> {
    let start = Start {
        name: name("tasks"),
        folder: PathBuf::from("tasks-folder"),
    };
    let linked = link(&module("tasks", &[], level), &start, Rule, Box::new(Quiet))
        .expect("the module links");
    let result = handshake(linked.link, &name("tasks"), &Stamper, Levels::default());
    let said = result.map(|connected| connected.level);
    // the connection (and so the serving thread) ends when the connected client is dropped
    let _ = linked.served.join();
    said
}

#[test]
fn organizer_levels_a_linked_module_at_the_right_level_is_accepted() {
    assert_eq!(shaken(1).unwrap(), 1);
}

#[test]
fn organizer_levels_a_linked_module_that_is_too_old_is_refused() {
    assert_eq!(
        shaken(0).err(),
        Some(EnsureError::VersionTooOld {
            said: 0,
            minimum: 1
        })
    );
}

#[test]
fn organizer_levels_a_linked_module_that_is_too_new_is_refused() {
    assert_eq!(
        shaken(2).err(),
        Some(EnsureError::VersionTooNew {
            said: 2,
            maximum: 1
        })
    );
}
