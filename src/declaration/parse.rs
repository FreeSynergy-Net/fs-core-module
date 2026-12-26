//! The text of `commands.json`: strict JSON in, the declarations of one module out.
//!
//! Pattern: Value Object with a strict Reader - the entries sit under the array `commands`; of each entry only `capability`, `object` and
//! `activity` are read (the activity is one word of the closed [`ActivityKind`] list, spelled as in `ActivityStreams` 2.0), every other field is
//! ignored. An entry that is not valid, with an unknown activity word included, does not count; a capability twice refuses the file.

use std::collections::HashSet;

use fs_core_value::{ActivityKind, CheckedName as _, CommandWord, KindName, ModuleName};
use serde_json::Value;

use super::CommandDeclaration;

/// The most entries one file may hold.
pub const MAX_COMMANDS: usize = 4096;

/// The declarations of `module` in `bytes`; none when the file is not JSON, has no `commands` array, is too long or has a capability twice.
/// An entry with a missing field, a bad name, an unknown activity word or the capability of another module is left out.
pub(super) fn declarations(bytes: &[u8], module: &ModuleName) -> Option<Vec<CommandDeclaration>> {
    let document: Value = serde_json::from_slice(bytes).ok()?;
    let entries = document.get("commands")?.as_array()?;
    if entries.len() > MAX_COMMANDS {
        return None;
    }
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for entry in entries {
        if let Some(capability) = entry.get("capability").and_then(Value::as_str)
            && !seen.insert(capability)
        {
            return None;
        }
        if let Some(declaration) = entry_of(entry, module) {
            found.push(declaration);
        }
    }
    Some(found)
}

fn entry_of(entry: &Value, module: &ModuleName) -> Option<CommandDeclaration> {
    let capability = entry.get("capability")?.as_str()?;
    let (owner, word) = capability.split_once('.')?;
    if owner != module.as_str() || word.contains('.') {
        return None;
    }
    Some(CommandDeclaration {
        word: CommandWord::parse(word).ok()?,
        kind: KindName::parse(entry.get("object")?.as_str()?).ok()?,
        activity: ActivityKind::parse(entry.get("activity")?.as_str()?).ok()?,
    })
}
