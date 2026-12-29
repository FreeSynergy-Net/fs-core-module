//! Shared fakes of the rows: a fake module service on a real Unix socket (the connector's own `serve`), a fake starter and fake stamps.
//!
//! Pattern: Test Double - the service speaks the real framing and the real `hello` message of the contract; only the stamp rule is made
//! up (the stamp bytes are the id of the connection), because the door is another repo.

#![cfg(unix)]
#![allow(dead_code)]

pub mod rig;

use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use capnp::message::Builder;
use fs_connection_local::frame::FrameError;
use fs_connection_local::{
    Accepted, Answer, Audit, Checker, ConnectionFacts, Handler, Signed, accept, serve,
};
use fs_connection_local_contract::module_capnp::module::hello_results;
use fs_connection_local_contract::{Answer as Wire, Word, encode_answer, split_call};
use fs_core_module::run::{Child, Held, Image, Mint, StartSpec, Starter};
use fs_core_value::{CheckedName as _, ModuleName};

/// The node of the Unix family of this build: the rows over a real socket use it.
pub fn node() -> fs_core_module::run::Node {
    fs_os_unix_peer::this_node()
}

pub fn name(text: &str) -> ModuleName {
    ModuleName::parse(text).unwrap()
}

/// What the fake service says and does.
#[derive(Clone, Debug)]
pub struct Behaviour {
    pub level: u32,
    pub provider: &'static str,
    /// The first connection is held this long before the service says its hello (a cold database).
    pub first_hello_delay: Duration,
    /// Answers `hello` with bytes that are no answer.
    pub garbage: bool,
    /// Answers `hello`, then holds every later call this long (a silent module: the bound of a call ends it).
    pub stall_later_calls: Duration,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            level: 1,
            provider: "fake",
            first_hello_delay: Duration::ZERO,
            garbage: false,
            stall_later_calls: Duration::ZERO,
        }
    }
}

struct Rule;

impl Checker for Rule {
    type Verified = ();
    type Reason = &'static str;

    fn check(&self, facts: &ConnectionFacts, signed: Option<&Signed>) -> Result<(), &'static str> {
        match signed {
            Some(s) if s.bytes == facts.connection.as_bytes() => Ok(()),
            _ => Err("stamp"),
        }
    }
}

struct Hello(Behaviour);

impl Handler<()> for Hello {
    fn handle(&self, (): &(), body: &[u8]) -> Answer {
        let Ok((word, _)) = split_call(body) else {
            return Answer::Refused("word-unknown");
        };
        if word != Word::Hello {
            std::thread::sleep(self.0.stall_later_calls);
            return Answer::Refused("word-unknown");
        }
        if self.0.garbage {
            return Answer::Body(vec![9, 9]);
        }
        let mut message = Builder::new_default();
        {
            let mut root = message.init_root::<hello_results::Builder<'_>>();
            root.set_level(self.0.level);
            root.set_provider(self.0.provider);
        }
        let mut bytes = Vec::new();
        capnp::serialize::write_message(&mut bytes, &message).unwrap();
        Answer::Body(encode_answer(Wire::Ok(&bytes)))
    }
}

struct Quiet;

impl Audit for Quiet {
    fn refused(&self, _: &ConnectionFacts, _: &dyn std::fmt::Debug) {}
    fn declined(&self, _: &ConnectionFacts, _: &str) {}
    fn dropped(&self, _: &ConnectionFacts, _: &FrameError) {}
}

/// Serves one connection of the fake service on `stream` (any end of a socket pair, or an accepted socket).
pub fn serve_one(stream: UnixStream, behaviour: &Behaviour, delay: Duration) {
    let mut link = fs_os_unix_peer::local_link(stream);
    let accepted: Accepted = accept(&link).unwrap();
    std::thread::sleep(delay);
    let _ = serve(
        &mut link,
        &accepted,
        &Rule,
        &Hello(behaviour.clone()),
        &Quiet,
    );
}

/// A fake service on a real socket: it listens on `socket`; every connection is served on a thread of its own.
///
/// Like the listen of the family for a real service: a socket file nobody answers on is a stale one and is replaced (the host does not
/// remove files by path, the service judges its own socket name).
pub fn listen(socket: &Path, behaviour: Behaviour) {
    if socket.exists() && UnixStream::connect(socket).is_err() {
        std::fs::remove_file(socket).unwrap();
    }
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        let mut first = true;
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let delay = if std::mem::take(&mut first) {
                behaviour.first_hello_delay
            } else {
                Duration::ZERO
            };
            let behaviour = behaviour.clone();
            std::thread::spawn(move || serve_one(stream, &behaviour, delay));
        }
    });
}

