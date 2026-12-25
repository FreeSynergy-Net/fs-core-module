//! The ONE place that names the shared value and stamp types: the stamp as it goes over the connector, and the module name.
//!
//! Pattern: Value Object + Facade - everything else in this crate takes these from here, so a move of them into the contract crate is a change of this file.
//! `ModuleName` is a minimal LOCAL type: the contract crate of the connector does not offer one yet (its own `ModuleName` comes from a crate this repo may not depend on).
//! Rule (the one of the kernel name type, kept so a name means the same everywhere): 1 to 64 bytes, lower-case ASCII letters, digits and `-`,
//! the first a letter, the last a letter or digit, no `--`.

use std::fmt;

pub use fs_core_connector::Signed;

/// The longest module name, in bytes.
pub const MODULE_NAME_MAX: usize = 64;

/// The name of a module.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleName(String);

/// The text is not a module name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAModuleName;

impl ModuleName {
    /// The name `text`, kept as written.
    ///
    /// # Errors
    /// [`NotAModuleName`] when `text` does not have the form of a module name.
    pub fn parse(text: &str) -> Result<Self, NotAModuleName> {
        let bytes = text.as_bytes();
        let ok = !bytes.is_empty()
            && bytes.len() <= MODULE_NAME_MAX
            && bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            && bytes[0].is_ascii_lowercase()
            && bytes[bytes.len() - 1] != b'-'
            && !text.contains("--");
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(NotAModuleName)
        }
    }

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ModuleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
