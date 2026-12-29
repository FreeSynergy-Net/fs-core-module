//! Running a module: start its one service when it is not running, say `hello` over the connector and refuse a level that is too old or
//! too new, end it again.
//!
//! Pattern: Facade - [`ModuleHost`] puts three small parts behind `ensure_running` and `stop`: the [`Starter`] (a process start behind a
//! trait, so tests use a fake), the hello handshake ([`Mint`] gives the stamp of the connection) and the bounded wait of a cold first
//! start ([`Limits`], data). The socket of a module is one path in a private folder of the person's runtime folder and nothing else.

mod error;
mod hello;
mod host;
mod limits;
mod socket;
mod starter;
mod stop;

pub use error::{EnsureError, StopError, Stopped, Why};
pub use hello::{Connected, Levels, Mint, Wire, handshake};
pub use host::{ModuleHost, Node, SOCKET_FOLDER};
pub use limits::Limits;
pub use starter::{
    Child, DEFAULT_ENV, Held, Image, ProcessStarter, StartRefused, StartSpec, Starter,
    start_bounded,
};
