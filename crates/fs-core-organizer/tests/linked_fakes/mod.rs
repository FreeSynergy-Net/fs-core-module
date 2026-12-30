//! The test doubles of the linked-module rows: the stamp rule, the stamper, a module server that says `hello` at a level, and its organizer.
//!
//! Pattern: Test Double - the framing and the `hello` message are the real ones; only the stamp rule is made up (the bytes are the id of
//! the connection), because the door is another repo.

use fs_connection_local::frame::FrameError;
use fs_connection_local::{Answer, Audit, Checker, ConnectionFacts, Handler, Signed};
use fs_connection_local_contract::{Word, hello_answer, split_call};
use fs_core_module::run::Mint;
use fs_core_organizer::{OrganizeRefused, Organizer, Serves, Start};
use fs_core_value::{CheckedName, ModuleName};

/// A name that is a kebab word.
pub fn name(text: &str) -> ModuleName {
    ModuleName::parse(text).expect("a test name is a kebab word")
}

/// The stamp rule of the host in the rows: the stamp bytes are the id of the connection.
pub struct Rule;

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

/// Gives the stamp of the rule.
pub struct Stamper;

impl Mint for Stamper {
    fn mint(&self, connection: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        Some(Signed {
            bytes: connection.to_vec(),
            signature: [0; 64],
        })
    }
}

/// The module contract's server of a made module: it answers `hello` with its level and nothing else.
struct Hello(u32);

impl<V> Handler<V> for Hello {
    fn handle(&self, _: &V, body: &[u8]) -> Answer {
        let Ok((Word::Hello, _)) = split_call(body) else {
            return Answer::Refused("word-unknown");
        };
        Answer::Body(hello_answer(self.0, "linked"))
    }
}

/// An audit that says nothing.
pub struct Quiet;

impl Audit for Quiet {
    fn refused(&self, _: &ConnectionFacts, _: &dyn std::fmt::Debug) {}
    fn declined(&self, _: &ConnectionFacts, _: &str) {}
    fn dropped(&self, _: &ConnectionFacts, _: &FrameError) {}
}

/// An organizer whose module says `hello` at `level`.
pub struct Levelled {
    key: ModuleName,
    needs: Vec<ModuleName>,
    level: u32,
}

/// The organizer of the module `key` that needs `needs` and says `level`.
pub fn module(key: &str, needs: &[&str], level: u32) -> Levelled {
    Levelled {
        key: name(key),
        needs: needs.iter().map(|n| name(n)).collect(),
        level,
    }
}

impl Organizer for Levelled {
    fn key(&self) -> &ModuleName {
        &self.key
    }
    fn needs(&self) -> &[ModuleName] {
        &self.needs
    }
}

impl<V: 'static> Serves<V> for Levelled {
    fn make(&self, _: &Start) -> Result<Box<dyn Handler<V> + Send>, OrganizeRefused> {
        Ok(Box::new(Hello(self.level)))
    }
}

#[allow(dead_code)]
/// A fresh data root below the target folder of the rows (never `/tmp`).
pub fn data_root() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a data root")
}

#[allow(dead_code)]
/// The private folder (mode 0700) of a module below `root`, made when it is missing.
pub fn module_folder(root: &std::path::Path, name: &ModuleName) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = root.join(name.as_str());
    if !folder.exists() {
        std::fs::create_dir(&folder).expect("a module folder");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).expect("chmod");
    }
    folder
}
