//! One read of the install folder: every module folder that passes, and every one that is skipped with its cause.
//!
//! Pattern: Template Method - the same fixed steps for every folder (open, identity, program file, forms file); a folder that fails one
//! step is listed as skipped, never silently left out and never half listed.

use std::path::Path;

use super::list::{InstalledModule, Skipped};
use super::package::{MAX_FILE, read_identity};
use super::trusted::{Cause, Folder};

/// The name of the program file of a module.
pub(crate) const SERVICE: &str = "service";
/// The name of the file with the identity of a module.
pub(crate) const IDENTITY: &str = "module.toml";
/// The name of the file with the forms a module declares.
pub(crate) const FORMS: &str = "forms.toml";

fn one(root: &Folder, path: &Path, name: &str) -> Result<InstalledModule, &'static str> {
    let folder = root.sub(name).map_err(Cause::word)?;
    let bytes = folder.read(IDENTITY, MAX_FILE).map_err(Cause::word)?;
    let identity = read_identity(&bytes, name).map_err(super::PackageRefusal::word)?;
    let program = folder.program(SERVICE).map_err(Cause::word)?;
    let home = path.join(name);
    Ok(InstalledModule {
        name: identity.name,
        version: identity.version,
        service: home.join(SERVICE),
        identity: program,
        forms_file: folder.has(FORMS).then(|| home.join(FORMS)),
    })
}

/// Reads the install folder `path`: the modules that pass, in name order, and the folders that were skipped.
///
/// # Errors
/// The [`Cause`] of the root itself (missing, a link, another owner, writable by others).
pub(crate) fn scan(path: &Path) -> Result<(Vec<InstalledModule>, Vec<Skipped>), Cause> {
    let root = Folder::open_root(path)?;
    let mut modules = Vec::new();
    let mut skipped = Vec::new();
    for name in root.names()? {
        match one(&root, path, &name) {
            Ok(module) => modules.push(module),
            Err(cause) => skipped.push(Skipped {
                folder: name,
                cause,
            }),
        }
    }
    Ok((modules, skipped))
}
