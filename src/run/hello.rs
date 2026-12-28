//! The `hello` handshake over the connector: the first call of every connection, with the stamp of the caller's `Mint`.
//!
//! Pattern: Template Method - the same steps every time (read the hello of the connection, get a stamp, call `hello`, judge the level);
//! the stamp comes from a [`Mint`] the caller gives (the door in production, a fake in tests). A step that may pass with time (a service
//! that listens but does not answer yet) is a retry; every other failure is final.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use capnp::message::{Builder, ReaderOptions};
use fs_core_connector::{CallError, Client, Signed};
use fs_core_contract::module_capnp::module::{hello_params, hello_results};
use fs_core_contract::{Answer, LEVEL, Word, encode_call, split_answer};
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

/// A connected module: the client after its `hello`, and what the module said. `S` is the transport: a socket for a separate module,
/// the in-process link for a linked one (one contract, only the transport differs).
pub struct Connected<S: Read + Write = UnixStream> {
    /// The connection to the module service.
    pub client: Client<S>,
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

/// The longest provider name the host takes.
const PROVIDER_MAX: usize = 64;

/// A provider is a short name (letters, digits, `-`, `_`, `.`): the text of a module is never put into a log or the UI unchecked.
fn provider_is_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= PROVIDER_MAX
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn said(body: &[u8]) -> Result<(u32, String), EnsureError> {
    let Ok(Answer::Ok(message)) = split_answer(body) else {
        return Err(EnsureError::BadAnswer);
    };
    let mut rest = message;
    let reader = capnp::serialize::read_message(&mut rest, ReaderOptions::new())
        .map_err(|_| EnsureError::BadAnswer)?;
    // bytes after the one message are no answer of this contract
    if !rest.is_empty() {
        return Err(EnsureError::BadAnswer);
    }
    let root = reader
        .get_root::<hello_results::Reader<'_>>()
        .map_err(|_| EnsureError::BadAnswer)?;
    let provider = root
        .get_provider()
        .ok()
        .and_then(|t| t.to_str().ok())
        .ok_or(EnsureError::BadAnswer)?;
    if !provider_is_name(provider) {
        return Err(EnsureError::BadAnswer);
    }
    Ok((root.get_level(), provider.to_owned()))
}

/// Says `hello` on `stream`: the level of the module must lie within `levels`. Any transport the connector's client takes.
///
/// # Errors
/// [`Attempt::Retry`] while the service is not ready; [`Attempt::Final`] with the refusal otherwise.
pub(super) fn hello_on<S: Read + Write>(
    stream: S,
    module: &ModuleName,
    mint: &dyn Mint,
    levels: Levels,
) -> Result<Connected<S>, Attempt> {
    let mut client = match Client::connect(stream) {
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
    Ok(Connected {
        client,
        level,
        provider,
    })
}

/// Says `hello` on a socket (its read timeout is the caller's): with `call`, the read timeout of the socket is set to it once the
/// module answered (the bound of every later call on the returned client).
///
/// # Errors
/// As [`hello_on`].
pub(super) fn hello(
    stream: UnixStream,
    module: &ModuleName,
    mint: &dyn Mint,
    levels: Levels,
    call: Option<std::time::Duration>,
) -> Result<Connected, Attempt> {
    let control = stream.try_clone().ok();
    let connected = hello_on(stream, module, mint, levels)?;
    if let (Some(control), Some(call)) = (control, call) {
        let _ = control.set_read_timeout(Some(call));
    }
    Ok(connected)
}

/// One `hello` on a connected stream, without a wait: a service that is not ready is [`EnsureError::Unreachable`] (cold wait). The
/// stream is a socket or the in-process link of a linked module: the levels are judged the same way.
///
/// # Errors
/// [`EnsureError`].
pub fn handshake<S: Read + Write>(
    stream: S,
    module: &ModuleName,
    mint: &dyn Mint,
    levels: Levels,
) -> Result<Connected<S>, EnsureError> {
    hello_on(stream, module, mint, levels).map_err(|attempt| match attempt {
        Attempt::Retry => EnsureError::Unreachable(super::Why::ColdWait),
        Attempt::Final(error) => error,
    })
}
