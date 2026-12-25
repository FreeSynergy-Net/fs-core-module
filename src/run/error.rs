//! The refusals of `ensure_running` and `stop`: one stable word each.
//!
//! Pattern: Value Object - closed sets of causes; the caller shows or audits the word, nothing is guessed from a message text.

use std::io::ErrorKind;

/// Where an unreachable module failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Why {
    /// The socket folder of the runtime folder is not private, or the socket path does not fit.
    Socket,
    /// The service could not be started, or it ended during the start.
    Start,
    /// The program file stayed "text file busy" for the whole bound of a start (cause `executable-busy`).
    ExecutableBusy,
    /// The service did not answer `hello` within the cold wait bound.
    ColdWait,
}

impl Why {
    /// The stable cause word.
    #[must_use]
    pub const fn cause(self) -> &'static str {
        match self {
            Self::Socket => "socket",
            Self::Start => "start",
            Self::ExecutableBusy => "executable-busy",
            Self::ColdWait => "cold-wait",
        }
    }
}

/// Why `ensure_running` gave no connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnsureError {
    /// No module of this name is installed.
    NotInstalled,
    /// The service cannot be reached.
    Unreachable(Why),
    /// The program file is not the file that was listed (replaced, or gone): the list must be read again.
    ServiceChanged,
    /// The module speaks a level below the minimum of this host.
    VersionTooOld {
        /// The level the module said.
        said: u32,
        /// The lowest level this host works with.
        minimum: u32,
    },
    /// The module speaks a level above what this host knows.
    VersionTooNew {
        /// The level the module said.
        said: u32,
        /// The highest level this host knows.
        maximum: u32,
    },
    /// The caller of [`super::Mint`] gave no stamp for the connection.
    NoStamp,
    /// The module refused the call (its door check said no).
    Refused,
    /// The module answered, but not with a `hello` answer.
    BadAnswer,
}

impl EnsureError {
    /// The stable word of the refusal.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::NotInstalled => "module-not-installed",
            Self::ServiceChanged => "module-service-changed",
            Self::Unreachable(_) => "module-unreachable",
            Self::VersionTooOld { .. } => "module-version-too-old",
            Self::VersionTooNew { .. } => "module-version-too-new",
            Self::NoStamp => "module-no-stamp",
            Self::Refused => "module-refused",
            Self::BadAnswer => "module-bad-answer",
        }
    }
}

/// What `stop` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// A service was running and was told to end.
    Ended,
    /// No service of this module was running.
    NotRunning,
}

/// Why `stop` could not end a running service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StopError {
    /// The runtime folder or the socket folder is not usable (not absolute, not private).
    Socket,
    /// Something answers behind the socket, but no module of this name is installed to compare it with.
    NotInstalled,
    /// The process behind the socket could not be measured, or it runs as another user.
    Peer,
    /// The process behind the socket is gone or is not the process that was measured first (a reused process id): nothing was signalled.
    Changed,
    /// The process behind the socket does not run the installed service file of the module: nothing was signalled.
    NotTheService,
    /// The end signal could not be sent (the system says what).
    End(ErrorKind),
}
