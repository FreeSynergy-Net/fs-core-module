//! The module host: the installed list, a starter, the socket folder and what is running.
//!
//! Pattern: Facade over Strategy (see the module doc). `ensure_running` is one bounded loop: try the socket, start the service once when
//! nobody listens, wait with growing pauses until `hello` is answered or the cold wait bound is over.

use std::collections::HashMap;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::shared::ModuleName;

use super::hello::{Attempt, hello};
use super::{Child, Connected, EnsureError, Levels, Limits, Mint, StartSpec, Starter, Why};
use crate::installed::Installed;

/// The folder inside the runtime folder that holds the sockets of the services. It must be a private folder of this person.
pub const SOCKET_FOLDER: &str = "fs-modules";

/// The longest socket path that fits `sun_path` on every Unix we build for.
const MAX_SOCKET_PATH: usize = 100;

/// The module host.
pub struct ModuleHost {
    pub(super) installed: Installed,
    pub(super) starter: Box<dyn Starter>,
    pub(super) runtime: PathBuf,
    pub(super) limits: Limits,
    pub(super) levels: Levels,
    pub(super) children: HashMap<ModuleName, Box<dyn Child>>,
}

impl ModuleHost {
    /// A host over the installed list; the sockets live in `runtime_dir` (the runtime folder of this person, absolute).
    #[must_use]
    pub fn new(
        installed: Installed,
        starter: Box<dyn Starter>,
        runtime_dir: &Path,
        limits: Limits,
        levels: Levels,
    ) -> Self {
        Self {
            installed,
            starter,
            runtime: runtime_dir.to_owned(),
            limits,
            levels,
            children: HashMap::new(),
        }
    }

    /// The installed list.
    #[must_use]
    pub fn installed(&self) -> &Installed {
        &self.installed
    }

    /// The installed list, to read the folder again.
    pub fn installed_mut(&mut self) -> &mut Installed {
        &mut self.installed
    }

    /// The socket of a module: one path in the private socket folder; the folder is made (mode 0700) when it is missing.
    ///
    /// # Errors
    /// [`Why::Socket`]: the runtime folder is not absolute, the socket folder is not private, or the path is too long.
    pub fn socket_of(&self, name: &ModuleName) -> Result<PathBuf, Why> {
        let folder = self.socket_folder();
        if !self.runtime.is_absolute() {
            return Err(Why::Socket);
        }
        if !folder.exists() {
            let _ = std::fs::DirBuilder::new().mode(0o700).create(&folder);
        }
        fs_core_os::check_private_dir(&folder).map_err(|_| Why::Socket)?;
        let socket = folder.join(format!("{name}.sock"));
        if socket.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(Why::Socket);
        }
        Ok(socket)
    }

    pub(super) fn socket_folder(&self) -> PathBuf {
        self.runtime.join(SOCKET_FOLDER)
    }

    fn dial(socket: &Path, wait: Duration) -> std::io::Result<UnixStream> {
        let stream = UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(wait))?;
        stream.set_write_timeout(Some(wait))?;
        Ok(stream)
    }

    /// Whether the service this host started is gone: forgets it, so the next try starts a new one.
    fn forget_dead(&mut self, name: &ModuleName) {
        if self.children.get_mut(name).is_some_and(|c| !c.alive()) {
            self.children.remove(name);
        }
    }

    fn start(
        &mut self,
        name: &ModuleName,
        socket: &Path,
        refused: std::io::ErrorKind,
    ) -> Result<(), EnsureError> {
        let module = self.installed.get(name).ok_or(EnsureError::NotInstalled)?;
        // nobody listens: a socket file that is left over from a service that ended is removed, then the service makes its own
        if refused == std::io::ErrorKind::ConnectionRefused {
            let _ = std::fs::remove_file(socket);
        }
        let spec = StartSpec {
            module: name.clone(),
            program: module.service.clone(),
            socket: socket.to_owned(),
        };
        let child = self
            .starter
            .start(&spec)
            .map_err(|_| EnsureError::Unreachable(Why::Start))?;
        self.children.insert(name.clone(), child);
        Ok(())
    }

    /// Makes sure the one service of `name` runs and says `hello` to it. When nobody listens the service is started (once); a cold first
    /// start is waited for until the cold wait bound. A service this call started that then proves unusable (a level too old or too new)
    /// is ended again.
    ///
    /// # Errors
    /// [`EnsureError`]: not installed, unreachable, version too old, version too new, no stamp, refused, bad answer.
    pub fn ensure_running(
        &mut self,
        name: &ModuleName,
        mint: &dyn Mint,
    ) -> Result<Connected, EnsureError> {
        if self.installed.get(name).is_none() {
            return Err(EnsureError::NotInstalled);
        }
        let socket = self.socket_of(name).map_err(EnsureError::Unreachable)?;
        let began = Instant::now();
        let mut started_here = false;
        let mut pause = self.limits.step_first;
        loop {
            let remaining = self.limits.cold_wait.saturating_sub(began.elapsed());
            let wait = remaining
                .min(self.limits.call)
                .max(Duration::from_millis(1));
            match Self::dial(&socket, wait) {
                Ok(stream) => {
                    match hello(stream, name, mint, self.levels, Some(self.limits.call)) {
                        Ok(connected) => return Ok(connected),
                        Err(Attempt::Retry) => {}
                        Err(Attempt::Final(error)) => {
                            if started_here {
                                self.end_started(name);
                            }
                            return Err(error);
                        }
                    }
                }
                Err(error) => {
                    self.forget_dead(name);
                    if started_here && !self.children.contains_key(name) {
                        return Err(EnsureError::Unreachable(Why::Start));
                    }
                    if !self.children.contains_key(name) {
                        self.start(name, &socket, error.kind())?;
                        started_here = true;
                    }
                }
            }
            if began.elapsed() >= self.limits.cold_wait {
                return Err(EnsureError::Unreachable(Why::ColdWait));
            }
            std::thread::sleep(pause.min(self.limits.cold_wait.saturating_sub(began.elapsed())));
            pause = (pause * 2).min(self.limits.step_longest);
        }
    }
}
