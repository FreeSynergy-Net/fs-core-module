//! The update hook of the module host (UPD-4, ENTSCHEID-update section 4; ADR 0069 path A): the host notices that its own file or the
//! `service` of a module was replaced by a package manager, asks the old one to save (heartbeat `save`), ends it, and lets the new one
//! start; it checks how the last run ended and says it at the next start. It draws nothing: it says lines with stable codes (the shell
//! turns them into the status line).
//!
//! Pattern: Observer + Strategy. Observer: `Watched` files that are looked at by an active object (`watch.rs`); Strategy: `Transaction`
//! (the package lock), `Calm` (the rest rule), `Act` (what ending and restarting mean). [`UpdateHook`] puts them behind two calls of
//! the host, `before_open` and `after_end`.
//!
//! Rules of this crate: it names no starter crate or type (the starter wraps [`UpdateHook`] behind its own `StartHook`); its inputs are
//! facts of the installed modules ([`ModuleFact`]) and the strategies the host gives; the OS parts and the module calls come in
//! through the traits, so the crate holds no process start and no socket.
//!
//! What is there and what is not (said, never silent): the own window is NOT ended without a calm signal of the window (none yet:
//! `NoSignal`), so the new own file runs at the next start (ADR 0069 item 5); modules are ended after `save`. Without `fs-session`
//! (SB-12) a restart cannot restore the session: `update-session-not-restored` at the next start. The source of updates (UPD-3,
//! `fs-update`) is not here: the hook reacts to a replaced file, it does not fetch.

mod hook;
mod marker;
mod quiet;
mod saved;
mod stamp;
mod watch;

pub use hook::{ModuleFact, UpdateHook, watched_files};
pub use marker::{Mark, Marker, Said, State};
pub use quiet::{Calm, NoSignal, PackageLocks, SETTLE, Settle, Transaction};
pub use stamp::{Change, Role, Stamp, Watched};
pub use saved::Saved;
pub use watch::{Act, POLL, Running, Say, Watcher};

#[cfg(test)]
mod tests;
