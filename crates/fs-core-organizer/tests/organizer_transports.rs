//! One row set, two transports: the same module handler (made by the same organizer) is judged by the host's handshake over the in-process
//! pair and over a real listening socket; the answers must be the same. Linked and separate differ only in the transport.

#![cfg(unix)]

mod linked_fakes;

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

use fs_connection_local::{CallError, Client, Signed, accept, serve};
use fs_core_module::run::{EnsureError, Levels, handshake};
use fs_core_organizer::{Serves, Start, link};
use linked_fakes::{Quiet, Rule, Stamper, module, name};

fn start() -> Start {
    Start {
        name: name("tasks"),
        folder: PathBuf::from("tasks-folder"),
    }
}

/// The handshake over the in-process pair.
fn over_the_pair(level: u32) -> Result<u32, EnsureError> {
    let linked = link(
        &module("tasks", &[], level),
        &start(),
        Rule,
        Box::new(Quiet),
    )
    .expect("the module links");
    let said = handshake(linked.link, &name("tasks"), &Stamper, Levels::default())
        .map(|connected| connected.level);
    let _ = linked.served.join();
    said
}

/// The handshake over a listening socket in a private folder: the same organizer, the same handler, the accept and serve of a separate module.
fn over_a_socket(level: u32) -> Result<u32, EnsureError> {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder in the target");
    let path = dir.path().join("module.sock");
    let listener = UnixListener::bind(&path).expect("the socket binds");
    let organizer = module("tasks", &[], level);
    let handler = organizer.make(&start()).expect("the organizer makes");
    let served = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the host accepts");
        let mut link = fs_os_unix_peer::local_link(stream);
        let accepted = accept(&link).expect("the peer is measured");
        serve(&mut link, &accepted, &Rule, &*handler, &Quiet)
    });
    let client =
        fs_os_unix_peer::local_link(UnixStream::connect(&path).expect("the client connects"));
    let said = handshake(client, &name("tasks"), &Stamper, Levels::default())
        .map(|connected| connected.level);
    let _ = served.join();
    said
}

#[test]
fn organizer_transports_right_level_is_accepted_the_same_over_both() {
    assert_eq!(over_the_pair(1), over_a_socket(1));
    assert_eq!(over_a_socket(1).unwrap(), 1);
}

#[test]
fn organizer_transports_too_old_is_refused_the_same_over_both() {
    assert_eq!(over_the_pair(0), over_a_socket(0));
    assert_eq!(
        over_a_socket(0).err(),
        Some(EnsureError::VersionTooOld {
            said: 0,
            minimum: 1
        })
    );
}

#[test]
fn organizer_transports_too_new_is_refused_the_same_over_both() {
    assert_eq!(over_the_pair(2), over_a_socket(2));
    assert_eq!(
        over_a_socket(2).err(),
        Some(EnsureError::VersionTooNew {
            said: 2,
            maximum: 1
        })
    );
}

/// The host's caller check, asked over a transport: a call with no stamp and a call with the stamp of another connection.
fn callers(
    client: Client<fs_core_os::Link>,
) -> (Result<Vec<u8>, CallError>, Result<Vec<u8>, CallError>) {
    let mut client = client;
    let none = client.call(None, b"any".to_vec());
    let other = Signed {
        bytes: vec![0xAA; 16],
        signature: [0; 64],
    };
    let foreign = client.call(Some(other), b"any".to_vec());
    (none, foreign)
}

fn callers_over_the_pair() -> (Result<Vec<u8>, CallError>, Result<Vec<u8>, CallError>) {
    let linked =
        link(&module("tasks", &[], 1), &start(), Rule, Box::new(Quiet)).expect("the module links");
    let result = callers(Client::connect(linked.link).expect("the hello is read"));
    let _ = linked.served.join();
    result
}

fn callers_over_a_socket() -> (Result<Vec<u8>, CallError>, Result<Vec<u8>, CallError>) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder in the target");
    let path = dir.path().join("module.sock");
    let listener = UnixListener::bind(&path).expect("the socket binds");
    let handler = module("tasks", &[], 1)
        .make(&start())
        .expect("the organizer makes");
    let served = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the host accepts");
        let mut link = fs_os_unix_peer::local_link(stream);
        let accepted = accept(&link).expect("the peer is measured");
        serve(&mut link, &accepted, &Rule, &*handler, &Quiet)
    });
    let client =
        fs_os_unix_peer::local_link(UnixStream::connect(&path).expect("the client connects"));
    let result = callers(Client::connect(client).expect("the hello is read"));
    let _ = served.join();
    result
}

#[test]
fn organizer_transports_a_call_without_a_stamp_is_refused_the_same_over_both() {
    let (pair, socket) = (callers_over_the_pair().0, callers_over_a_socket().0);
    assert!(matches!(pair, Err(CallError::Refused)));
    assert!(matches!(socket, Err(CallError::Refused)));
}

#[test]
fn organizer_transports_the_stamp_of_another_connection_is_refused_the_same_over_both() {
    let (pair, socket) = (callers_over_the_pair().1, callers_over_a_socket().1);
    assert!(matches!(pair, Err(CallError::Refused)));
    assert!(matches!(socket, Err(CallError::Refused)));
}
