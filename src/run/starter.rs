//! The start of a service process, behind a trait.
//!
//! Pattern: Strategy - [`Starter`] starts a program and gives a [`Child`] handle; [`ProcessStarter`] is the real one (`std::process`), tests
//! give a fake that starts a service thread. The host never names a process type.

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use fs_core_value::ModuleName;

use super::Limits;

/// Why a bounded start gave no process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartRefused {
    /// The program file stayed "text file busy" for the whole bound.
    Busy,
    /// The program file is not the file that was listed (checked before EVERY try): nothing is started.
    Changed,
    /// Another error: it is not tried again.
    Failed(io::ErrorKind),
}

/// Starts through `starter`, trying again ONLY when the program file is "text file busy" (an installer just wrote it): at most
/// `limits.busy_tries` tries, `limits.busy_pause` apart, and never more than `limits.busy_cap` of waiting in all. "Busy" means the file is
/// open for writing right then, so `unchanged` (the check of the program file against the identity taken at listing) runs before EVERY
/// try, the first included; a file that moved is [`StartRefused::Changed`] and is never started.
///
/// # Errors
/// [`StartRefused`].
pub fn start_bounded(
    starter: &dyn Starter,
    spec: &StartSpec,
    limits: &Limits,
    unchanged: &dyn Fn() -> bool,
) -> Result<Box<dyn Child>, StartRefused> {
    let began = Instant::now();
    let mut tries = 0;
    loop {
        if !unchanged() {
            return Err(StartRefused::Changed);
        }
        match starter.start(spec) {
            Ok(child) => return Ok(child),
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy => {
                tries += 1;
                let waited = began.elapsed();
                if tries >= limits.busy_tries || waited + limits.busy_pause > limits.busy_cap {
                    return Err(StartRefused::Busy);
                }
                std::thread::sleep(limits.busy_pause);
            }
            Err(e) => return Err(StartRefused::Failed(e.kind())),
        }
    }
}

/// What a start needs: which module, which program, and the one socket the service must listen on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartSpec {
    /// The module.
    pub module: ModuleName,
    /// The program file of its service (from the installed list).
    pub program: PathBuf,
    /// The socket path the service listens on; the program gets it as `--socket <path>`.
    pub socket: PathBuf,
}

/// A service this host started.
pub trait Child: Send {
    /// Whether the process still runs.
    fn alive(&mut self) -> bool;

    /// Asks the process to end and, after `grace`, ends it for good.
    fn end(&mut self, grace: Duration);
}

/// What program a held process runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// The resolved path of the program file (what its image points to).
    pub path: PathBuf,
    /// The device of that file.
    pub device: u64,
    /// The inode of that file.
    pub inode: u64,
}

/// A process this host holds by a handle that cannot name another process later (a pidfd): signalling it can never hit a reused process id.
pub trait Held {
    /// Which program file the held process runs (device and inode of the file behind its image), asked of the handle, so the answer is
    /// about THIS process.
    ///
    /// # Errors
    /// The system's error when the process is gone or cannot be looked at.
    fn image(&self) -> io::Result<Image>;

    /// Asks the held process to end.
    ///
    /// # Errors
    /// The system's error when the signal cannot be sent (the process is gone, for one).
    fn end(&self) -> io::Result<()>;
}

/// Starts services and holds a running process by its id.
pub trait Starter: Send + Sync {
    /// Starts the service of `spec`; it does not wait for it to listen.
    ///
    /// # Errors
    /// The system's error when the process cannot be started.
    fn start(&self, spec: &StartSpec) -> io::Result<Box<dyn Child>>;

    /// Takes hold of the process `pid` (a service this host did not start itself, found behind its socket). The caller then checks that it
    /// is still the process it measured, and only then ends it through the handle.
    ///
    /// # Errors
    /// The system's error when the process is gone, or when this system has no such handle (only Linux has one: elsewhere `Unsupported`).
    fn hold(&self, pid: u32) -> io::Result<Box<dyn Held>>;
}

/// The names of the environment variables a started service gets; the rest of the environment is not passed. Data: the owner of the host
/// may change the list (a home folder is added only for a module that needs it).
pub const DEFAULT_ENV: [&str; 3] = ["XDG_RUNTIME_DIR", "LANG", "LANGUAGE"];

/// The real start: a child process with no input and no output of its own and only the named environment variables.
#[derive(Clone)]
pub struct ProcessStarter {
    node: super::Node,
    env: Vec<String>,
}

impl std::fmt::Debug for ProcessStarter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcessStarter")
            .field("node", &self.node.name())
            .field("env", &self.env)
            .finish()
    }
}

impl ProcessStarter {
    /// A starter that passes exactly the variables of `names` (those that are set); `node` is the family of this build (the process image).
    #[must_use]
    pub fn passing(node: super::Node, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            node,
            env: names.into_iter().map(Into::into).collect(),
        }
    }
}

struct Pidfd(std::os::fd::OwnedFd, super::Node);

impl Held for Pidfd {
    #[cfg(target_os = "linux")]
    fn image(&self) -> io::Result<Image> {
        let image = self
            .1
            .process_image()
            .image_of(std::os::fd::AsFd::as_fd(&self.0))
            .map_err(|_| io::Error::from(io::ErrorKind::NotFound))?;
        Ok(Image {
            path: image.path,
            device: image.device,
            inode: image.inode,
        })
    }

    #[cfg(not(target_os = "linux"))]
    fn image(&self) -> io::Result<Image> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    #[cfg(target_os = "linux")]
    fn end(&self) -> io::Result<()> {
        rustix::process::pidfd_send_signal(&self.0, rustix::process::Signal::TERM)
            .map_err(io::Error::from)
    }

    #[cfg(not(target_os = "linux"))]
    fn end(&self) -> io::Result<()> {
        let _ = &self.0;
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

struct Process(std::process::Child);

fn terminate(pid: u32) -> io::Result<()> {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).map_err(io::Error::from)
}

impl Child for Process {
    fn alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }

    fn end(&mut self, grace: Duration) {
        if terminate(self.0.id()).is_err() {
            let _ = self.0.kill();
        }
        let until = Instant::now() + grace;
        while Instant::now() < until {
            if !self.alive() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Starter for ProcessStarter {
    fn start(&self, spec: &StartSpec) -> io::Result<Box<dyn Child>> {
        let mut command = Command::new(&spec.program);
        command.env_clear();
        for name in &self.env {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let child = command
            .arg("--socket")
            .arg(&spec.socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Box::new(Process(child)))
    }

    #[cfg(target_os = "linux")]
    fn hold(&self, pid: u32) -> io::Result<Box<dyn Held>> {
        let pid = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let fd = rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty())
            .map_err(io::Error::from)?;
        Ok(Box::new(Pidfd(fd, std::sync::Arc::clone(&self.node))))
    }

    #[cfg(not(target_os = "linux"))]
    fn hold(&self, _pid: u32) -> io::Result<Box<dyn Held>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}
