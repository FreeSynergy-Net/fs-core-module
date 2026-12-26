//! Rows of the installed list opened from a handle of the install folder that the caller already opened once.
//!
//! Pattern: Conformance rows - one test per rule; the handle is judged again inside the constructor, the same way as the path form.

#![cfg(unix)]

mod support;

use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use fs_core_module::installed::{Cause, Installed, OpenRefused};
use support::{module, scratch};

fn handle(path: &Path) -> OwnedFd {
    OwnedFd::from(File::open(path).unwrap())
}

fn names(installed: &Installed) -> Vec<String> {
    installed.list().map(|m| m.name.to_string()).collect()
}

/// H-1: the list read from a handle equals the list read from the path.
#[test]
fn h1_the_list_from_a_handle_equals_the_list_from_the_path() {
    let dir = scratch();
    module(
        dir.path(),
        "tasks",
        "1.2.0",
        Some("[[form]]\nname = \"task\"\nversion = \"1.0.0\"\n"),
    );
    module(dir.path(), "notes", "0.3.1", None);
    let by_path = Installed::open(dir.path(), 1).unwrap();
    let by_handle = Installed::open_handle(dir.path(), handle(dir.path()), 1).unwrap();
    let left: Vec<_> = by_path.list().collect();
    let right: Vec<_> = by_handle.list().collect();
    assert_eq!(left, right);
    assert_eq!(names(&by_handle), ["notes", "tasks"]);
    assert_eq!(by_path.skipped(), by_handle.skipped());
}

/// H-2: the host reads through the handle it was given: a refresh sees a new module, and the recheck of a program file works.
#[test]
fn h2_a_refresh_and_a_recheck_go_through_the_handle() {
    let dir = scratch();
    module(dir.path(), "tasks", "1.0.0", None);
    let mut installed = Installed::open_handle(dir.path(), handle(dir.path()), 1).unwrap();
    module(dir.path(), "notes", "0.1.0", None);
    assert_eq!(installed.refresh(2), Ok(1));
    let tasks = installed
        .list()
        .find(|m| m.name.to_string() == "tasks")
        .unwrap()
        .name
        .clone();
    assert_eq!(installed.recheck_service(&tasks), Ok(()));
}

/// H-3: the path that names the folder is absolute, as for the path form.
#[test]
fn h3_a_relative_path_is_refused() {
    let dir = scratch();
    assert_eq!(
        Installed::open_handle(Path::new("."), handle(dir.path()), 0).err(),
        Some(OpenRefused::NotAbsolute)
    );
}

/// H-4: the handle of a plain file is refused.
#[test]
fn h4_a_handle_of_a_plain_file_is_refused() {
    let dir = scratch();
    let file = dir.path().join("file");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(
        Installed::open_handle(dir.path(), handle(&file), 0).err(),
        Some(OpenRefused::Folder(Cause::NotAFolder))
    );
}

/// H-5: the handle of a folder that the group or others can write is refused, as the path form refuses it.
#[test]
fn h5_a_handle_of_a_writable_folder_is_refused() {
    let dir = scratch();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o770)).unwrap();
    assert_eq!(
        Installed::open_handle(dir.path(), handle(dir.path()), 0).err(),
        Some(OpenRefused::Folder(Cause::Writable(0o020)))
    );
}

/// H-6: the handle of a folder of another owner is refused (`/usr` belongs to root; skipped when this runs as root).
#[test]
fn h6_a_handle_of_a_folder_of_another_owner_is_refused() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    assert_eq!(
        Installed::open_handle(Path::new("/usr"), handle(Path::new("/usr")), 0).err(),
        Some(OpenRefused::Folder(Cause::OtherOwner))
    );
}

/// H-7: the host owns the handle it is given and closes it when dropped; a caller that needs the folder afterwards passes a duplicate,
/// which stays open and usable.
#[test]
fn h7_a_duplicate_stays_usable_after_the_host_is_dropped() {
    let dir = scratch();
    module(dir.path(), "tasks", "1.0.0", None);
    let own = handle(dir.path());
    let given = own.try_clone().unwrap();
    let installed = Installed::open_handle(dir.path(), given, 1).unwrap();
    drop(installed);
    let meta = File::from(own).metadata().unwrap();
    assert!(meta.is_dir());
}

const FORMS_A: &str = "[[form]]\nname = \"alpha\"\nversion = \"1.0.0\"\n";
const FORMS_B: &str = "[[form]]\nname = \"beta\"\nversion = \"1.0.0\"\n";

fn commands(capability: &str) -> String {
    format!(
        r#"{{ "commands": [ {{ "capability": "{capability}", "object": "Workflow", "activity": "View" }} ] }}"#
    )
}

/// A folder `home/name` with one module `workflow` that has forms and a command declaration.
fn made(home: &Path, name: &str, forms: &str, capability: &str) -> std::path::PathBuf {
    let root = home.join(name);
    std::fs::create_dir(&root).unwrap();
    let module = module(&root, "workflow", "1.0.0", Some(forms));
    std::fs::create_dir(module.join("catalog")).unwrap();
    std::fs::write(module.join("catalog/commands.json"), commands(capability)).unwrap();
    root
}

/// H-8: after the folder is replaced at the same path, the forms and the command declarations still answer from the opened folder.
#[test]
fn h8_a_replaced_folder_is_never_read_by_its_path() {
    use fs_core_module::declaration::CommandDeclarations as _;
    use fs_core_value::{CheckedName as _, CommandWord, ModuleName};
    let home = scratch();
    let first = made(home.path(), "install", FORMS_A, "workflow.alpha");
    let installed = Installed::open_handle(&first, handle(&first), 1).unwrap();
    std::fs::rename(&first, home.path().join("moved")).unwrap();
    let other = made(home.path(), "other", FORMS_B, "workflow.beta");
    std::fs::rename(&other, &first).unwrap();
    let name = ModuleName::parse("workflow").unwrap();
    let forms = installed.declared_forms(&name).unwrap();
    assert_eq!(forms.len(), 1);
    assert_eq!(forms[0].name, "alpha");
    assert_eq!(installed.forms_text(&name).unwrap(), FORMS_A.as_bytes());
    let alpha = CommandWord::parse("alpha").unwrap();
    let beta = CommandWord::parse("beta").unwrap();
    assert!(installed.declaration(&name, &alpha).is_some());
    assert!(installed.declaration(&name, &beta).is_none());
}

/// H-9: the path form still works: it reads the forms and the declarations of the folder at its path.
#[test]
fn h9_the_path_form_still_reads_forms_and_declarations() {
    use fs_core_module::declaration::CommandDeclarations as _;
    use fs_core_value::{CheckedName as _, CommandWord, ModuleName};
    let home = scratch();
    let root = made(home.path(), "install", FORMS_A, "workflow.alpha");
    let installed = Installed::open(&root, 1).unwrap();
    let name = ModuleName::parse("workflow").unwrap();
    assert_eq!(installed.forms_text(&name).unwrap(), FORMS_A.as_bytes());
    let alpha = CommandWord::parse("alpha").unwrap();
    assert!(installed.declaration(&name, &alpha).is_some());
}
