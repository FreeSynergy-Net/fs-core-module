//! The forms a module declares, read from its package data in the install folder.
//!
//! Pattern: Reader - every call opens the folder again through the trusted open and parses the file strictly; nothing is cached, so a
//! replaced package is seen at once.

use fs_core_value::{CheckedName as _, ModuleName};

use super::list::Installed;
use super::package::{DeclaredForm, MAX_FILE, PackageRefusal, read_forms};
use super::scan::FORMS;
use super::trusted::{Cause, Folder};

/// Why the declared forms of a module were not given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormsRefusal {
    /// No module of this name is installed.
    NotInstalled,
    /// The install folder, the module folder or the forms file failed its checks.
    Folder(Cause),
    /// The forms file is not valid.
    Package(PackageRefusal),
}

impl Installed {
    /// The forms the module declares; none when it has no forms file.
    ///
    /// # Errors
    /// [`FormsRefusal`].
    pub fn declared_forms(&self, name: &ModuleName) -> Result<Vec<DeclaredForm>, FormsRefusal> {
        let module = self.get(name).ok_or(FormsRefusal::NotInstalled)?;
        if module.forms_file.is_none() {
            return Ok(Vec::new());
        }
        let root = Folder::open_root(self.root()).map_err(FormsRefusal::Folder)?;
        let folder = root.sub(name.as_str()).map_err(FormsRefusal::Folder)?;
        let bytes = folder.read(FORMS, MAX_FILE).map_err(FormsRefusal::Folder)?;
        read_forms(&bytes).map_err(FormsRefusal::Package)
    }

    /// The bytes of the forms file of a module, as read through the trusted open (at most [`MAX_FILE`] bytes); empty when the module has
    /// no forms file. The text is the module's own declaration: the caller reads it with the description reader it owns.
    ///
    /// # Errors
    /// [`FormsRefusal`].
    pub fn forms_text(&self, name: &ModuleName) -> Result<Vec<u8>, FormsRefusal> {
        let module = self.get(name).ok_or(FormsRefusal::NotInstalled)?;
        if module.forms_file.is_none() {
            return Ok(Vec::new());
        }
        let root = Folder::open_root(self.root()).map_err(FormsRefusal::Folder)?;
        let folder = root.sub(name.as_str()).map_err(FormsRefusal::Folder)?;
        folder.read(FORMS, MAX_FILE).map_err(FormsRefusal::Folder)
    }
}

impl Installed {
    /// The bytes of the plain file `file` inside `module`, below the sub folders `path` (each opened without following a link and judged on
    /// the open handle), at most `max` bytes.
    pub(crate) fn read_in_module(
        &self,
        module: &ModuleName,
        path: &[&str],
        file: &str,
        max: u64,
    ) -> Result<Vec<u8>, Cause> {
        let mut folder = Folder::open_root(self.root())?.sub(module.as_str())?;
        for part in path {
            folder = folder.sub(part)?;
        }
        folder.read(file, max)
    }
}
