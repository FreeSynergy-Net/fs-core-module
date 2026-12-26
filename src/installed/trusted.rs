//! The trusted open of the install folder: every folder and file is opened ONCE without following a link, and every question (what is it,
//! whose is it, who may write it) is asked of the open handle, never of the path a second time.
//!
//! Pattern: Guard - a [`Folder`] is a handle that passed the checks; a path swapped for a link between the check and the use cannot pass,
//! because nothing is looked up by path again. Sub folders and files are opened relative to the handle of their folder.

use std::fs::File;
use std::io::Read as _;
use std::os::fd::OwnedFd;
use std::path::Path;

use rustix::fs::{Dir, Mode, OFlags, openat};

/// Why something in the install folder was not accepted. Each cause has one stable word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cause {
    /// It is missing or cannot be opened (the system says what).
    Unreadable,
    /// A folder was expected and it is a file or a link (a link is never followed).
    NotAFolder,
    /// A plain file was expected and it is a folder, a link or something else.
    NotAFile,
    /// It belongs to another user.
    OtherOwner,
    /// Someone but the owner can write it (the permission bits that are set are named).
    Writable(u32),
    /// The file is longer than its limit.
    TooLarge,
    /// The program file cannot be run by its owner.
    NotExecutable,
}

impl Cause {
    /// The stable word of the cause.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::NotAFolder => "not-a-folder",
            Self::NotAFile => "not-a-file",
            Self::OtherOwner => "other-owner",
            Self::Writable(_) => "writable-by-others",
            Self::TooLarge => "too-large",
            Self::NotExecutable => "not-executable",
        }
    }
}

/// Which file a program file is: device, inode, size and change time. Taken at listing and compared again right before a start, so a
/// file replaced in between (also by a package manager) is seen and refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    /// The device.
    pub device: u64,
    /// The inode.
    pub inode: u64,
    /// The size in bytes.
    pub size: u64,
    /// The time of the last change: seconds and nanoseconds.
    pub changed: (i64, i64),
}

impl FileIdentity {
    pub(crate) fn of(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt as _;
        Self {
            device: meta.dev(),
            inode: meta.ino(),
            size: meta.size(),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }

    /// Whether a file given as device and inode is this file.
    #[must_use]
    pub fn same_inode(&self, device: u64, inode: u64) -> bool {
        self.device == device && self.inode == inode
    }

    /// Whether `meta` is the same file (device and inode only: the process behind `/proc/<pid>/exe` has no change time of its own).
    #[must_use]
    pub fn same_file(&self, meta: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        self.device == meta.dev() && self.inode == meta.ino()
    }
}

/// An open folder that passed the checks: a folder of this user that no one else can write.
pub(crate) struct Folder {
    handle: OwnedFd,
}

fn refusal(error: rustix::io::Errno, plain: Cause) -> Cause {
    // O_NOFOLLOW on a link is LOOP; O_DIRECTORY on a file is NOTDIR: both are "not what was expected", the rest is unreadable.
    if error == rustix::io::Errno::LOOP || error == rustix::io::Errno::NOTDIR {
        plain
    } else {
        Cause::Unreadable
    }
}

fn judge(meta: &std::fs::Metadata, owner: u32) -> Result<(), Cause> {
    use std::os::unix::fs::MetadataExt as _;
    if meta.uid() != owner {
        return Err(Cause::OtherOwner);
    }
    let loose = meta.mode() & 0o022;
    if loose == 0 {
        Ok(())
    } else {
        Err(Cause::Writable(loose))
    }
}

impl Folder {
    /// The root of the install folder: opened without following a link, a folder, owned by this user, not writable by group or others.
    pub(crate) fn open_root(path: &Path) -> Result<Self, Cause> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let handle = rustix::fs::open(path, flags, Mode::empty())
            .map_err(|e| refusal(e, Cause::NotAFolder))?;
        Self::judged(handle)
    }

    /// The root of the install folder from a handle the caller already opened: judged again here (a folder, owned by this user, not
    /// writable by group or others), never trusted blindly.
    pub(crate) fn from_handle(handle: OwnedFd) -> Result<Self, Cause> {
        Self::judged(handle)
    }

    fn judged(handle: OwnedFd) -> Result<Self, Cause> {
        let file = File::from(handle);
        let meta = file.metadata().map_err(|_| Cause::Unreadable)?;
        if !meta.is_dir() {
            return Err(Cause::NotAFolder);
        }
        judge(&meta, rustix::process::geteuid().as_raw())?;
        Ok(Self {
            handle: file.into(),
        })
    }

    /// The names in this folder, sorted; a name that is not UTF-8 is left out.
    pub(crate) fn names(&self) -> Result<Vec<String>, Cause> {
        let dir = Dir::read_from(&self.handle).map_err(|_| Cause::Unreadable)?;
        let mut names = Vec::new();
        for entry in dir {
            let entry = entry.map_err(|_| Cause::Unreadable)?;
            if let Ok(name) = entry.file_name().to_str()
                && name != "."
                && name != ".."
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// A folder inside this one, with the same checks.
    pub(crate) fn sub(&self, name: &str) -> Result<Self, Cause> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let handle = openat(&self.handle, name, flags, Mode::empty())
            .map_err(|e| refusal(e, Cause::NotAFolder))?;
        Self::judged(handle)
    }

    fn file(&self, name: &str) -> Result<(File, std::fs::Metadata), Cause> {
        // NONBLOCK: opening a pipe someone put in place of the file must not wait for a writer; it is then refused as not a plain file.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let handle = openat(&self.handle, name, flags, Mode::empty())
            .map_err(|e| refusal(e, Cause::NotAFile))?;
        let file = File::from(handle);
        let meta = file.metadata().map_err(|_| Cause::Unreadable)?;
        if !meta.is_file() {
            return Err(Cause::NotAFile);
        }
        judge(&meta, rustix::process::geteuid().as_raw())?;
        Ok((file, meta))
    }

    /// The bytes of a plain file in this folder: no link, owned by this user, not writable by others, at most `max` bytes.
    pub(crate) fn read(&self, name: &str, max: u64) -> Result<Vec<u8>, Cause> {
        let (file, _) = self.file(name)?;
        let mut bytes = Vec::new();
        file.take(max + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Cause::Unreadable)?;
        if bytes.len() as u64 > max {
            return Err(Cause::TooLarge);
        }
        Ok(bytes)
    }

    /// The identity of `name` when it is a program file this host may start: a plain file with the checks of [`Folder::read`] and an execute
    /// bit for its owner.
    pub(crate) fn program(&self, name: &str) -> Result<FileIdentity, Cause> {
        use std::os::unix::fs::MetadataExt as _;
        let (_, meta) = self.file(name)?;
        if meta.mode() & 0o100 == 0 {
            return Err(Cause::NotExecutable);
        }
        Ok(FileIdentity::of(&meta))
    }

    /// Whether a file of this name exists as anything (a link counts: it is then refused on the read, never skipped).
    pub(crate) fn has(&self, name: &str) -> bool {
        rustix::fs::statat(&self.handle, name, rustix::fs::AtFlags::SYMLINK_NOFOLLOW).is_ok()
    }
}
