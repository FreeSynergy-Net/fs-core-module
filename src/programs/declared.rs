//! The programs a package declares, from (folder name, `program.toml` text) pairs.
//!
//! Pattern: Interpreter - every text is read once by the program file format; the folder name is checked against the declared name; the
//! result is a sorted list, the same for any order of the pairs. Pure: no file, no archive, no clock.

use std::collections::BTreeSet;

use fs_core_value::{CheckedName as _, ProgramName};
use fs_format_fsp::parse_program;

use super::ProgramsRefusal;

/// The most programs one package owns.
pub const MAX_PROGRAMS: usize = 64;

/// The longest `program.toml` text of one entry, in bytes (the limit of the format).
pub const PROGRAM_ENTRY_MAX: usize = 65_536;

/// The program names a package declares, sorted by name, from `entries` of (folder name, `program.toml` text).
///
/// The folder name must equal the `[program] name` byte for byte. That is exact and enough only because `ProgramName` is lower-case ASCII
/// kebab: there is no case folding and no Unicode look-alike, so a folder `Notes` is refused and a case-insensitive file system cannot fold
/// two folders into one. No entries is valid and gives an empty list. The result does not depend on the order of `entries`.
///
/// # Errors
/// [`ProgramsRefusal`]; any one refusal refuses the whole call.
pub fn declared_programs<F, T>(
    entries: impl IntoIterator<Item = (F, T)>,
) -> Result<Vec<ProgramName>, ProgramsRefusal>
where
    F: AsRef<str>,
    T: AsRef<str>,
{
    let mut names = BTreeSet::new();
    for (count, (folder, text)) in entries.into_iter().enumerate() {
        if count >= MAX_PROGRAMS {
            return Err(ProgramsRefusal::ProgramTooMany);
        }
        let (folder, text) = (folder.as_ref(), text.as_ref());
        if text.len() > PROGRAM_ENTRY_MAX {
            return Err(ProgramsRefusal::ProgramEntryTooLarge {
                folder: folder.to_owned(),
            });
        }
        let file = parse_program(text).map_err(|error| ProgramsRefusal::ProgramFileSyntax {
            folder: folder.to_owned(),
            fault: error.fault(),
            place: error.place().to_owned(),
        })?;
        let name = file.name();
        if name.as_str() != folder {
            return Err(ProgramsRefusal::ProgramNameMismatch {
                folder: folder.to_owned(),
                declared: name.to_string(),
            });
        }
        if !names.insert(name.clone()) {
            return Err(ProgramsRefusal::ProgramTwice {
                name: name.to_string(),
            });
        }
    }
    Ok(names.into_iter().collect())
}
