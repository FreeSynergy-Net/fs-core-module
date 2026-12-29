//! The organizers of the linked modules of a program and the one order they are made in.
//!
//! Pattern: Registry of Abstract Factories - a [`Organizer`] names ONE module and the modules it needs; [`Organizers::order`] checks the
//! set once (no second organizer of a name, no unknown need, no cycle) and gives the organizers back in the order they are made: a module
//! after everything it needs, independent modules in the order they were given. What an organizer makes (`make`, the start value, the
//! catalog files) is not here yet: it waits for the contract decision of the core organizer card.

use std::fmt;

use fs_core_value::{CheckedName, ModuleName};

/// One module that a program links in: its name and the modules it needs made before it.
pub trait Organizer {
    /// The name of the module this organizer makes.
    fn key(&self) -> &ModuleName;

    /// The modules that are made before this one.
    fn needs(&self) -> &[ModuleName];
}

/// Why a set of organizers has no order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OrganizerError {
    /// Two organizers carry the same name.
    Duplicate(ModuleName),
    /// An organizer needs a module that no organizer in the set makes.
    Unknown {
        /// The module that has the need.
        module: ModuleName,
        /// The name nobody makes.
        needs: ModuleName,
    },
    /// The needs lead back to this module.
    Cycle(ModuleName),
}

impl fmt::Display for OrganizerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(f, "two organizers make the module {}", name.as_str()),
            Self::Unknown { module, needs } => {
                write!(
                    f,
                    "the module {} needs {}, which no organizer makes",
                    module.as_str(),
                    needs.as_str()
                )
            }
            Self::Cycle(name) => write!(
                f,
                "the needs of the module {} lead back to it",
                name.as_str()
            ),
        }
    }
}

impl std::error::Error for OrganizerError {}

/// A checked set of organizers, in the order they are made.
pub struct Organizers<M> {
    ordered: Vec<M>,
}

impl<M: Organizer> Organizers<M> {
    /// Check `organizers` and put them in making order.
    ///
    /// # Errors
    /// [`OrganizerError::Duplicate`], [`OrganizerError::Unknown`] or [`OrganizerError::Cycle`]; the first found, checked in that order.
    pub fn order(organizers: Vec<M>) -> Result<Self, OrganizerError> {
        for (at, organizer) in organizers.iter().enumerate() {
            if organizers[..at]
                .iter()
                .any(|before| before.key() == organizer.key())
            {
                return Err(OrganizerError::Duplicate(organizer.key().clone()));
            }
        }
        for organizer in &organizers {
            for needed in organizer.needs() {
                if !organizers.iter().any(|other| other.key() == needed) {
                    return Err(OrganizerError::Unknown {
                        module: organizer.key().clone(),
                        needs: needed.clone(),
                    });
                }
            }
        }
        let mut made: Vec<usize> = Vec::with_capacity(organizers.len());
        while made.len() < organizers.len() {
            let ready = (0..organizers.len()).find(|&at| {
                !made.contains(&at)
                    && organizers[at]
                        .needs()
                        .iter()
                        .all(|needed| made.iter().any(|&done| organizers[done].key() == needed))
            });
            let Some(next) = ready else {
                return Err(OrganizerError::Cycle(on_a_cycle(&organizers, &made)));
            };
            made.push(next);
        }
        let mut slots: Vec<Option<M>> = organizers.into_iter().map(Some).collect();
        let ordered = made.into_iter().filter_map(|at| slots[at].take()).collect();
        Ok(Self { ordered })
    }

    /// The organizers, each after everything it needs.
    #[must_use]
    pub fn in_order(&self) -> &[M] {
        &self.ordered
    }
}

/// A module that lies ON a cycle of the modules not yet made: every such module has a need that is not made either, so walking from
/// one to an unmade need must meet a module twice, and that module is on the cycle (a module that only needs a cycle is not named).
fn on_a_cycle<M: Organizer>(organizers: &[M], made: &[usize]) -> ModuleName {
    let unmade = |name: &ModuleName| {
        organizers
            .iter()
            .position(|m| m.key() == name)
            .filter(|at| !made.contains(at))
    };
    let mut at = (0..organizers.len())
        .find(|n| !made.contains(n))
        .unwrap_or(0);
    let mut path: Vec<usize> = Vec::new();
    loop {
        if path.contains(&at) {
            return organizers[at].key().clone();
        }
        path.push(at);
        match organizers[at].needs().iter().find_map(unmade) {
            Some(next) => at = next,
            None => return organizers[at].key().clone(),
        }
    }
}
