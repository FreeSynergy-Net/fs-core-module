//! The installed programs set against the declared programs.
//!
//! Pattern: Value Object - the two lists are compared, never merged; the difference names both sides.

use fs_core_value::ProgramName;

/// What differs between the installed programs and the verified declaration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgramsDifference {
    /// Installed, but not declared: the install folder holds more than the verified package declares. The host must refuse to push.
    pub installed_only: Vec<ProgramName>,
    /// Declared, but not installed.
    pub declared_only: Vec<ProgramName>,
}

impl ProgramsDifference {
    /// True only when both sides are empty.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.installed_only.is_empty() && self.declared_only.is_empty()
    }
}

/// Compares `installed` with `declared`; each side's extra names come out in the order given, without repeats.
#[must_use]
pub fn compare_programs(installed: &[ProgramName], declared: &[ProgramName]) -> ProgramsDifference {
    let missing_from = |list: &[ProgramName], other: &[ProgramName]| {
        let mut out: Vec<ProgramName> = Vec::new();
        for name in list {
            if !other.contains(name) && !out.contains(name) {
                out.push(name.clone());
            }
        }
        out
    };
    ProgramsDifference {
        installed_only: missing_from(installed, declared),
        declared_only: missing_from(declared, installed),
    }
}
