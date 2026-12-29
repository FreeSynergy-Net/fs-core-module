//! Rows of the real process start: only the named environment goes to the service, the service gets its socket argument, and a running
//! process is held by a pidfd and ended through it.
//!
//! Pattern: Conformance rows - real processes (a shell script and `sleep`), no fake starter.

#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::time::{Duration, Instant};

use fs_core_module::run::{Limits, ProcessStarter, StartSpec, Starter, start_bounded};
use support::{name, scratch};

fn script(dir: &std::path::Path) -> std::path::PathBuf {
    let program = dir.join("service");
    std::fs::write(
        &program,
        "#!/bin/sh\n/usr/bin/env > \"$2.env\"\necho \"$1\" > \"$2.arg\"\necho \"$2\" > \"$2.path\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program
}

fn wait_for(path: &std::path::Path) -> String {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if let Ok(text) = std::fs::read_to_string(path)
            && !text.is_empty()
        {
            return text;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the service wrote nothing to {}", path.display());
}

/// P-1: the service gets `--socket <path>` and ONLY the named environment variables: no PATH, no HOME, nothing else of ours.
#[test]
fn p1_the_service_gets_only_the_named_environment() {
    let dir = scratch();
    let socket = dir.path().join("tasks");
    let spec = StartSpec {
        module: name("tasks"),
        program: script(dir.path()),
        socket: socket.clone(),
    };
    // a script just written can be "text file busy": the bounded start tries again on that one error
    let mut child = start_bounded(
        &ProcessStarter::passing(support::node(), ["HOME", "FS_NOT_SET_ANYWHERE"]),
        &spec,
        &Limits::default(),
        &|| true,
    )
    .unwrap();
    let env = wait_for(&dir.path().join("tasks.env"));
    let arg = wait_for(&dir.path().join("tasks.arg"));
    assert_eq!(arg.trim(), "--socket");
    // the service listens at exactly the name it is given: the file name of the module, no `.sock` suffix
    let path = wait_for(&dir.path().join("tasks.path"));
    assert_eq!(path.trim(), socket.to_str().unwrap());
    assert!(!path.contains(".sock"), "{path}");
    let names: Vec<&str> = env.lines().filter_map(|l| l.split('=').next()).collect();
    assert!(!names.contains(&"PATH"), "PATH was passed: {names:?}");
    assert!(
        names
            .iter()
            .all(|n| matches!(*n, "HOME" | "PWD" | "SHLVL" | "_" | "OLDPWD")),
        "{names:?}"
    );
    assert_eq!(names.contains(&"HOME"), std::env::var_os("HOME").is_some());
    child.end(Duration::from_secs(2));
}

/// P-2: the default list names the runtime folder and the language, and nothing else.
#[test]
fn p2_the_default_environment_is_a_short_named_list() {
    assert_eq!(
        fs_core_module::run::DEFAULT_ENV,
        ["XDG_RUNTIME_DIR", "LANG", "LANGUAGE"]
    );
}

/// P-3: a running process is held by a pidfd and ended through the handle; a process id that no longer exists cannot be held.
#[cfg(target_os = "linux")]
#[test]
fn p3_a_process_is_held_by_a_pidfd_and_ended_through_it() {
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let held = ProcessStarter::passing(support::node(), fs_core_module::run::DEFAULT_ENV)
        .hold(child.id())
        .unwrap();
    assert!(child.try_wait().unwrap().is_none());
    // the image is asked of the handle: it is the file behind `sleep`
    let image = held.image().unwrap();
    assert!(image.path.ends_with("sleep"), "{:?}", image.path);
    held.end().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success(), "the process ended by the signal");
    // the process is reaped: its id is free, no handle can be opened for it
    assert!(
        ProcessStarter::passing(support::node(), fs_core_module::run::DEFAULT_ENV)
            .hold(child.id())
            .is_err()
    );
}
