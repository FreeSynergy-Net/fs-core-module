//! Rows of the linked module: an organizer builds the contract server, the in-process pair serves it, and the stamp of EVERY call is checked
//! by the host's checker exactly as on a socket.

#![cfg(unix)]

use std::path::PathBuf;

use fs_connection_local::frame::FrameError;
use fs_connection_local::{
    Answer, Audit, CallError, Checker, Client, ConnectionFacts, Handler, Signed,
};
use fs_connection_local_contract::ConnectionId;
use fs_core_organizer::{
    FolderRule, LinkAllRefused, LinkRefused, OrganizeRefused, Organizer, Serves, Start, link,
    link_all,
};
use fs_core_value::{CheckedName, ModuleName};

struct Seen;

/// The made-up rule of the rows: a stamp is the connection id then the pid of the peer.
struct Rule;

impl Checker for Rule {
    type Verified = Seen;
    type Reason = &'static str;

    fn check(
        &self,
        facts: &ConnectionFacts,
        signed: Option<&Signed>,
    ) -> Result<Seen, &'static str> {
        let signed = signed.ok_or("missing")?;
        if signed.bytes.get(..16) != Some(&facts.connection.as_bytes()[..]) {
            return Err("connection");
        }
        if signed.bytes.get(16..) != Some(&facts.peer.pid.to_be_bytes()[..]) {
            return Err("peer");
        }
        Ok(Seen)
    }
}

struct Echo;

impl Handler<Seen> for Echo {
    fn handle(&self, _call: &Seen, body: &[u8]) -> Answer {
        Answer::Body(body.to_vec())
    }
}

struct Quiet;

impl Audit for Quiet {
    fn refused(&self, _: &ConnectionFacts, _: &dyn std::fmt::Debug) {}
    fn declined(&self, _: &ConnectionFacts, _: &str) {}
    fn dropped(&self, _: &ConnectionFacts, _: &FrameError) {}
}

struct EchoOrganizer {
    key: ModuleName,
    none: Vec<ModuleName>,
    refuse: bool,
}

fn echo(refuse: bool) -> EchoOrganizer {
    EchoOrganizer {
        key: ModuleName::parse("echo").expect("a test name is a kebab word"),
        none: Vec::new(),
        refuse,
    }
}

impl Organizer for EchoOrganizer {
    fn key(&self) -> &ModuleName {
        &self.key
    }
    fn needs(&self) -> &[ModuleName] {
        &self.none
    }
}

impl Serves<Seen> for EchoOrganizer {
    fn make(&self, _start: &Start) -> Result<Box<dyn Handler<Seen> + Send>, OrganizeRefused> {
        if self.refuse {
            return Err(OrganizeRefused("declined"));
        }
        Ok(Box::new(Echo))
    }
}

fn start() -> Start {
    Start {
        name: ModuleName::parse("echo").expect("a test name is a kebab word"),
        folder: PathBuf::from("echo-folder"),
    }
}

fn stamp(connection: ConnectionId, pid: u32) -> Signed {
    let mut bytes = connection.as_bytes().to_vec();
    bytes.extend_from_slice(&pid.to_be_bytes());
    Signed {
        bytes,
        signature: [0; 64],
    }
}

#[test]
fn organizer_link_a_stamped_call_reaches_the_made_module() {
    let linked = link(&echo(false), &start(), Rule, Box::new(Quiet)).unwrap();
    let mut client = Client::connect(linked.link).unwrap();
    let ok = stamp(client.connection(), std::process::id());
    assert_eq!(client.call(Some(ok), b"ping".to_vec()).unwrap(), b"ping");
    drop(client);
    assert!(linked.served.join().unwrap().is_ok());
}

#[test]
fn organizer_link_the_caller_check_is_not_skipped() {
    let linked = link(&echo(false), &start(), Rule, Box::new(Quiet)).unwrap();
    let mut client = Client::connect(linked.link).unwrap();
    assert!(matches!(
        client.call(None, b"x".to_vec()),
        Err(CallError::Refused)
    ));
    let wrong_peer = stamp(client.connection(), std::process::id().wrapping_add(1));
    assert!(matches!(
        client.call(Some(wrong_peer), vec![]),
        Err(CallError::Refused)
    ));
    let other = stamp(ConnectionId::from_bytes([0xEE; 16]), std::process::id());
    assert!(matches!(
        client.call(Some(other), vec![]),
        Err(CallError::Refused)
    ));
    drop(client);
    assert!(linked.served.join().unwrap().is_ok());
}

#[test]
fn organizer_link_a_organizer_that_declines_links_nothing() {
    let refused = link(&echo(true), &start(), Rule, Box::new(Quiet))
        .err()
        .unwrap();
    assert!(matches!(
        refused,
        LinkRefused::Make(OrganizeRefused("declined"))
    ));
}

fn boxed(refuse: bool, key: &str, needs: &[&str]) -> Box<dyn Serves<Seen>> {
    Box::new(EchoOrganizer {
        key: ModuleName::parse(key).expect("a test name is a kebab word"),
        none: needs
            .iter()
            .map(|n| ModuleName::parse(n).expect("a test name is a kebab word"))
            .collect(),
        refuse,
    })
}

fn data_root() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a data root")
}

fn folder(root: &std::path::Path, name: &ModuleName) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = root.join(name.as_str());
    if !folder.exists() {
        std::fs::create_dir(&folder).expect("a module folder");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).expect("chmod");
    }
    folder
}

#[test]
fn organizer_link_all_makes_the_modules_in_needs_order_each_on_its_own_connection() {
    let root = data_root();
    let rule = FolderRule {
        node: fs_os_unix_peer::this_node(),
        data_root: root.path(),
    };
    let made = link_all(
        vec![
            boxed(false, "packages", &["person"]),
            boxed(false, "person", &[]),
        ],
        &|name| folder(root.path(), name),
        &rule,
        &|| Rule,
        &|| Box::new(Quiet),
    )
    .unwrap();
    let names: Vec<&str> = made.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["person", "packages"]);
    for (_, linked) in made {
        let mut client = Client::connect(linked.link).unwrap();
        let ok = stamp(client.connection(), std::process::id());
        assert_eq!(client.call(Some(ok), b"hi".to_vec()).unwrap(), b"hi");
        drop(client);
        assert!(linked.served.join().unwrap().is_ok());
    }
}

#[test]
fn organizer_link_all_a_module_that_declines_stops_the_set() {
    let root = data_root();
    let rule = FolderRule {
        node: fs_os_unix_peer::this_node(),
        data_root: root.path(),
    };
    let refused = link_all(
        vec![
            boxed(false, "person", &[]),
            boxed(true, "packages", &["person"]),
        ],
        &|name| folder(root.path(), name),
        &rule,
        &|| Rule,
        &|| Box::new(Quiet),
    )
    .err()
    .unwrap();
    assert!(matches!(
        refused,
        LinkAllRefused::Module {
            why: LinkRefused::Make(_),
            ..
        }
    ));
}

#[test]
fn organizer_link_all_a_set_without_order_links_nothing() {
    let root = data_root();
    let rule = FolderRule {
        node: fs_os_unix_peer::this_node(),
        data_root: root.path(),
    };
    let refused = link_all(
        vec![boxed(false, "one", &["two"]), boxed(false, "two", &["one"])],
        &|name| folder(root.path(), name),
        &rule,
        &|| Rule,
        &|| Box::new(Quiet),
    )
    .err()
    .unwrap();
    assert!(matches!(refused, LinkAllRefused::Order(_)));
}
