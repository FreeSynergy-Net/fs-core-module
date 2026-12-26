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
