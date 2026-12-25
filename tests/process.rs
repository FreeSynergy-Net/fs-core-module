//! Rows of the real process start: only the named environment goes to the service, the service gets its socket argument, and a running
//! process is held by a pidfd and ended through it.
//!
//! Pattern: Conformance rows - real processes (a shell script and `sleep`), no fake starter.

#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::time::{Duration, Instant};

use fs_core_module::run::{ProcessStarter, StartSpec, Starter};
use support::{name, scratch};

fn script(dir: &std::path::Path) -> std::path::PathBuf {
    let program = dir.join("service");
    std::fs::write(
        &program,
        "#!/bin/sh\n/usr/bin/env > \"$2.env\"\necho \"$1\" > \"$2.arg\"\n",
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

/// P-1: the service gets `--socket <path>` and ONLY the named environment variables (K1): no PATH, no HOME, nothing else of ours.
#[test]
fn p1_the_service_gets_only_the_named_environment() {
    let dir = scratch();
    let socket = dir.path().join("tasks.sock");
    let spec = StartSpec {
        module: name("tasks"),
        program: script(dir.path()),
        socket: socket.clone(),
    };
    // a script just written can be "text file busy" while a parallel test forks and still holds the write handle: try again a few times
    let starter = ProcessStarter::passing(["HOME", "FS_NOT_SET_ANYWHERE"]);
    let mut tries = 0;
    let mut child = loop {
        match starter.start(&spec) {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            other => break other.unwrap(),
        }
    };
    let env = wait_for(&dir.path().join("tasks.sock.env"));
    let arg = wait_for(&dir.path().join("tasks.sock.arg"));
    assert_eq!(arg.trim(), "--socket");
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

/// P-3 (K2): a running process is held by a pidfd and ended through the handle; a process id that no longer exists cannot be held.
#[cfg(target_os = "linux")]
#[test]
fn p3_a_process_is_held_by_a_pidfd_and_ended_through_it() {
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let held = ProcessStarter::default().hold(child.id()).unwrap();
    assert!(child.try_wait().unwrap().is_none());
    // the image is asked of the handle: it is the file behind `sleep`
    let image = held.image().unwrap();
    assert!(image.path.ends_with("sleep"), "{:?}", image.path);
    held.end().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success(), "the process ended by the signal");
    // the process is reaped: its id is free, no handle can be opened for it
    assert!(ProcessStarter::default().hold(child.id()).is_err());
}
