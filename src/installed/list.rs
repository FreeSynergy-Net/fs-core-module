//! The installed list itself: the `Registry` of the modules in the install folder and its live view, both from `fs-core-registry`.
//!
//! Pattern: Registry + Observer (see the module doc). The host is the only writer of the list: it re-reads the folder (`refresh`) and writes
//! under the one actor [`OPEN_ACTOR`], which the write rule of the list names. Readers hold [`Installed::view`]. This is the ONE file of the
//! crate that names the registry crate.

use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fs_core_registry::live::{Applied, LiveView, Owner, Position, Revision, Update};
use fs_core_registry::{Keyed, LogEntry, Refused, Registry, WriteRule};

use super::scan::scan;
use super::trusted::{Cause, FileIdentity, Folder};
use crate::update::ModuleFact;
use fs_core_value::{CheckedName as _, ModuleName};

/// The actor the module host writes its list under; the write rule of the list lets only this one write.
pub const OPEN_ACTOR: &str = "module-host";

/// One installed module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledModule {
    /// The module name (the name of its folder).
    pub name: ModuleName,
    /// The package version.
    pub version: String,
    /// The program file of its service.
    pub service: PathBuf,
    /// Which file the program file was when the folder was read; compared again right before a start.
    pub identity: FileIdentity,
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
    /// The cause word: one of [`Cause::word`], `PackageRefusal::word`, or the code of a refusal of the registry (`registry-write-not-allowed`, ...).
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

/// The program file of a module is not the file that was listed (replaced, or gone): read the folder again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceChanged {
    /// No module of this name is listed.
    NotListed,
    /// The file fails its checks now.
    Folder(Cause),
    /// The file is another file than the listed one.
    Replaced,
}

fn refused(key: &str, refusal: &Refused) -> Skipped {
    Skipped {
        folder: key.to_owned(),
        cause: refusal.code(),
    }
}

/// The installed modules.
pub struct Installed {
    root: PathBuf,
    handle: Folder,
    list: Registry<InstalledModule>,
    view: Arc<LiveView<Vec<InstalledModule>>>,
    position: u64,
    skipped: Vec<Skipped>,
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
        let handle = Folder::open_root(root).map_err(OpenRefused::Folder)?;
        Self::with_folder(root, handle, now_ms)
    }

    /// Reads the install folder from `handle`, a handle of it the caller opened once; `root` is its absolute path, used to name the
    /// files of the modules. The handle is judged again here (a folder, owned by this user, not writable by group or others), never
    /// trusted blindly. The host owns the handle from here: every read goes through it, the folder is never opened by its path again, and
    /// it is closed when the list is dropped. A caller that needs the folder afterwards passes a duplicate (`OwnedFd::try_clone`).
    ///
    /// # Errors
    /// [`OpenRefused`].
    pub fn open_handle(root: &Path, handle: OwnedFd, now_ms: u64) -> Result<Self, OpenRefused> {
        if !root.is_absolute() {
            return Err(OpenRefused::NotAbsolute);
        }
        let folder = Folder::from_handle(handle).map_err(OpenRefused::Folder)?;
        Self::with_folder(root, folder, now_ms)
    }

    fn with_folder(root: &Path, handle: Folder, now_ms: u64) -> Result<Self, OpenRefused> {
        let mut me = Self {
            root: root.to_owned(),
            handle,
            list: Registry::new().with_rule(WriteRule::only([OPEN_ACTOR])),
            view: Arc::new(LiveView::new(Owner::new(OPEN_ACTOR), None)),
            position: 0,
            skipped: Vec::new(),
        };
        me.refresh(now_ms).map_err(OpenRefused::Folder)?;
        Ok(me)
    }

    /// The one handle of the install folder, judged when this list was made; every read goes through it.
    pub(super) fn folder(&self) -> &Folder {
        &self.handle
    }

    /// Reads the folder again; the list, its revision, its log and the live view follow. Answers how many entries were added, removed
    /// or replaced (a module whose version or files changed is replaced). An entry the registry refuses is never lost silently: it is in
    /// [`Installed::skipped`] with the registry's refusal code as its cause.
    ///
    /// # Errors
    /// The [`Cause`] of the root; the list stays as it was.
    pub fn refresh(&mut self, now_ms: u64) -> Result<usize, Cause> {
        self.refresh_as(OPEN_ACTOR, now_ms)
    }

    /// [`Installed::refresh`] under the actor `actor`; the write rule of the list decides whether it may write (only [`OPEN_ACTOR`] may).
    ///
    /// # Errors
    /// The [`Cause`] of the root; the list stays as it was.
    pub fn refresh_as(&mut self, actor: &str, now_ms: u64) -> Result<usize, Cause> {
        let (found, mut skipped) = scan(&self.handle, &self.root)?;
        let gone: Vec<String> = self
            .list
            .iter()
            .filter(|old| found.iter().all(|new| new.name != old.name))
            .map(|old| old.name.to_string())
            .collect();
        let mut changes = 0;
        for key in gone {
            match self.list.remove_as(actor, &key, now_ms) {
                Ok(_) => changes += 1,
                Err(refusal) => skipped.push(refused(&key, &refusal)),
            }
        }
        for module in found {
            let key = module.name.to_string();
            if self.list.get(&key) == Some(&module) {
                continue;
            }
            if self.list.get(&key).is_some()
                && let Err(refusal) = self.list.remove_as(actor, &key, now_ms)
            {
                skipped.push(refused(&key, &refusal));
                continue;
            }
            match self.list.register_as(actor, Box::new(module), now_ms) {
                Ok(_) => changes += 1,
                Err(refusal) => skipped.push(refused(&key, &refusal)),
            }
        }
        self.skipped = skipped;
        if changes > 0 || self.position == 0 {
            self.publish(now_ms);
        }
        Ok(changes)
    }

    fn publish(&mut self, now_ms: u64) {
        let value: Vec<InstalledModule> = self.list.iter().cloned().collect();
        let revision = Revision(self.list.revision());
        self.position += 1;
        let position = Position(self.position);
        let update = if self.position == 1 {
            Update::Snapshot {
                position,
                revision,
                value,
            }
        } else {
            Update::Change {
                position,
                revision,
                value,
            }
        };
        let applied = self.view.apply(&Owner::new(OPEN_ACTOR), update, now_ms);
        debug_assert_eq!(applied, Applied::Accepted);
    }

    /// The live view of the list: readers hold this, never a copy.
    #[must_use]
    pub fn view(&self) -> Arc<LiveView<Vec<InstalledModule>>> {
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

    /// Opens the program file of `name` once, without following a link, and compares it with the file that was listed; right before a start.
    ///
    /// # Errors
    /// [`ServiceChanged`].
    pub fn recheck_service(&self, name: &ModuleName) -> Result<(), ServiceChanged> {
        let listed = self.get(name).ok_or(ServiceChanged::NotListed)?;
        let folder = self
            .handle
            .sub(name.as_str())
            .map_err(ServiceChanged::Folder)?;
        let now = folder
            .program(super::scan::SERVICE)
            .map_err(ServiceChanged::Folder)?;
        if now == listed.identity {
            Ok(())
        } else {
            Err(ServiceChanged::Replaced)
        }
    }
}
