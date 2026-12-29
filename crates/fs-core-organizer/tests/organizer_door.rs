//! Rows of the real door in front of a made module: the stamp is minted by the real minter for the connection and the peer the host
//! measured, and the real client of the door checks it. Over the in-process pair and over a real listening socket the result is the same:
//! the right stamp passes the handshake; no stamp, the stamp of another connection and the stamp of another process are refused.

#![cfg(unix)]

#[allow(dead_code)]
mod linked_fakes;

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use fs_connection_local::{Signed, accept, serve};
use fs_core_contract::names::HostName;
use fs_core_contract::{Acting, ConnectionId, PeerFacts};
use fs_core_door_client::DoorClient;
use fs_core_door_service::{Decider, Declined, DoorKey, MintRequest, Minter};
use fs_core_module::run::{EnsureError, Levels, Mint, handshake};
use fs_core_organizer::{Serves, Start, link};
use fs_core_os::{Link, local_link, this_node};
use fs_core_time::{BootId, Ticks, TicksSource};
use fs_core_value::{CheckedName, ModuleName, Reference};
use linked_fakes::{Quiet, module, name};

struct Clock;

impl TicksSource for Clock {
    fn read(&self) -> Option<(BootId, Ticks)> {
        Some((
            BootId::parse("test-boot").ok()?,
            Ticks::since_boot(Duration::from_secs(100)),
        ))
    }
}

struct Yes;

impl Decider for Yes {
    fn decide(&self, _: &MintRequest, _: Acting, _: u64) -> Result<(), Declined> {
        Ok(())
    }
}

/// What the stamp gets wrong, if anything.
#[derive(Clone, Copy)]
enum Fault {
    None,
    NoStamp,
    OtherConnection,
    OtherProcess,
}

/// The real minter, asked for the connection the host measured and the peer measured there.
struct DoorMint {
    minter: Minter,
    peer: PeerFacts,
    fault: Fault,
}

impl Mint for DoorMint {
    fn mint(&self, connection: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        let mut peer = self.peer;
        let mut id = *connection;
        match self.fault {
            Fault::None => {}
            Fault::NoStamp => return None,
            Fault::OtherConnection => id = [7; 16],
            Fault::OtherProcess => peer.pid += 1,
        }
        let ask = MintRequest {
            caller: Reference::parse("urn:uuid:01927f00-0000-7000-8000-0000000000a1").ok()?,
            acting: Acting::Person,
            seat: None,
            delegated: None,
            audience: HostName::parse("host-cases").ok()?,
            audiences: Vec::new(),
            home: None,
            principal: None,
            peer,
            connection: ConnectionId::from_bytes(id),
        };
        self.minter.mint(&ask, &Yes).ok()
    }
}

fn scratch() -> tempfile::TempDir {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder in the target");
    std::fs::set_permissions(
        dir.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .expect("a private folder");
    dir
}

/// A real door: the minter that signs and two clients that check (one for each end that needs an owned checker).
fn door(folder: &tempfile::TempDir) -> (Minter, DoorClient) {
    let ticks: Arc<dyn TicksSource> = Arc::new(Clock);
    let key = DoorKey::create(folder.path()).expect("the door key");
    let client = DoorClient::new(key.public(), "host-cases", Arc::clone(&ticks));
    let minter = Minter::new(key, ticks, Duration::from_secs(300), 1).expect("the minter");
    (minter, client)
}

fn start() -> Start {
    Start {
        name: name("tasks"),
        folder: PathBuf::from("tasks-folder"),
    }
}

/// What the node of this build measures of the process at the other end of `link`.
fn measured(link: &Link) -> PeerFacts {
    this_node()
        .peer()
        .peer_of(link.end())
        .expect("the peer is measured")
}

/// This process as a peer: the other end of a socket pair in this very process.
fn this_process() -> PeerFacts {
    let (one, _other) = UnixStream::pair().expect("a pair");
    measured(&local_link(one))
}

fn over_the_pair(fault: Fault) -> Result<u32, EnsureError> {
    let folder = scratch();
    let (minter, client) = door(&folder);
    let linked = link(&module("tasks", &[], 1), &start(), client, Box::new(Quiet))
        .expect("the module links");
    let mint = DoorMint {
        minter,
        peer: this_process(),
        fault,
    };
    let said = handshake(linked.link, &name("tasks"), &mint, Levels::default())
        .map(|connected| connected.level);
    let _ = linked.served.join();
    said
}

fn over_a_socket(fault: Fault) -> Result<u32, EnsureError> {
    let folder = scratch();
    let (minter, client) = door(&folder);
    let sockets = scratch();
    let path = sockets.path().join("module.sock");
    let listener = UnixListener::bind(&path).expect("the socket binds");
    let handler = Serves::<fs_core_door_client::Verified>::make(&module("tasks", &[], 1), &start())
        .expect("the organizer makes");
    let served = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the host accepts");
        let mut link = local_link(stream);
        let accepted = accept(&link).expect("the peer is measured");
        serve(&mut link, &accepted, &client, &*handler, &Quiet)
    });
    let link = local_link(UnixStream::connect(&path).expect("the client connects"));
    let peer = measured(&link);
    let mint = DoorMint {
        minter,
        peer,
        fault,
    };
    let said =
        handshake(link, &name("tasks"), &mint, Levels::default()).map(|connected| connected.level);
    let _ = served.join();
    said
}

#[test]
fn organizer_door_the_real_stamp_passes_over_both() {
    assert_eq!(over_the_pair(Fault::None).unwrap(), 1);
    assert_eq!(over_a_socket(Fault::None).unwrap(), 1);
}

#[test]
fn organizer_door_no_stamp_is_refused_the_same_over_both() {
    assert!(over_the_pair(Fault::NoStamp).is_err());
    assert!(over_a_socket(Fault::NoStamp).is_err());
}

#[test]
fn organizer_door_the_stamp_of_another_connection_is_refused_the_same_over_both() {
    assert!(over_the_pair(Fault::OtherConnection).is_err());
    assert!(over_a_socket(Fault::OtherConnection).is_err());
}

#[test]
fn organizer_door_the_stamp_of_another_process_is_refused_the_same_over_both() {
    assert!(over_the_pair(Fault::OtherProcess).is_err());
    assert!(over_a_socket(Fault::OtherProcess).is_err());
}
