//! The programs of the install folder, listed next to the modules.
//!
//! Pattern: Reader - every call reads through the one handle of the install folder; a program folder is a folder that holds a `program.toml`
//! that parses and names the folder. Nothing is cached. A folder with a `program.toml` that fails is reported as skipped, like a module.

use fs_core_value::ProgramName;

use super::list::{Installed, Skipped};
use super::trusted::Cause;
use crate::programs::{PROGRAM_ENTRY_MAX, declared_programs};

/// The name of the program file of a program.
const PROGRAM_FILE: &str = "program.toml";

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
    /// # Errors
    /// The [`Cause`] of the root itself.
    pub fn programs(&self) -> Result<InstalledPrograms, Cause> {
        let mut names = Vec::new();
        let mut skipped = Vec::new();
        for folder in self.folder().names()? {
            let Ok(home) = self.folder().sub(&folder) else {
                continue;
            };
            if !home.has(PROGRAM_FILE) {
                continue;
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
