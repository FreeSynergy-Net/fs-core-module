//! The bounds of running a module, as data with a changeable default.
//!
//! Pattern: Value Object - plain durations the owner of the host may change; nothing in the code waits for a time that is not here.

use std::time::Duration;

/// How long and how often the host waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most a cold first start may take from the start of the service to the answer of `hello` (a module that makes its database first
    /// listens before it answers).
    pub cold_wait: Duration,
    /// The first pause between two tries during the cold wait; it doubles up to [`Limits::step_longest`].
    pub step_first: Duration,
    /// The longest pause between two tries.
    pub step_longest: Duration,
    /// The most one call over the connection may wait for its answer; it stays set on the returned client.
    pub call: Duration,
    /// How many times a start is tried when the program file is "text file busy" (an installer has just written it and a handle is still
    /// open somewhere). Only that error is tried again.
    pub busy_tries: u32,
    /// The pause between two tries of a busy start.
    pub busy_pause: Duration,
    /// The most all the pauses of a busy start add up to (below the cold wait); after it the start is refused as `executable-busy`.
    pub busy_cap: Duration,
    /// How long a service is given to end after the end signal before it is killed.
    pub end_grace: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            cold_wait: Duration::from_secs(10),
            step_first: Duration::from_millis(10),
            step_longest: Duration::from_millis(250),
            call: Duration::from_secs(5),
            busy_tries: 40,
            busy_pause: Duration::from_millis(25),
            busy_cap: Duration::from_secs(1),
            end_grace: Duration::from_secs(3),
        }
    }
}
