//! All the linked modules of a program: checked, ordered, made one after the other.
//!
//! Pattern: Composition Root over the registry of organizers - [`Organizers::order`] gives the making order, [`link`] makes each module and
//! serves it over its own in-process pair; a module that cannot be made stops the set (nothing half-linked is returned).

use std::path::PathBuf;

use fs_connection_local::{Audit, Checker};
use fs_core_value::ModuleName;

use crate::organizer::{Organizer, OrganizerError, Organizers};
use crate::organizer_folder::{FolderRefused, FolderRule};
use crate::organizer_link::{LinkRefused, Linked, Serves, Start, link};

impl<V> Organizer for Box<dyn Serves<V>> {
    fn key(&self) -> &ModuleName {
        (**self).key()
    }

    fn needs(&self) -> &[ModuleName] {
        (**self).needs()
    }
}

/// Why the set of linked modules could not be made.
#[derive(Debug)]
#[non_exhaustive]
pub enum LinkAllRefused {
    /// The organizers have no order (duplicate, unknown need or cycle).
    Order(OrganizerError),
    /// This module could not be linked; the modules made before it are dropped (their threads end).
    Module {
        /// The module that failed.
        name: ModuleName,
        /// Why.
        why: LinkRefused,
    },
    /// The folder of this module is not a folder a module may get; nothing of it was made.
    Folder {
        /// The module whose folder was refused.
        name: ModuleName,
        /// Why.
        why: FolderRefused,
    },
}

/// Link every module of `organizers`, each after the modules it needs. `folder` gives the private folder of a module and `rule` checks it BEFORE the module is made; `checker` and `audit`
/// make one checker and one audit for each module (every connection is checked by the host like a socket's).
///
/// # Errors
/// [`LinkAllRefused`]; nothing is returned half-made.
pub fn link_all<V: 'static, C>(
    organizers: Vec<Box<dyn Serves<V>>>,
    folder: &dyn Fn(&ModuleName) -> PathBuf,
    rule: &FolderRule<'_>,
    checker: &dyn Fn() -> C,
    audit: &dyn Fn() -> Box<dyn Audit + Send>,
) -> Result<Vec<(ModuleName, Linked)>, LinkAllRefused>
where
    C: Checker<Verified = V> + Send + 'static,
{
    let ordered = Organizers::order(organizers).map_err(LinkAllRefused::Order)?;
    let mut made: Vec<(ModuleName, Linked)> = Vec::with_capacity(ordered.in_order().len());
    for organizer in ordered.in_order() {
        let name = organizer.key().clone();
        let start = Start {
            folder: folder(&name),
            name: name.clone(),
        };
        if let Err(why) = rule.check(&start.folder) {
            for (_, one) in made {
                drop(one.link);
                let _ = one.served.join();
            }
            return Err(LinkAllRefused::Folder { name, why });
        }
        match link(&**organizer, &start, checker(), audit()) {
            Ok(linked) => made.push((name, linked)),
            Err(why) => {
                // Nothing half-made stays: end the loop of every module made before and wait for its thread.
                for (_, one) in made {
                    drop(one.link);
                    let _ = one.served.join();
                }
                return Err(LinkAllRefused::Module { name, why });
            }
        }
    }
    Ok(made)
}
