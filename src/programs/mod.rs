//! The programs a package owns: read from the declaration of a VERIFIED archive, listed from the install folder, and compared.
//!
//! Pattern: Facade over a pure Interpreter - [`declared_programs`] turns (folder name, `program.toml` text) pairs into checked, sorted
//! program names and does no file or archive I/O; the caller (the archive entry reader, through the package host) passes the pairs.
//! [`compare_programs`] sets the installed list against the declared list and never merges them, so a changed install folder shows as a
//! difference. [`Installed::programs`](crate::installed::Installed::programs) lists the installed programs through the judged handle.

mod compare;
mod declared;
mod refusal;

pub use compare::{ProgramsDifference, compare_programs};
pub use declared::{MAX_PROGRAMS, PROGRAM_ENTRY_MAX, declared_programs};
pub use refusal::ProgramsRefusal;
