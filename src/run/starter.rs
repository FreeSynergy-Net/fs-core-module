//! The start of a service process, behind a trait.
//!
//! Pattern: Strategy - [`Starter`] starts a program and gives a [`Child`] handle; [`ProcessStarter`] is the real one (`std::process`), tests
//! give a fake that starts a service thread. The host never names a process type.

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::shared::ModuleName;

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

/// Starts services and ends a process by its id.
pub trait Starter: Send + Sync {
    /// Starts the service of `spec`; it does not wait for it to listen.
    ///
    /// # Errors
    /// The system's error when the process cannot be started.
    fn start(&self, spec: &StartSpec) -> io::Result<Box<dyn Child>>;

    /// Asks the process `pid` to end (a service this host did not start itself, found behind its socket).
    ///
    /// # Errors
    /// The system's error when the signal cannot be sent.
    fn end_process(&self, pid: u32) -> io::Result<()>;
}

/// The real start: a child process with no input and no output of its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessStarter;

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
        let child = Command::new(&spec.program)
            .arg("--socket")
            .arg(&spec.socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Box::new(Process(child)))
    }

    fn end_process(&self, pid: u32) -> io::Result<()> {
        terminate(pid)
    }
}
