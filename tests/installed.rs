//! Rows of the installed list: a named dev install folder, the trusted open, the registry list with its live view, the declared forms.
//!
//! Pattern: Conformance rows - one test per rule; the folders are made in a private temporary folder under the target folder of the build.

#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use fs_core_module::installed::{Cause, Installed, OpenRefused};
use support::{module, scratch};

fn open(root: &Path) -> Installed {
    Installed::open(root, 1).unwrap()
}

fn skipped(installed: &Installed) -> Vec<(&str, &'static str)> {
    installed
        .skipped()
        .iter()
        .map(|s| (s.folder.as_str(), s.cause))
        .collect()
}

/// I-1: the list gives name, version, service file and the forms file of every module, in name order.
#[test]
fn i1_the_list_names_every_installed_module() {
    let dir = scratch();
    module(
        dir.path(),
        "tasks",
        "1.2.0",
        Some("[[form]]\nname = \"task\"\nversion = \"1.0.0\"\n"),
    );
    module(dir.path(), "notes", "0.3.1", None);
    let installed = open(dir.path());
    let list: Vec<_> = installed.list().collect();
    assert_eq!(list.len(), 2);
    assert_eq!(
        (list[0].name.to_string(), list[0].version.as_str()),
        ("notes".into(), "0.3.1")
    );
    assert_eq!(list[0].service, dir.path().join("notes/service"));
    assert_eq!(list[0].forms_file, None);
    assert_eq!(
        list[1].forms_file,
        Some(dir.path().join("tasks/forms.toml"))
    );
    assert_eq!(installed.skipped(), []);
}

/// I-2: the install folder is named in full; a relative path (the working directory) is refused.
#[test]
fn i2_a_relative_folder_is_refused() {
    assert_eq!(
        Installed::open(Path::new("modules"), 0).err(),
        Some(OpenRefused::NotAbsolute)
    );
    assert_eq!(
        Installed::open(Path::new("."), 0).err(),
        Some(OpenRefused::NotAbsolute)
    );
}

/// I-3: a link as the install folder is never followed.
#[test]
fn i3_a_link_as_the_folder_is_refused() {
    let dir = scratch();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(
        Installed::open(&link, 0).err(),
        Some(OpenRefused::Folder(Cause::NotAFolder))
    );
}

/// I-4: a missing folder and a file are refused with their causes.
#[test]
fn i4_a_missing_folder_and_a_file_are_refused() {
    let dir = scratch();
    assert_eq!(
        Installed::open(&dir.path().join("none"), 0).err(),
        Some(OpenRefused::Folder(Cause::Unreadable))
    );
    std::fs::write(dir.path().join("file"), "x").unwrap();
    assert_eq!(
        Installed::open(&dir.path().join("file"), 0).err(),
        Some(OpenRefused::Folder(Cause::NotAFolder))
    );
}

/// I-5: a folder of another owner is refused (the system folder `/usr` belongs to root; the row is skipped when this runs as root).
#[test]
fn i5_a_folder_of_another_owner_is_refused() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    assert_eq!(
        Installed::open(Path::new("/usr"), 0).err(),
        Some(OpenRefused::Folder(Cause::OtherOwner))
    );
}

/// I-6: a folder that the group or others can write is refused, and so is a module folder in it.
#[test]
fn i6_a_writable_folder_is_refused() {
    let dir = scratch();
    let home = module(dir.path(), "tasks", "1.0.0", None);
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o775)).unwrap();
    assert_eq!(
        skipped(&open(dir.path())),
        [("tasks", "writable-by-others")]
    );
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o770)).unwrap();
    assert_eq!(
        Installed::open(dir.path(), 0).err(),
        Some(OpenRefused::Folder(Cause::Writable(0o020)))
    );
}

/// I-7: a link in place of a module folder, of `module.toml`, or of `service` is refused, never followed; the others are still listed.
#[test]
fn i7_a_link_is_never_followed() {
    let dir = scratch();
    module(dir.path(), "good", "1.0.0", None);
    let real = module(dir.path(), "real", "1.0.0", None);
    std::os::unix::fs::symlink(&real, dir.path().join("linked")).unwrap();
    let a = module(dir.path(), "aservice", "1.0.0", None);
    std::fs::remove_file(a.join("service")).unwrap();
    std::os::unix::fs::symlink(real.join("service"), a.join("service")).unwrap();
    let b = module(dir.path(), "bidentity", "1.0.0", None);
    std::fs::remove_file(b.join("module.toml")).unwrap();
    std::os::unix::fs::symlink(real.join("module.toml"), b.join("module.toml")).unwrap();
    let installed = open(dir.path());
    let names: Vec<_> = installed.list().map(|m| m.name.to_string()).collect();
    assert_eq!(names, ["good", "real"]);
    assert_eq!(
        skipped(&installed),
        [
            ("aservice", "not-a-file"),
            ("bidentity", "not-a-file"),
            ("linked", "not-a-folder")
        ]
    );
}

/// I-8: every flaw of the package data skips the module with its word: wrong folder name, unknown key, bad version, no program file, a
/// program file that cannot run, a file in place of a folder.
#[test]
fn i8_flawed_package_data_is_skipped_with_its_word() {
    let dir = scratch();
    let rename = |home: &Path, text: &str| std::fs::write(home.join("module.toml"), text).unwrap();
    rename(
        &module(dir.path(), "a-differs", "1.0.0", None),
        "name = \"other\"\nversion = \"1.0.0\"\n",
    );
    rename(
        &module(dir.path(), "b-key", "1.0.0", None),
        "name = \"b-key\"\nversion = \"1.0.0\"\nextra = 1\n",
    );
    rename(
        &module(dir.path(), "c-version", "1.0.0", None),
        "name = \"c-version\"\nversion = \"latest\"\n",
    );
    std::fs::remove_file(module(dir.path(), "d-none", "1.0.0", None).join("service")).unwrap();
    let e = module(dir.path(), "e-plain", "1.0.0", None);
    std::fs::set_permissions(e.join("service"), std::fs::Permissions::from_mode(0o644)).unwrap();
    rename(&module(dir.path(), "f-syntax", "1.0.0", None), "name = ");
    std::fs::write(dir.path().join("README"), "x").unwrap();
    let installed = open(dir.path());
    assert_eq!(installed.list().count(), 0);
    assert_eq!(
        skipped(&installed),
        [
            ("README", "not-a-folder"),
            ("a-differs", "package-name-differs"),
            ("b-key", "package-unknown-key"),
            ("c-version", "package-bad-version"),
            ("d-none", "unreadable"),
            ("e-plain", "not-executable"),
            ("f-syntax", "package-syntax"),
        ]
    );
}
