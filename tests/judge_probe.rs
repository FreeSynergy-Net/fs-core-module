//! Probe (temporary): what the node's private-folder judge says about the folder the run layer makes for its sockets.
#![cfg(unix)]

use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, PermissionsExt as _};

#[test]
fn probe_the_judge_on_a_run_layer_folder() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let runtime = dir.path().join("run");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let folder = runtime.join(fs_core_module::run::SOCKET_FOLDER);
    std::fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
    let mode = std::fs::metadata(&folder).unwrap().mode() & 0o7777;
    let judged = fs_os_unix_peer::this_node()
        .private_folder()
        .open_private(&folder, &fs_core_os::FolderOwner::ThisUser);
    assert!(judged.is_ok(), "judge says {:?} for mode {mode:o} uid {}", judged.err(), std::fs::metadata(&folder).unwrap().uid());
}
