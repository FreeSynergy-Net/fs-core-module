//! A linked module: its organizer builds the contract server, the connector's in-process pair carries it.
//!
//! Pattern: Abstract Factory (`Serves::make`) behind the connector's own `serve` loop. Linked and separate differ only in transport: the
//! host end of the pair runs the SAME `accept` and `serve` as a socket, so the stamp of every call is checked by the same code (no
//! shortcut around the caller check). The module's server is the one `Handler` of its contract, never a second API.

use std::path::PathBuf;
use std::thread::JoinHandle;

use fs_connection_local::frame::FrameError;
use fs_connection_local::{Audit, Checker, Handler, InProcessRefused, in_process};
use fs_core_os::Link;
use fs_core_value::ModuleName;

use crate::organizer::Organizer;

/// What a linked module gets when it is made: its name and its own folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// The module being made.
    pub name: ModuleName,
    /// The folder the host names for the module's data. The host gives it as it is: a caller closure decides it and nothing here checks
    /// that the path is private to the module (the trusted-path check belongs to the module host, before `make`).
    pub folder: PathBuf,
}

/// An organizer declined to make its module; the code is for the audit, the caller learns only that it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrganizeRefused(pub &'static str);

/// An organizer that builds the contract server of its module. `V` is what the host's checker lets through.
pub trait Serves<V>: Organizer {
    /// Build the module from `start` and nothing else; never waits for another module.
    ///
    /// # Errors
    /// [`OrganizeRefused`] with a code.
    fn make(&self, start: &Start) -> Result<Box<dyn Handler<V> + Send>, OrganizeRefused>;
}

/// Why a module could not be linked.
#[derive(Debug)]
#[non_exhaustive]
pub enum LinkRefused {
    /// The organizer declined.
    Make(OrganizeRefused),
    /// The in-process pair could not be made.
    Pair(InProcessRefused),
}

/// A linked module: the client end of its connection and the thread that serves it (it ends when the client end is dropped).
pub struct Linked {
    /// Give this to `Client::connect`.
    pub link: Link,
    /// The serving thread; its result says how the loop ended.
    pub served: JoinHandle<Result<(), FrameError>>,
}

/// Make the module of `organizer` and serve it over an in-process pair, checked by `checker` like any peer.
///
/// # Errors
/// [`LinkRefused`].
pub fn link<V: 'static, C>(
    organizer: &dyn Serves<V>,
    start: &Start,
    checker: C,
    audit: Box<dyn Audit + Send>,
) -> Result<Linked, LinkRefused>
where
    C: Checker<Verified = V> + Send + 'static,
{
    let handler = organizer.make(start).map_err(LinkRefused::Make)?;
    let (host, link) = in_process().map_err(LinkRefused::Pair)?;
    let served = std::thread::spawn(move || host.serve(&checker, &*handler, &*audit));
    Ok(Linked { link, served })
}
