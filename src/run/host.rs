//! The module host: the installed list, a starter, the socket folder and what is running.
//!
//! Pattern: Facade over Strategy (see the module doc). `ensure_running` is one bounded loop: try the socket, start the service once when
//! nobody listens, wait with growing pauses until `hello` is answered or the cold wait bound is over.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

use fs_core_os::{Link, OsNode, Refusal, RefusedReason};
use fs_core_value::{ModuleName, ProviderName};

use super::hello::{Attempt, hello};
use super::socket::{SocketDir, provider_of};
use super::{
    Child, Connected, EnsureError, Levels, Limits, Mint, StartRefused, StartSpec, Starter, Why,
    start_bounded,
};
use crate::installed::{Cause, Installed};

/// The folder inside the runtime folder that holds the sockets of the services. It must be a private folder of this person.
pub const SOCKET_FOLDER: &str = "fs-modules";

/// The node of this build, passed in by the composition root (the family is chosen there, never in this crate). A node is `Send + Sync`.
pub type Node = &'static dyn OsNode;

/// Why a dial gave no link.
enum Dial {
    /// Nobody listens at the name (a socket that is left over counts): the service is started.
    Nobody,
    /// The family refused (another owner, something that is no socket, no link part): final.
    Refused,
}

/// The module host.
pub struct ModuleHost {
    pub(super) node: Node,
    installed: RwLock<Installed>,
    pub(super) starter: Box<dyn Starter>,
    pub(super) runtime: PathBuf,
    pub(super) limits: Limits,
    pub(super) levels: Levels,
    children: Mutex<HashMap<ModuleName, Box<dyn Child>>>,
    locks: Mutex<HashMap<ModuleName, Arc<Mutex<()>>>>,
}

impl ModuleHost {
    /// A host over the installed list; the sockets live in `runtime_dir` (the runtime folder of this person, absolute). The `node` is the
    /// family of this build: the link, the private folder and the peer facts all come through it.
    #[must_use]
    pub fn new(
        node: Node,
        installed: Installed,
        starter: Box<dyn Starter>,
        runtime_dir: &Path,
        limits: Limits,
        levels: Levels,
    ) -> Self {
        Self {
            node,
            installed: RwLock::new(installed),
            starter,
            runtime: runtime_dir.to_owned(),
            limits,
            levels,
            children: Mutex::new(HashMap::new()),
            locks: Mutex::new(HashMap::new()),
        }
    }

    /// The installed list, to read; held only briefly (never across a start, a handshake or a stop).
    pub fn installed(&self) -> RwLockReadGuard<'_, Installed> {
        self.installed
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the install folder again (a short write lock of the list).
    ///
    /// # Errors
    /// The [`Cause`] of the install folder.
    pub fn refresh_installed(&self, now_ms: u64) -> Result<usize, Cause> {
        self.installed
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .refresh(now_ms)
    }

