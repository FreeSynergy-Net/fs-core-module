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
            end_grace: Duration::from_secs(3),
        }
    }
}
