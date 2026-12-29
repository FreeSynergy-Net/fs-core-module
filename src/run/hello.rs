//! The `hello` handshake over the connector: the first call of every connection, with the stamp of the caller's `Mint`.
//!
//! Pattern: Template Method - the same steps every time (read the hello of the connection, get a stamp, call `hello`, judge the level);
//! the stamp comes from a [`Mint`] the caller gives (the door in production, a fake in tests). A step that may pass with time (a service
//! that listens but does not answer yet) is a retry; every other failure is final.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use capnp::message::{Builder, ReaderOptions};
use fs_connection_local::{CallError, Client, Signed};
use fs_connection_local_contract::module_capnp::module::{hello_params, hello_results};
use fs_connection_local_contract::{Answer, LEVEL, Word, encode_call, split_answer};
use fs_core_os::Link;
use fs_core_value::ModuleName;

use super::EnsureError;

/// The stamp of one connection: the door's `Minter::mint` in production, a fake in tests.
pub trait Mint {
    /// A stamp bound to `connection` for a call to `module`; `None` when the door gives none.
    fn mint(&self, connection: &[u8; 16], module: &ModuleName) -> Option<Signed>;
}

/// The levels of the module contract this host works with: a module below `minimum` is too old, above `maximum` too new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    /// The lowest level this host works with.
    pub minimum: u32,
    /// The highest level this host knows.
    pub maximum: u32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            minimum: LEVEL,
            maximum: LEVEL,
        }
    }
}

/// The link of a connected module, shared so that the host can change the bound of a call between two calls without cloning the stream
/// (the bound is a property of the link: a silent module ends a call at the bound).
#[derive(Clone)]
pub struct Wire(Arc<Mutex<Link>>);

impl Wire {
    fn new(link: Link) -> Self {
        Self(Arc::new(Mutex::new(link)))
    }

    fn link(&self) -> std::sync::MutexGuard<'_, Link> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Bounds one read and one write of a call; `None` lifts the bound.
    ///
    /// # Errors
    /// The io error of the family (a zero bound is refused).
    pub fn set_call_bound(&self, bound: Option<Duration>) -> std::io::Result<()> {
        let mut link = self.link();
        link.set_read_bound(bound)?;
        link.set_write_bound(bound)
    }
}

impl Read for Wire {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.link().read(buffer)
    }
}

impl Write for Wire {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.link().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.link().flush()
    }
}

/// A connected module: the client after its `hello`, and what the module said.
pub struct Connected {
    /// The connection to the module service, over its link.
    pub client: Client<Wire>,
    /// The level the module said.
    pub level: u32,
    /// Who the module says it is (`fake` for example data).
    pub provider: String,
}

/// One try that did not give a connection.
pub(super) enum Attempt {
    /// The service is not ready yet (no hello of the connection, no answer in time): try again within the bound.
    Retry,
    /// Final: the caller gets this refusal.
    Final(EnsureError),
}

fn params() -> Vec<u8> {
    let mut message = Builder::new_default();
    message.init_root::<hello_params::Builder<'_>>();
    let mut bytes = Vec::new();
    // writing into a vector cannot fail
    let _ = capnp::serialize::write_message(&mut bytes, &message);
    bytes
}

fn said(body: &[u8]) -> Result<(u32, String), EnsureError> {
    let Ok(Answer::Ok(message)) = split_answer(body) else {
        return Err(EnsureError::BadAnswer);
    };
    let reader = capnp::serialize::read_message(&mut &message[..], ReaderOptions::new())
        .map_err(|_| EnsureError::BadAnswer)?;
    let root = reader
        .get_root::<hello_results::Reader<'_>>()
        .map_err(|_| EnsureError::BadAnswer)?;
    let provider = root
        .get_provider()
        .ok()
        .and_then(|t| t.to_str().ok())
        .ok_or(EnsureError::BadAnswer)?;
    Ok((root.get_level(), provider.to_owned()))
}

/// Says `hello` on `link` (its bounds are the caller's): the level of the module must lie within `levels`. With `call`, the bound of the
/// link is set to it once the module answered (the bound of every later call on the returned client).
///
/// # Errors
/// [`Attempt::Retry`] while the service is not ready; [`Attempt::Final`] with the refusal otherwise.
pub(super) fn hello(
    link: Link,
    module: &ModuleName,
    mint: &dyn Mint,
    levels: Levels,
    call: Option<Duration>,
) -> Result<Connected, Attempt> {
    let wire = Wire::new(link);
    let control = wire.clone();
    let mut client = match Client::connect(wire) {
        Ok(client) => client,
        Err(CallError::Frame(_)) => return Err(Attempt::Retry),
        Err(_) => return Err(Attempt::Final(EnsureError::BadAnswer)),
    };
    let stamp = mint
        .mint(client.connection().as_bytes(), module)
        .ok_or(Attempt::Final(EnsureError::NoStamp))?;
    let body = match client.call(Some(stamp), encode_call(Word::Hello, &params())) {
        Ok(body) => body,
        Err(CallError::Frame(_)) => return Err(Attempt::Retry),
        Err(CallError::Refused) => return Err(Attempt::Final(EnsureError::Refused)),
        Err(_) => return Err(Attempt::Final(EnsureError::BadAnswer)),
    };
    let (level, provider) = said(&body).map_err(Attempt::Final)?;
    if level < levels.minimum {
        return Err(Attempt::Final(EnsureError::VersionTooOld {
            said: level,
            minimum: levels.minimum,
        }));
    }
    if level > levels.maximum {
        return Err(Attempt::Final(EnsureError::VersionTooNew {
            said: level,
            maximum: levels.maximum,
        }));
    }
    if let Some(call) = call {
        // a bound that cannot be set leaves the bound of the hello: a silent module still ends a call at it; this is said once
        if let Err(error) = control.set_call_bound(Some(call)) {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                eprintln!("fs-core-module: the call bound could not be set, the bound of the hello stays: {error}");
            });
        }
    }
    Ok(Connected {
        client,
        level,
        provider,
    })
}

/// One `hello` on a connected link, without a wait: a service that is not ready is [`EnsureError::Unreachable`] (cold wait).
///
/// # Errors
/// [`EnsureError`].
pub fn handshake(
    link: Link,
    module: &ModuleName,
    mint: &dyn Mint,
    levels: Levels,
) -> Result<Connected, EnsureError> {
    hello(link, module, mint, levels, None).map_err(|attempt| match attempt {
        Attempt::Retry => EnsureError::Unreachable(super::Why::ColdWait),
        Attempt::Final(error) => error,
    })
}
