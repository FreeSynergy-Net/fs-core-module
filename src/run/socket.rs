//! The private folder of the sockets, held as an open handle.
//!
//! Pattern: Guard - the folder is opened ONCE through the private-folder part of the node and the handle is kept; the host connects through
//! the link part of the node with the open folder and one plain name ([`ListenPlace`]), so a path swapped for a link after the check cannot
//! send a connect elsewhere (the family does the handle work). The path handed to a service to listen on is the real path (a started
//! process cannot take the handle); that one step stays path-based.

use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

use super::{SOCKET_FOLDER, Why};
use fs_core_os::{ListenPlace, OsNode};
use fs_core_value::{CheckedName as _, ModuleName, ProviderName};

/// The longest socket path that fits `sun_path` on every Unix we build for.
const MAX_SOCKET_PATH: usize = 100;

/// An open private socket folder.
pub(super) struct SocketDir {
    handle: fs_core_os::PrivateFolder,
    path: PathBuf,
}

impl SocketDir {
    /// Opens the socket folder inside `runtime` (an absolute path); with `create` it is made (mode 0700) when missing, without it a missing
    /// folder is `Ok(None)`.
    ///
    /// # Errors
    /// [`Why::Socket`]: the runtime folder is not absolute, or the socket folder is not a private folder of this user.
    pub(super) fn open(
        node: &dyn OsNode,
        runtime: &Path,
        create: bool,
    ) -> Result<Option<Self>, Why> {
        if !runtime.is_absolute() {
            return Err(Why::Socket);
        }
        let path = runtime.join(SOCKET_FOLDER);
        if create && !path.exists() {
            let _ = std::fs::DirBuilder::new().mode(0o700).create(&path);
        }
        match node
            .private_folder()
            .open_private(&path, &fs_core_os::FolderOwner::ThisUser)
        {
            Ok(handle) => Ok(Some(Self { handle, path })),
            // The folder is not there (`Gone`): nothing is running; any other refusal is an error.
            Err(fs_core_os::Refusal::Refused(fs_core_os::RefusedReason::Gone)) if !create => {
                Ok(None)
            }
            Err(_) => Err(Why::Socket),
        }
    }

    /// The socket path of a module, to hand to its service.
    ///
    /// # Errors
    /// [`Why::Socket`]: the path does not fit.
    pub(super) fn real(&self, name: &ModuleName) -> Result<PathBuf, Why> {
        let socket = self.path.join(name.as_str());
        if socket.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(Why::Socket);
        }
        Ok(socket)
    }

    /// The place of a module's socket: the open folder and the one plain name below it, to connect to or to listen at.
    pub(super) fn place<'a>(&'a self, provider: &'a ProviderName) -> ListenPlace<'a> {
        ListenPlace::new(&self.handle, provider)
    }
}

/// The provider name of a module. Not a plain `From`: the name goes through the checked constructor of [`ProviderName`] and a name its
/// rules refuse is refused here, so the two spellings can never drift apart silently.
///
/// # Errors
/// [`Why::Socket`]: the name is not a provider name.
pub(super) fn provider_of(name: &ModuleName) -> Result<ProviderName, Why> {
    ProviderName::parse(name.as_str()).map_err(|_| Why::Socket)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two spellings cannot drift: every shape a module name may have becomes the provider name with the same text (the checked
    /// constructor would refuse a shape its rules refuse, and `provider_of` would then say `Why::Socket`).
    #[test]
    fn a_module_name_becomes_the_provider_name_with_the_same_text() {
        for text in ["a", "tasks", "net-tool", "a1", "x-1-y", &"a".repeat(63)] {
            let module = ModuleName::parse(text).expect("a module name");
            let provider = provider_of(&module).expect("a provider name");
            assert_eq!(provider.as_str(), module.as_str());
        }
    }
}
