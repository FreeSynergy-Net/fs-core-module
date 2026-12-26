//! Why the programs of a package were not given.
//!
//! Pattern: Value Object - a closed list of refusals, each with one stable code; the Display escapes every string that came from the package.

use std::fmt;

use fs_core_format::{label_to_show, one_line};
use fs_core_format_program_file::Fault;

/// Why the declared programs were refused; any one refusal refuses the whole call, there is no half list.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramsRefusal {
    /// The `program.toml` of a folder is not a valid program file (`program-file-syntax`, the format's own code).
    ProgramFileSyntax {
        /// The folder the file was in (raw: escape it before showing it).
        folder: String,
        /// What the format found wrong.
        fault: Fault,
        /// The key path of the fault, as the format gives it (raw).
        place: String,
    },
    /// The folder name is not the program's `[program] name`.
    ProgramNameMismatch {
        /// The folder (raw).
        folder: String,
        /// The name the file declares.
        declared: String,
    },
    /// Two folders declare the same program.
    ProgramTwice {
        /// The name found twice.
        name: String,
    },
    /// More programs than [`MAX_PROGRAMS`](super::MAX_PROGRAMS).
    ProgramTooMany,
    /// The text of one entry is longer than [`PROGRAM_ENTRY_MAX`](super::PROGRAM_ENTRY_MAX).
    ProgramEntryTooLarge {
        /// The folder of the entry (raw).
        folder: String,
    },
}

impl ProgramsRefusal {
    /// The stable code of the refusal.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::ProgramFileSyntax { .. } => "program-file-syntax",
            Self::ProgramNameMismatch { .. } => "program-name-mismatch",
            Self::ProgramTwice { .. } => "program-twice",
            Self::ProgramTooMany => "program-too-many",
            Self::ProgramEntryTooLarge { .. } => "program-entry-too-large",
        }
    }
}

impl fmt::Display for ProgramsRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())?;
        match self {
            Self::ProgramFileSyntax {
                folder,
                fault,
                place,
            } => write!(
                f,
                ": program folder {}: {}{}",
                label_to_show(folder),
                fault.words(),
                if place.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", one_line(place))
                }
            ),
            Self::ProgramNameMismatch { folder, declared } => write!(
                f,
                ": program folder {} declares the name {}",
                label_to_show(folder),
                label_to_show(declared)
            ),
            Self::ProgramTwice { name } => {
                write!(f, ": program {} is declared twice", label_to_show(name))
            }
            Self::ProgramTooMany => Ok(()),
            Self::ProgramEntryTooLarge { folder } => {
                write!(f, ": program folder {}", label_to_show(folder))
            }
        }
    }
}

impl std::error::Error for ProgramsRefusal {}
