//! The programs of the install folder, listed next to the modules.
//!
//! Pattern: Reader - every call reads through the one handle of the install folder; a program folder is a folder that holds a `program.toml`
//! that parses and names the folder. Nothing is cached. A folder with a `program.toml` that fails is reported as skipped, like a module.

use fs_core_value::ProgramName;

use super::list::{Installed, Skipped};
use super::trusted::Cause;
use crate::programs::{MAX_PROGRAMS, PROGRAM_ENTRY_MAX, ProgramsRefusal, declared_programs};

/// The name of the program file of a program.
const PROGRAM_FILE: &str = "program.toml";

/// Why the programs of the install folder were not listed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramsListRefusal {
    /// The install folder itself failed its checks.
    Folder(Cause),
    /// More than [`MAX_PROGRAMS`] program folders (`program-too-many`); the files past the bound are never read.
    Programs(ProgramsRefusal),
}

/// The programs found in the install folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledPrograms {
    /// The names of the program folders that pass, sorted.
    pub names: Vec<ProgramName>,
    /// The folders that hold a `program.toml` that was not accepted, with one stable word each.
    pub skipped: Vec<Skipped>,
}

impl Installed {
    /// The programs in the install folder: every folder holding a `program.toml` that parses and names its folder. A folder without a
    /// `program.toml` is not a program folder (it may be a module) and is not reported here.
    ///
    /// A folder that holds a `program.toml` counts as a program folder whether or not the file is accepted; more than [`MAX_PROGRAMS`] of
    /// them are refused before any further file is read.
    ///
    /// # Errors
    /// [`ProgramsListRefusal`].
    pub fn programs(&self) -> Result<InstalledPrograms, ProgramsListRefusal> {
        let mut names = Vec::new();
        let mut skipped = Vec::new();
        for folder in self.folder().names().map_err(ProgramsListRefusal::Folder)? {
            let Ok(home) = self.folder().sub(&folder) else {
                continue;
            };
            if !home.has(PROGRAM_FILE) {
                continue;
            }
            if names.len() + skipped.len() >= MAX_PROGRAMS {
                return Err(ProgramsListRefusal::Programs(
                    ProgramsRefusal::ProgramTooMany,
                ));
            }
            let word = match home.read(PROGRAM_FILE, PROGRAM_ENTRY_MAX as u64) {
                Err(cause) => cause.word(),
                Ok(bytes) => match String::from_utf8(bytes) {
                    Err(_) => "not-text",
                    Ok(text) => match declared_programs([(folder.as_str(), text.as_str())]) {
                        Ok(found) => {
                            names.extend(found);
                            continue;
                        }
                        Err(refusal) => refusal.code(),
                    },
                },
            };
            skipped.push(Skipped {
                folder,
                cause: word,
            });
        }
        names.sort();
        Ok(InstalledPrograms { names, skipped })
    }
}
