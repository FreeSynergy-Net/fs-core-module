//! The installed list itself: the registry of the modules in the install folder and its live view.
//!
//! Pattern: Registry + Observer (see the module doc). The host is the only writer of the list: it re-reads the folder (`refresh`).
//! Readers hold [`Installed::view`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::installed_list::{Keyed, List, LogEntry, View};
use crate::shared::ModuleName;

use super::scan::scan;
use super::trusted::Cause;
use crate::update::ModuleFact;

/// One installed module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledModule {
    /// The module name (the name of its folder).
    pub name: ModuleName,
    /// The package version.
    pub version: String,
    /// The program file of its service.
    pub service: PathBuf,
    /// The file of the forms it declares; `None` when it declares none.
    pub forms_file: Option<PathBuf>,
}

impl Keyed for InstalledModule {
    fn key(&self) -> &str {
        self.name.as_str()
    }
}

impl From<&InstalledModule> for ModuleFact {
    fn from(module: &InstalledModule) -> Self {
        Self {
            name: module.name.to_string(),
            service: Some(module.service.clone()),
        }
    }
}

/// A folder of the install folder that is not listed, and why (one stable word).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The name of the folder.
    pub folder: String,
    /// The cause word: one of [`Cause::word`] or `PackageRefusal::word`.
    pub cause: &'static str,
}

/// Why the install folder was not opened. Nothing is listed then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpenRefused {
    /// The path is not absolute: the install folder is named in full, never taken from where the process stands.
    NotAbsolute,
    /// The folder itself failed its checks.
    Folder(Cause),
}

/// The installed modules.
pub struct Installed {
    root: PathBuf,
    list: List<InstalledModule>,
    view: Arc<View<InstalledModule>>,
    skipped: Vec<Skipped>,
    published: bool,
}

impl Installed {
    /// Reads the install folder `root` (an absolute path) at `now_ms` (monotonic milliseconds the caller read).
    ///
    /// # Errors
    /// [`OpenRefused`].
    pub fn open(root: &Path, now_ms: u64) -> Result<Self, OpenRefused> {
        if !root.is_absolute() {
            return Err(OpenRefused::NotAbsolute);
        }
        let mut me = Self {
            root: root.to_owned(),
            list: List::new(),
            view: Arc::new(View::new()),
            skipped: Vec::new(),
            published: false,
        };
        me.refresh(now_ms).map_err(OpenRefused::Folder)?;
        Ok(me)
    }

    /// Reads the folder again; the list, its revision, its log and the live view follow. Answers how many entries were added, removed
    /// or replaced (a module whose version or files changed is replaced).
    ///
    /// # Errors
    /// The [`Cause`] of the root; the list stays as it was.
    pub fn refresh(&mut self, now_ms: u64) -> Result<usize, Cause> {
        let (found, skipped) = scan(&self.root)?;
        self.skipped = skipped;
        let gone: Vec<String> = self
            .list
            .iter()
            .filter(|old| found.iter().all(|new| new.name != old.name))
            .map(|old| old.name.to_string())
            .collect();
        let mut changes = 0;
        for key in gone {
            self.list.remove(&key, now_ms);
            changes += 1;
        }
        for module in found {
            if self.list.get(module.name.as_str()) == Some(&module) {
                continue;
            }
            self.list.remove(module.name.as_str(), now_ms);
            self.list.register(module, now_ms);
            changes += 1;
        }
        // the first read always publishes, so a reader sees the list even when it is empty
        if changes > 0 || !self.published {
            self.publish();
        }
        Ok(changes)
    }

    fn publish(&mut self) {
        self.published = true;
        self.view
            .publish(self.list.revision(), self.list.iter().cloned().collect());
    }

    /// The live view of the list: readers hold this, never a copy.
    #[must_use]
    pub fn view(&self) -> Arc<View<InstalledModule>> {
        Arc::clone(&self.view)
    }

    /// The installed modules in name order.
    pub fn list(&self) -> impl Iterator<Item = &InstalledModule> {
        self.list.iter()
    }

    /// The module of this name.
    #[must_use]
    pub fn get(&self, name: &ModuleName) -> Option<&InstalledModule> {
        self.list.get(name.as_str())
    }

    /// The list revision: raised by every change.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.list.revision()
    }

    /// The entry log of the list, oldest first.
    pub fn log(&self) -> impl Iterator<Item = &LogEntry> {
        self.list.log()
    }

    /// The folders of the last read that were not listed, with their causes.
    #[must_use]
    pub fn skipped(&self) -> &[Skipped] {
        &self.skipped
    }

    /// The install folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The facts the update hook watches: one per installed module.
    #[must_use]
    pub fn facts(&self) -> Vec<ModuleFact> {
        self.list().map(ModuleFact::from).collect()
    }
}
