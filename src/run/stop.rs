//! Ending a service: the one this host started, or the one found behind the socket.
//!
//! Pattern: Command + Guard - `stop` is one word of the host; what runs behind it is told to end (never forced first). A service found
//! behind the socket is signalled only when (1) the socket folder is the private one, opened as a handle, (2) the peer runs as this user,
//! (3) the process is held by a pidfd BEFORE it is measured a second time and the two measurements are equal (a reused process id has
//! another start time), and (4) the image of THAT pidfd (`node.process_image().image_of`) is the installed service file of the module; the
//! signal goes through the same pidfd.

use std::sync::PoisonError;

use super::socket::{SocketDir, provider_of};
use super::{Image, ModuleHost, StopError, Stopped};
use crate::installed::InstalledModule;
use fs_core_value::ModuleName;

const DELETED: &str = " (deleted)";

/// Whether the image of a held process is the program file of `module`: the same file, or (a file replaced by a package manager after
/// the start) the path of the installed service.
fn runs(image: &Image, module: &InstalledModule) -> bool {
    if module.identity.same_inode(image.device, image.inode) {
        return true;
    }
    let target = image.path.to_string_lossy();
    let target = target.strip_suffix(DELETED).unwrap_or(&target);
    std::fs::canonicalize(&module.service)
        .is_ok_and(|service| service.as_os_str().to_string_lossy() == target)
}

impl ModuleHost {
    /// Ends a service that `ensure_running` started and found not usable.
    pub(super) fn end_started(&self, name: &ModuleName) {
        let child = self.children().remove(name);
        if let Some(mut child) = child {
            child.end(self.limits.end_grace);
        }
    }

    /// Ends the service of `name`. A service this host started is ended through its handle (end signal, after the grace time the kill).
    /// One that is found behind the socket (started before, or by an earlier run of the host) is ended through a pidfd after the checks
    /// named in the module doc.
    ///
    /// # Errors
    /// [`StopError`]; nothing was signalled then.
    pub fn stop(&self, name: &ModuleName) -> Result<Stopped, StopError> {
        // a stop during a start of the same module WAITS for that start (the module lock), then ends what it started
        let lock = self.module_lock(name);
        let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let started = self.children().remove(name);
        if let Some(mut child) = started {
            child.end(self.limits.end_grace);
            return Ok(Stopped::Ended);
        }
        let Some(dir) = SocketDir::open(self.node.as_ref(), &self.runtime, false)
            .map_err(|_| StopError::Socket)?
        else {
            return Ok(Stopped::NotRunning);
        };
        let provider = provider_of(name).map_err(|_| StopError::Socket)?;
        let node = self.node.as_ref();
        // the family checks who owns the other end before the first byte (another owner is refused here, nobody listening is not running)
        let Ok(link) = node.link().connect(&dir.place(&provider)) else {
            return Ok(Stopped::NotRunning);
        };
        let end = link.end();
        let first = node.peer().peer_of(end).map_err(|_| StopError::Peer)?;
        // An answer that cannot be given on this family (away) is as good as a refusal: not the same user.
        if !node.peer().is_same_user(&first).unwrap_or(false) {
            return Err(StopError::Peer);
        }
        let installed = self.installed();
        let module = installed.get(name).ok_or(StopError::NotInstalled)?;
        let held = self
            .starter
            .hold(first.pid)
            .map_err(|_| StopError::Changed)?;
        let second = node.peer().peer_of(end).map_err(|_| StopError::Changed)?;
        if second != first {
            return Err(StopError::Changed);
        }
        let image = held.image().map_err(|_| StopError::Changed)?;
        if !runs(&image, module) {
            return Err(StopError::NotTheService);
        }
        held.end().map_err(|e| StopError::End(e.kind()))?;
        Ok(Stopped::Ended)
    }
}
