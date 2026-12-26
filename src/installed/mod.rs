//! The list of installed modules: a registry list (type module: name, version, service, declared forms file) read from a NAMED install
//! folder and held as a live view.
//!
//! Pattern: Registry + Observer (the list is `Registry` of `fs-core-registry`: revision, entry log, write rule; readers hold the
//! live view, never a copy). The install folder is a limit of the development install folder: it is always passed in, never the working directory, never
//! searched; every folder and file is opened once, without following a link, and judged on the open handle (`trusted`).
//!
//! Layout of the install folder, one folder per module, named like the module: `module.toml` (`name`, `version`), `service` (the
//! program file), and optionally `forms.toml` (`[[form]]` with `name` and `version`).

mod forms;
mod list;
mod package;
mod programs;
mod scan;
mod trusted;

pub use forms::FormsRefusal;
pub use list::{Installed, InstalledModule, OPEN_ACTOR, OpenRefused, ServiceChanged, Skipped};
pub use package::{DeclaredForm, Identity, MAX_FILE, MAX_FORMS, PackageRefusal};
pub use programs::{InstalledPrograms, ProgramsListRefusal};
pub use trusted::{Cause, FileIdentity};