/// The stamp of the fake rule: the bytes are the id of the connection.
pub struct Stamper;

impl Mint for Stamper {
    fn mint(&self, connection: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        Some(Signed {
            bytes: connection.to_vec(),
            signature: [0; 64],
        })
    }
}

/// Gives no stamp.
pub struct NoStamp;

impl Mint for NoStamp {
    fn mint(&self, _: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        None
    }
}

/// Gives a stamp for another connection.
pub struct WrongStamp;

impl Mint for WrongStamp {
    fn mint(&self, _: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        Some(Signed {
            bytes: vec![0xEE; 16],
            signature: [0; 64],
        })
    }
}

/// How the fake starter treats a start.
#[derive(Clone, Debug)]
pub enum Start {
    /// The service listens after `after`.
    Listens {
        after: Duration,
        behaviour: Behaviour,
    },
    /// The process starts and never listens.
    Silent,
    /// The process starts and is gone at once.
    Dies,
    /// The process cannot be started.
    Fails,
}

#[derive(Default)]
pub struct Seen {
    pub starts: AtomicU32,
    pub specs: Mutex<Vec<StartSpec>>,
    pub ended_children: AtomicU32,
    pub held_pids: Mutex<Vec<u32>>,
    pub ended_pids: Mutex<Vec<u32>>,
}

struct FakeHeld {
    pid: u32,
    seen: Arc<Seen>,
}

impl Held for FakeHeld {
    fn image(&self) -> io::Result<Image> {
        use std::os::unix::fs::MetadataExt as _;
        let exe = format!("/proc/{}/exe", self.pid);
        let meta = std::fs::metadata(&exe)?;
        Ok(Image {
            path: std::fs::read_link(&exe)?,
            device: meta.dev(),
            inode: meta.ino(),
        })
    }

    fn end(&self) -> io::Result<()> {
        self.seen.ended_pids.lock().unwrap().push(self.pid);
        Ok(())
    }
}

pub struct FakeStarter {
    pub hold_fails: bool,
    pub how: Start,
    pub seen: Arc<Seen>,
}

struct FakeChild {
    alive: Arc<AtomicBool>,
    seen: Arc<Seen>,
}

impl Child for FakeChild {
    fn alive(&mut self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn end(&mut self, _grace: Duration) {
        self.alive.store(false, Ordering::SeqCst);
        self.seen.ended_children.fetch_add(1, Ordering::SeqCst);
    }
}

impl Starter for FakeStarter {
    fn start(&self, spec: &StartSpec) -> io::Result<Box<dyn Child>> {
        self.seen.starts.fetch_add(1, Ordering::SeqCst);
        self.seen.specs.lock().unwrap().push(spec.clone());
        let alive = Arc::new(AtomicBool::new(true));
        match &self.how {
            Start::Fails => return Err(io::Error::from(io::ErrorKind::NotFound)),
            Start::Dies => alive.store(false, Ordering::SeqCst),
            Start::Silent => {}
            Start::Listens { after, behaviour } => {
                let (socket, after, behaviour) = (spec.socket.clone(), *after, behaviour.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(after);
                    listen(&socket, behaviour);
                });
            }
        }
        Ok(Box::new(FakeChild {
            alive,
            seen: Arc::clone(&self.seen),
        }))
    }

    fn hold(&self, pid: u32) -> io::Result<Box<dyn Held>> {
        self.seen.held_pids.lock().unwrap().push(pid);
        if self.hold_fails {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(Box::new(FakeHeld {
            pid,
            seen: Arc::clone(&self.seen),
        }))
    }
}

/// A private temporary folder under the target folder of the build (never `/tmp`).
pub fn scratch() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

/// Writes a module folder into `root`: `module.toml`, an executable `service` and, when given, `forms.toml`.
pub fn module(root: &Path, name: &str, version: &str, forms: Option<&str>) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let home = root.join(name);
    std::fs::create_dir(&home).unwrap();
    std::fs::write(
        home.join("module.toml"),
        format!("name = \"{name}\"\nversion = \"{version}\"\n"),
    )
    .unwrap();
    std::fs::write(home.join("service"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(home.join("service"), std::fs::Permissions::from_mode(0o755)).unwrap();
    if let Some(forms) = forms {
        std::fs::write(home.join("forms.toml"), forms).unwrap();
    }
    home
}
