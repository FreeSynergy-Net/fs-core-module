//! The contract of the organizer: what the starter asks, once per start.
//!
//! Pattern: Port owned by the lower part - the starter (above) depends on this crate and keeps its own Port pattern for the wiring only; this
//! crate never depends on the starter.

use fs_core_value::ProgramName;

use crate::organizer_host::{HostRefused, LinkedHost};

/// Why a program could not be started.
#[derive(Debug)]
#[non_exhaustive]
pub enum StartRefused {
    /// The organizer knows no such program (nothing is installed under that name).
    UnknownProgram,
    /// The modules of the program could not be linked or a handshake was refused; nothing stays running.
    Host(HostRefused),
}

/// The organizer, as the starter needs it: start what a program needs, in order, and hand back the linked host.
///
/// A refusal is an answer, never a panic. The starter replaces its own module host by a `&dyn Organize` in one breaking head after the
/// release (no adapter around the old host).
pub trait Organize: Send + Sync {
    /// Starts the modules `program` needs, each after what it needs, and links them to the host.
    ///
    /// # Errors
    /// [`StartRefused`] when the program is unknown or its set could not be started (nothing is left running).
    fn start(&self, program: &ProgramName) -> Result<LinkedHost, StartRefused>;
}
