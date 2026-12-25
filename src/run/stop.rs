//! Ending a service: the one this host started, or the one found behind the socket.
//!
//! Pattern: Command - `stop` is one word of the host; what runs behind it is told to end (never forced first), and only a process whose
//! socket this person owns and that runs as this person is ever signalled.

use crate::shared::ModuleName;

use super::{ModuleHost, StopError, Stopped};

impl ModuleHost {
    /// Ends a service that `ensure_running` started and found not usable.
    pub(super) fn end_started(&mut self, name: &ModuleName) {
        if let Some(mut child) = self.children.remove(name) {
            child.end(self.limits.end_grace);
        }
    }

    /// Ends the service of `name`. A service this host started is ended through its handle (end signal, after the grace time the kill).
    /// One that is found behind the socket (started before, or by an earlier run of the host) is ended by the process id the kernel
    /// measured on the socket, when it runs as the same user.
    ///
    /// # Errors
    /// [`StopError`]: the process behind the socket cannot be measured or is another user's; the end signal cannot be sent.
    pub fn stop(&mut self, name: &ModuleName) -> Result<Stopped, StopError> {
        if let Some(mut child) = self.children.remove(name) {
            child.end(self.limits.end_grace);
            return Ok(Stopped::Ended);
        }
        let socket = self.socket_folder().join(format!("{name}.sock"));
        let Ok(stream) = std::os::unix::net::UnixStream::connect(&socket) else {
            return Ok(Stopped::NotRunning);
        };
        let peer = fs_core_os::peer_facts(&stream).map_err(|_| StopError::Peer)?;
        if !fs_core_os::same_user(&peer) {
            return Err(StopError::Peer);
        }
        self.starter
            .end_process(peer.pid)
            .map_err(|e| StopError::End(e.kind()))?;
        Ok(Stopped::Ended)
    }
}
