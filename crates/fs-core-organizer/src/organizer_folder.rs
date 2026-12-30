//! The check of the folder a made module gets, BEFORE its organizer makes it.
//!
//! Pattern: Guard - the folder is judged by the node (opened once without following a link; owner and mode are asked of the open handle),
//! after a plain look at the path: absolute, no `.` or `..`, below the data root, and no link on the way from the data root down.
//! Limit: the way below the data root is looked at by path, the final folder by handle; the ancestors above the data root are the job of
//! the trusted path rule of the node.

use std::path::{Component, Path};

use fs_core_os::{OsNode, PathFloor, PathTarget, Refusal, RefusedReason};

/// Why the folder of a module was refused. Each cause has one stable word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FolderRefused {
    /// The folder or the data root is not an absolute path, or the folder has a `.` or `..` part.
    NotAbsolute,
    /// The folder does not lie below the data root.
    OutsideRoot,
    /// There is no such folder.
    Missing,
    /// It is no folder (a file), or a link is on the way (a link is never followed).
    NotAFolder,
    /// The data root itself is not a trusted path of the node: a link, a foreign owner or a way others can write is met above or at it.
    DataRootUntrusted,
    /// It belongs to another user than the one the node names.
    OtherOwner,
    /// Its mode is not 0700.
    TooOpen,
    /// The node could not look (also: the family has no such part). Never read as yes.
    Unlookable,
}

impl FolderRefused {
    /// The cause of a refusal of the node's trusted-path rule on the data root: a refusal is `DataRootUntrusted`, an answer that is no
    /// clear refusal (the family has no such rule) is `Unlookable`, never a yes.
    #[must_use]
    pub const fn of_trusted_path(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Refused(_) => Self::DataRootUntrusted,
            _ => Self::Unlookable,
        }
    }

    /// The cause of a refusal of the node's private-folder part. The node's parts are sealed, so the rows of the other-owner and the
    /// unlookable cause go through this mapping. Anything the node says that is not a clear refusal is `Unlookable`, never a yes.
    #[must_use]
    pub const fn of_refusal(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Refused(reason) => match reason {
                RefusedReason::Gone => Self::Missing,
                RefusedReason::WrongKind | RefusedReason::SymbolicLink => Self::NotAFolder,
                RefusedReason::NotOwner => Self::OtherOwner,
                RefusedReason::NotPrivate | RefusedReason::WritableByOthers => Self::TooOpen,
                _ => Self::Unlookable,
            },
            _ => Self::Unlookable,
        }
    }

    /// The stable word of the cause.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::NotAbsolute => "not-absolute",
            Self::OutsideRoot => "outside-root",
            Self::Missing => "missing",
            Self::NotAFolder => "not-a-folder",
            Self::DataRootUntrusted => "data-root-untrusted",
            Self::OtherOwner => "other-owner",
            Self::TooOpen => "too-open",
            Self::Unlookable => "unlookable",
        }
    }
}

/// What a module folder must be: below `data_root`, and a private folder of the node's user.
pub struct FolderRule<'a> {
    /// The node that judges the folder.
    pub node: &'a dyn OsNode,
    /// The data root every module folder lies below (an absolute path).
    pub data_root: &'a Path,
}

impl FolderRule<'_> {
    /// Whether `folder` is a folder a module may get.
    ///
    /// # Errors
    /// [`FolderRefused`] names the first thing that is wrong.
    pub fn check(&self, folder: &Path) -> Result<(), FolderRefused> {
        if !folder.is_absolute() || !self.data_root.is_absolute() || has_dots(folder) {
            return Err(FolderRefused::NotAbsolute);
        }
        let below = folder
            .strip_prefix(self.data_root)
            .map_err(|_| FolderRefused::OutsideRoot)?;
        if below.as_os_str().is_empty() {
            // the root itself is not a module's folder
            return Err(FolderRefused::OutsideRoot);
        }
        // the data root is a trusted path of the node (no link, no foreign owner, no way others can write) before anything below it counts
        if let Err(refusal) =
            self.node
                .trusted_path()
                .judge(self.data_root, &PathFloor::Person, PathTarget::Folder)
        {
            return Err(FolderRefused::of_trusted_path(refusal));
        }
        let mut walked = self.data_root.to_path_buf();
        for part in below.components() {
            walked.push(part);
            match std::fs::symlink_metadata(&walked) {
                Ok(meta) if meta.file_type().is_symlink() => return Err(FolderRefused::NotAFolder),
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(FolderRefused::Missing);
                }
                Err(_) => return Err(FolderRefused::Unlookable),
            }
        }
        match self
            .node
            .private_folder()
            .open_private(folder, &fs_core_os::FolderOwner::ThisUser)
        {
            Ok(_handle) => Ok(()),
            Err(refusal) => Err(FolderRefused::of_refusal(refusal)),
        }
    }
}

fn has_dots(path: &Path) -> bool {
    path.components()
        .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
}
