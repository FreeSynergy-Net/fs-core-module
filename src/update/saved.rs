//! The answer of a module to the heartbeat word `save`, as the update hook needs it.
//!
//! Pattern: Value object. Three states only; the wire form belongs to the connector, not here.

/// What a module said when the host asked it to save before an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    /// The module has nothing to save, or cannot be asked (no heartbeat channel).
    Nothing,
    /// The module saved its drafts and its session.
    Saved,
    /// The save failed.
    Failed,
}

impl Saved {
    /// The stable token (`nothing`, `saved`, `failed`): the parameter `saved` of the message and a word of the log.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Saved => "saved",
            Self::Failed => "failed",
        }
    }
}
