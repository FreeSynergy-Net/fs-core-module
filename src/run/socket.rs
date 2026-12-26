//! The private folder of the sockets, held as an open handle.
//!
//! Pattern: Guard - the folder is opened ONCE through the private-dir check of `fs-core-os` and the handle is kept; the host connects through
//! the handle (`/proc/self/fd/N/<name>.sock`), so a path swapped for a link after the check cannot send a connect elsewhere. The path
//! handed to a service to listen on is the real path (a started process cannot take the handle); that one step stays path-based.

use std::os::fd::AsRawFd as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

use super::{SOCKET_FOLDER, Why};
use fs_core_value::ModuleName;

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
    pub(super) fn open(runtime: &Path, create: bool) -> Result<Option<Self>, Why> {
        if !runtime.is_absolute() {
            return Err(Why::Socket);
        }
        let path = runtime.join(SOCKET_FOLDER);
        if create && !path.exists() {
            let _ = std::fs::DirBuilder::new().mode(0o700).create(&path);
        }
        match fs_core_os::this_node().private_folder().open_private(&path) {
            Ok(handle) => Ok(Some(Self { handle, path })),
            // The folder is not there: only a path that is really absent is "nothing running"; any other refusal is an error.
            Err(fs_core_os::Refusal::Refused(fs_core_os::RefusedReason::Unlookable))
                if !create
                    && std::fs::symlink_metadata(&path)
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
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
        let socket = self.path.join(format!("{name}.sock"));
        if socket.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(Why::Socket);
        }
        Ok(socket)
    }

    /// The socket path of a module through the open handle, to connect to.
    pub(super) fn through_handle(&self, name: &ModuleName) -> PathBuf {
        if cfg!(target_os = "linux") {
            PathBuf::from(format!(
                "/proc/self/fd/{}/{name}.sock",
                self.handle.handle().as_raw_fd()
            ))
        } else {
            self.path.join(format!("{name}.sock"))
        }
    }
}
