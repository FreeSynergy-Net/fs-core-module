//! The installed list answers the declaration question from the module's folder.
//!
//! Pattern: Adapter - [`Installed`] implements the port [`CommandDeclarations`]; every call reads through the one handle of the install
//! folder, then opens the module folder and the `catalog` folder through the trusted open (no link followed, owner and mode judged on
//! the open handle, plain file only, at most [`MAX_FILE`] bytes).

use fs_core_value::{CommandWord, ModuleName};

use super::parse::declarations;
use super::{CommandDeclaration, CommandDeclarations};
use crate::installed::{Installed, MAX_FILE};

const CATALOG: &str = "catalog";
const FILE: &str = "commands.json";

impl CommandDeclarations for Installed {
    fn declaration(&self, module: &ModuleName, word: &CommandWord) -> Option<CommandDeclaration> {
        self.get(module)?;
        let bytes = self
            .read_in_module(module, &[CATALOG], FILE, MAX_FILE)
            .ok()?;
        declarations(&bytes, module)?
            .into_iter()
            .find(|declaration| declaration.word == *word)
    }
}
