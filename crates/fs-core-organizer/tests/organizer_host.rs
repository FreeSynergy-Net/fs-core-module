//! Rows of the host of the linked modules: the set starts in needs order, every module is judged by the host's handshake, one refused
//! level stops the whole set, and a stopped host ends every serving loop cleanly.

#![cfg(unix)]

mod linked_fakes;

use fs_core_module::run::{EnsureError, Levels};
use fs_core_organizer::{FolderRule, HostRefused, LinkedHost, Serves};
use fs_core_value::CheckedName as _;
use linked_fakes::{Quiet, Rule, Stamper, data_root, module, module_folder, name};

fn boxed(key: &str, needs: &[&str], level: u32) -> Box<dyn Serves<()>> {
    Box::new(module(key, needs, level))
}

fn start(organizers: Vec<Box<dyn Serves<()>>>) -> Result<LinkedHost, HostRefused> {
    let root = data_root();
    let rule = FolderRule {
        node: fs_os_unix_peer::this_node(),
        data_root: root.path(),
    };
    LinkedHost::start(
        organizers,
        &|name| module_folder(root.path(), name),
        &rule,
        &|| Rule,
        &|| Box::new(Quiet),
        &Stamper,
        Levels::default(),
    )
}

#[test]
fn organizer_host_starts_the_set_in_needs_order_and_keeps_the_levels() {
    let host = start(vec![
        boxed("packages", &["person"], 1),
        boxed("person", &[], 1),
    ])
    .unwrap();
    assert_eq!(host.names(), ["person", "packages"]);
    assert_eq!(host.level(&name("person")), Some(1));
    assert_eq!(host.level(&name("packages")), Some(1));
    assert_eq!(host.level(&name("unknown")), None);
    assert_eq!(host.stop(), (2, 0));
}

#[test]
fn organizer_host_one_refused_level_stops_the_whole_set() {
    let refused = start(vec![
        boxed("person", &[], 1),
        boxed("packages", &["person"], 0),
    ])
    .err()
    .unwrap();
    let HostRefused::Handshake { name: who, why } = refused else {
        panic!("a handshake refusal was expected");
    };
    assert_eq!(who.as_str(), "packages");
    assert_eq!(
        why,
        EnsureError::VersionTooOld {
            said: 0,
            minimum: 1
        }
    );
}

#[test]
fn organizer_host_a_set_without_order_starts_nothing() {
    let refused = start(vec![boxed("one", &["two"], 1), boxed("two", &["one"], 1)])
        .err()
        .unwrap();
    assert!(matches!(refused, HostRefused::Link(_)));
}

#[test]
fn organizer_host_a_module_is_reached_through_its_client() {
    let mut host = start(vec![boxed("person", &[], 1)]).unwrap();
    assert!(host.client(&name("person")).is_some());
    assert!(host.client(&name("nobody")).is_none());
    assert_eq!(host.stop(), (1, 0));
}
