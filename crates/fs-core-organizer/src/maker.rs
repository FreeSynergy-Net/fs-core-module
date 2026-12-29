//! The makers of the linked modules of a program and the one order they are made in.
//!
//! Pattern: Registry of Abstract Factories - a [`Maker`] names ONE module and the modules it needs; [`Makers::order`] checks the
//! set once (no second maker of a name, no unknown need, no cycle) and gives the makers back in the order they are made: a module
//! after everything it needs, independent modules in the order they were given. What a maker makes (`make`, the start value, the
//! catalog files) is not here yet: it waits for the contract decision of the core maker card.

use std::fmt;

use fs_core_value::{CheckedName, ModuleName};

/// One module that a program links in: its name and the modules it needs made before it.
pub trait Maker {
    /// The name of the module this maker makes.
    fn key(&self) -> &ModuleName;

    /// The modules that are made before this one.
    fn needs(&self) -> &[ModuleName];
}

/// Why a set of makers has no order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MakerError {
    /// Two makers carry the same name.
    Duplicate(ModuleName),
    /// A maker needs a module that no maker in the set makes.
    Unknown {
        /// The module that has the need.
        module: ModuleName,
        /// The name nobody makes.
        needs: ModuleName,
    },
    /// The needs lead back to this module.
    Cycle(ModuleName),
}

impl fmt::Display for MakerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(f, "two makers make the module {}", name.as_str()),
            Self::Unknown { module, needs } => {
                write!(
                    f,
                    "the module {} needs {}, which no maker makes",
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

impl std::error::Error for MakerError {}

/// A checked set of makers, in the order they are made.
pub struct Makers<M> {
    ordered: Vec<M>,
}

impl<M: Maker> Makers<M> {
    /// Check `makers` and put them in making order.
    ///
    /// # Errors
    /// [`MakerError::Duplicate`], [`MakerError::Unknown`] or [`MakerError::Cycle`]; the first found, checked in that order.
    pub fn order(makers: Vec<M>) -> Result<Self, MakerError> {
        for (at, maker) in makers.iter().enumerate() {
            if makers[..at]
                .iter()
                .any(|before| before.key() == maker.key())
            {
                return Err(MakerError::Duplicate(maker.key().clone()));
            }
        }
        for maker in &makers {
            for needed in maker.needs() {
                if !makers.iter().any(|other| other.key() == needed) {
                    return Err(MakerError::Unknown {
                        module: maker.key().clone(),
                        needs: needed.clone(),
                    });
                }
            }
        }
        let mut made: Vec<usize> = Vec::with_capacity(makers.len());
        while made.len() < makers.len() {
            let ready = (0..makers.len()).find(|&at| {
                !made.contains(&at)
                    && makers[at]
                        .needs()
                        .iter()
                        .all(|needed| made.iter().any(|&done| makers[done].key() == needed))
            });
            let Some(next) = ready else {
                return Err(MakerError::Cycle(on_a_cycle(&makers, &made)));
            };
            made.push(next);
        }
        let mut slots: Vec<Option<M>> = makers.into_iter().map(Some).collect();
        let ordered = made.into_iter().filter_map(|at| slots[at].take()).collect();
        Ok(Self { ordered })
    }

    /// The makers, each after everything it needs.
    #[must_use]
    pub fn in_order(&self) -> &[M] {
        &self.ordered
    }
}

/// A module that lies ON a cycle of the modules not yet made: every such module has a need that is not made either, so walking from
/// one to an unmade need must meet a module twice, and that module is on the cycle (a module that only needs a cycle is not named).
fn on_a_cycle<M: Maker>(makers: &[M], made: &[usize]) -> ModuleName {
    let unmade = |name: &ModuleName| {
        makers
            .iter()
            .position(|m| m.key() == name)
            .filter(|at| !made.contains(at))
    };
    let mut at = (0..makers.len()).find(|n| !made.contains(n)).unwrap_or(0);
    let mut path: Vec<usize> = Vec::new();
    loop {
        if path.contains(&at) {
            return makers[at].key().clone();
        }
        path.push(at);
        match makers[at].needs().iter().find_map(unmade) {
            Some(next) => at = next,
            None => return makers[at].key().clone(),
        }
    }
}