    /// The bookkeeping map of the services this host started: a short lock, never held across a start, a socket read or a wait.
    pub(super) fn children(&self) -> MutexGuard<'_, HashMap<ModuleName, Box<dyn Child>>> {
        self.children.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock of ONE module: taken for its start, handshake and stop. Another module has another lock, so modules start in parallel.
    pub(super) fn module_lock(&self, name: &ModuleName) -> Arc<Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(locks.entry(name.clone()).or_default())
    }

    /// The socket of a module: one path in the private socket folder, opened as a handle (see `SocketDir`); the folder is made (mode
    /// 0700) when it is missing.
    ///
    /// # Errors
    /// [`Why::Socket`]: the runtime folder is not absolute, the socket folder is not private, or the path is too long.
    pub fn socket_of(&self, name: &ModuleName) -> Result<PathBuf, Why> {
        SocketDir::open(self.node, &self.runtime, true)?
            .ok_or(Why::Socket)?
            .real(name)
    }

    /// Connects through the link part of the node; the bound of one read and one write is `wait` (a silent service ends a call at it).
    fn dial(&self, dir: &SocketDir, provider: &ProviderName, wait: Duration) -> Result<Link, Dial> {
        let mut link = match self.node.link().connect(&dir.place(provider)) {
            Ok(link) => link,
            Err(Refusal::Refused(RefusedReason::Gone)) => return Err(Dial::Nobody),
            Err(_) => return Err(Dial::Refused),
        };
        link.set_read_bound(Some(wait)).map_err(|_| Dial::Refused)?;
        link.set_write_bound(Some(wait))
            .map_err(|_| Dial::Refused)?;
        Ok(link)
    }

    /// Whether the service this host started is gone: forgets it, so the next try starts a new one.
    fn forget_dead(&self, name: &ModuleName) {
        let mut children = self.children();
        if children.get_mut(name).is_some_and(|c| !c.alive()) {
            children.remove(name);
        }
    }

    fn start(&self, name: &ModuleName, socket: &Path) -> Result<(), EnsureError> {
        // the program file is opened once more and compared with the file that was listed: a replaced file is refused, never started
        let program = {
            let installed = self.installed();
            installed
                .recheck_service(name)
                .map_err(|_| EnsureError::ServiceChanged)?;
            installed
                .get(name)
                .ok_or(EnsureError::NotInstalled)?
                .service
                .clone()
        };
        // nobody listens: the service makes its own socket; a left-over file is the family's listen to judge (it takes the lock first and
        // removes a stale one only when nobody answers), never removed here by path
        let spec = StartSpec {
            module: name.clone(),
            program,
            socket: socket.to_owned(),
        };
        let unchanged = || self.installed().recheck_service(name).is_ok();
        let child = start_bounded(self.starter.as_ref(), &spec, &self.limits, &unchanged).map_err(
            |refused| match refused {
                StartRefused::Changed => EnsureError::ServiceChanged,
                StartRefused::Busy => EnsureError::Unreachable(Why::ExecutableBusy),
                StartRefused::Failed(_) => EnsureError::Unreachable(Why::Start),
            },
        )?;
        self.children().insert(name.clone(), child);
        Ok(())
    }

    /// Makes sure the one service of `name` runs and says `hello` to it. When nobody listens the service is started (once); a cold first
    /// start is waited for until the cold wait bound. A service this call started that then proves unusable (a level too old or too new)
    /// is ended again.
    ///
    /// # Errors
    /// [`EnsureError`]: not installed, unreachable, version too old, version too new, no stamp, refused, bad answer.
    pub fn ensure_running(
        &self,
        name: &ModuleName,
        mint: &dyn Mint,
    ) -> Result<Connected, EnsureError> {
        if self.installed().get(name).is_none() {
            return Err(EnsureError::NotInstalled);
        }
        // one start at a time per module: a second caller of the SAME module waits here, then finds the service the first one started
        // (its own connection to the same service, no second process); another module has another lock
        let lock = self.module_lock(name);
        let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = SocketDir::open(self.node, &self.runtime, true)
            .map_err(EnsureError::Unreachable)?
            .ok_or(EnsureError::Unreachable(Why::Socket))?;
        let socket = dir.real(name).map_err(EnsureError::Unreachable)?;
        let provider = provider_of(name).map_err(EnsureError::Unreachable)?;
        let began = Instant::now();
        let mut started_here = false;
        let mut pause = self.limits.step_first;
        loop {
            let remaining = self.limits.cold_wait.saturating_sub(began.elapsed());
            let wait = remaining
                .min(self.limits.call)
                .max(Duration::from_millis(1));
            match self.dial(&dir, &provider, wait) {
                Ok(link) => match hello(link, name, mint, self.levels, Some(self.limits.call)) {
                    Ok(connected) => return Ok(connected),
                    Err(Attempt::Retry) => {}
                    Err(Attempt::Final(error)) => {
                        if started_here {
                            self.end_started(name);
                        }
                        return Err(error);
                    }
                },
                Err(Dial::Refused) => return Err(EnsureError::Unreachable(Why::Socket)),
                Err(Dial::Nobody) => {
                    self.forget_dead(name);
                    let held = self.children().contains_key(name);
                    if started_here && !held {
                        return Err(EnsureError::Unreachable(Why::Start));
                    }
                    if !held {
                        self.start(name, &socket)?;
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
