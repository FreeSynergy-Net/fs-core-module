//! The frame rule of the module host: the update hook names no starter crate or type, neither as a dependency nor in its code.
//!
//! Pattern: Architecture test – reads the manifest and the sources, never runs the hook.

use std::fs;
use std::path::Path;

fn sources(dir: &Path, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(fs::read_to_string(&path).unwrap());
        }
    }
}

#[test]
fn the_crate_depends_on_no_starter_crate() {
    let manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let dependencies = manifest.split("[dependencies]").nth(1).unwrap_or_default();
    assert!(
        !dependencies.contains("fs-starter"),
        "a starter crate is a dependency"
    );
}

#[test]
fn the_code_names_no_starter_crate() {
    let mut all = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
    let needle = ["fs_", "starter"].concat();
    assert!(
        all.iter().all(|s| !s.contains(&needle)),
        "the code names a starter crate"
    );
}
