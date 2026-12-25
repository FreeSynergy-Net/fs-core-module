//! The ONE place that names the shared value and stamp types: the stamp as it goes over the connector, and the module name.
//!
//! Pattern: Value Object + Facade - everything else in this crate takes these from here, so a move of them into the contract crate is a change of this file.
//! OPEN RULING: the contract crate of the connector exports no `ModuleName` (its kebab rule is private; it exports the kebab names `FrontendName`,
//! `WorkflowName`, `ParamName`, `FormatName`, all with the one rule of the module name). So `ModuleName` is ONE local wrapper over the contract's
//! checked kebab name `WorkflowName` (the rule is checked there, not copied here) until the contract exports a `ModuleName`.

use std::fmt;

pub use fs_core_connector::Signed;
use fs_core_contract::command::WorkflowName;

/// The name of a module: checked by the kebab rule of the contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleName(WorkflowName);

/// The text is not a module name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAModuleName;

impl ModuleName {
    /// The name `text`, kept as written.
    ///
    /// # Errors
    /// [`NotAModuleName`] when `text` is not a kebab name.
    pub fn parse(text: &str) -> Result<Self, NotAModuleName> {
        WorkflowName::parse(text)
            .map(Self)
            .map_err(|_| NotAModuleName)
    }

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for ModuleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
