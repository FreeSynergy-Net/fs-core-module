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
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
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

    /// Whether `name` is a program file this host may start: a plain file with the checks of [`Folder::read`] and an execute bit for its owner.
    pub(crate) fn program(&self, name: &str) -> Result<(), Cause> {
        use std::os::unix::fs::MetadataExt as _;
        let (_, meta) = self.file(name)?;
        if meta.mode() & 0o100 == 0 {
            return Err(Cause::NotExecutable);
        }
        Ok(())
    }

    /// Whether a file of this name exists as anything (a link counts: it is then refused on the read, never skipped).
    pub(crate) fn has(&self, name: &str) -> bool {
        rustix::fs::statat(&self.handle, name, rustix::fs::AtFlags::SYMLINK_NOFOLLOW).is_ok()
    }
}
