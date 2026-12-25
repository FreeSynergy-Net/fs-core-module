//! Rows of running a module: start once, the cold wait with its bound, the socket folder, stop; end to end with a fake module service on a real Unix socket and the connector's own `Client`.
//!
//! Pattern: Conformance rows - one test per rule; no real process is started (the starter is a fake), the socket and the framing are real.

#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use fs_core_module::installed::Installed;
use fs_core_module::run::{
    EnsureError, Levels, Limits, ModuleHost, SOCKET_FOLDER, StopError, Stopped, Why,
};
use support::rig::{limits, listens, rig, rig_custom, rig_with, starts};
use support::{Behaviour, FakeStarter, Stamper, Start, listen, name};

/// R-1: a service that is not running is started once and answers `hello`; the client is the connector's, with the id of its connection.
#[test]
fn r1_a_missing_service_is_started_once_and_says_hello() {
    let mut rig = rig(listens(Duration::ZERO));
    let connected = rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert_eq!((connected.level, connected.provider.as_str()), (1, "fake"));
    assert_eq!(connected.client.connection().as_bytes().len(), 16);
    assert_eq!(starts(&rig), 1);
    let spec = rig.seen.specs.lock().unwrap()[0].clone();
    assert_eq!(spec.program, rig.dir.path().join("install/tasks/service"));
    assert_eq!(
        spec.socket,
        rig.dir
            .path()
            .join("run")
            .join(SOCKET_FOLDER)
            .join("tasks.sock")
    );
}

/// R-2: a service that runs already is used, not started again.
#[test]
fn r2_a_running_service_is_not_started_again() {
    let mut rig = rig(listens(Duration::ZERO));
    rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert_eq!(starts(&rig), 1);
    let mut other = rig_with(Start::Fails, limits());
    let socket = other.host.socket_of(&name("tasks")).unwrap();
    listen(&socket, Behaviour::default());
    other.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert_eq!(
        starts(&other),
        0,
        "a service found behind the socket is used as it is"
    );
}

/// R-3: a cold first start (the service listens only after a while) is waited for.
#[test]
fn r3_a_cold_first_start_is_waited_for() {
    let mut rig = rig(listens(Duration::from_millis(200)));
    let began = Instant::now();
    rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert!(began.elapsed() >= Duration::from_millis(200));
    assert_eq!(starts(&rig), 1);
}

/// R-4: a service that listens but answers `hello` late (it makes its database first) is asked again, on a new connection.
#[test]
fn r4_a_service_that_answers_late_is_asked_again() {
    let how = Start::Listens {
        after: Duration::ZERO,
        behaviour: Behaviour {
            first_hello_delay: Duration::from_millis(600),
            ..Behaviour::default()
        },
    };
    let mut rig = rig_with(
        how,
        Limits {
            call: Duration::from_millis(150),
            ..limits()
        },
    );
    let connected = rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert_eq!(connected.level, 1);
    assert_eq!(starts(&rig), 1);
}

/// R-5: the cold wait has its bound: a service that never listens is unreachable after it, and not much later.
#[test]
fn r5_the_cold_wait_has_its_bound() {
    let bound = Duration::from_millis(300);
    let mut rig = rig_with(
        Start::Silent,
        Limits {
            cold_wait: bound,
            ..limits()
        },
    );
    let began = Instant::now();
    let error = rig.host.ensure_running(&name("tasks"), &Stamper).err();
    assert_eq!(error, Some(EnsureError::Unreachable(Why::ColdWait)));
    let took = began.elapsed();
    assert!(
        took >= bound && took < bound + Duration::from_secs(2),
        "took {took:?}"
    );
    assert_eq!(starts(&rig), 1);
}

/// R-6: a service that ends during the start is unreachable at once (cause start), not waited for until the bound.
#[test]
fn r6_a_service_that_dies_during_the_start_is_unreachable_at_once() {
    let mut rig = rig(Start::Dies);
    let began = Instant::now();
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::Unreachable(Why::Start))
    );
    assert!(began.elapsed() < Duration::from_secs(2));
}

/// R-7: a process that cannot be started is unreachable (cause start).
#[test]
fn r7_a_start_that_fails_is_unreachable() {
    let mut rig = rig(Start::Fails);
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::Unreachable(Why::Start))
    );
}

/// R-8: a module that is not installed is refused before anything is started.
#[test]
fn r8_a_module_that_is_not_installed_is_refused() {
    let mut rig = rig(listens(Duration::ZERO));
    assert_eq!(
        rig.host.ensure_running(&name("absent"), &Stamper).err(),
        Some(EnsureError::NotInstalled)
    );
    assert_eq!(starts(&rig), 0);
}

/// R-13: a socket file left over from a service that ended is removed, and the service is started.
#[test]
fn r13_a_stale_socket_file_is_replaced() {
    let mut rig = rig(listens(Duration::ZERO));
    let socket = rig.host.socket_of(&name("tasks")).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
    assert!(socket.exists());
    rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert_eq!(starts(&rig), 1);
}

/// R-14: the socket folder must be private; a folder others can enter is refused, and a path that does not fit is refused.
#[test]
fn r14_the_socket_folder_must_be_private_and_fit() {
    let mut rig = rig(listens(Duration::ZERO));
    let folder = rig.dir.path().join("run").join(SOCKET_FOLDER);
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::Unreachable(Why::Socket))
    );
    assert_eq!(starts(&rig), 0);
    let long = rig.dir.path().join("x".repeat(90));
    std::fs::create_dir(&long).unwrap();
    std::fs::set_permissions(&long, std::fs::Permissions::from_mode(0o700)).unwrap();
    let far = ModuleHost::new(
        Installed::open(&rig.dir.path().join("install"), 0).unwrap(),
        Box::new(FakeStarter {
            hold_fails: false,
            how: Start::Silent,
            seen: Arc::clone(&rig.seen),
        }),
        &long,
        limits(),
        Levels::default(),
    );
    assert_eq!(far.socket_of(&name("tasks")), Err(Why::Socket));
}

/// R-15: `stop` ends the service this host started through its handle; a second stop finds nothing running.
#[test]
fn r15_stop_ends_what_the_host_started() {
    let mut rig = rig(listens(Duration::ZERO));
    rig.host.ensure_running(&name("tasks"), &Stamper).unwrap();
    assert_eq!(rig.host.stop(&name("tasks")), Ok(Stopped::Ended));
    assert_eq!(rig.seen.ended_children.load(Ordering::SeqCst), 1);
    // the fake service thread still listens (it is a thread of this test, not the installed program), so a second stop meets it by its
    // socket and refuses it: it is not the installed service
    assert_eq!(rig.host.stop(&name("tasks")), Err(StopError::NotTheService));
}

/// R-16: a service found behind the socket (not started by this host) is held by a handle, measured again, compared with the installed
/// service file, and only then ended; with nothing behind the socket there is nothing to end.
#[test]
fn r16_stop_ends_a_service_found_behind_the_socket() {
    let mut rig = rig_custom(Start::Fails, limits(), true, false);
    assert_eq!(rig.host.stop(&name("tasks")), Ok(Stopped::NotRunning));
    let socket = rig.host.socket_of(&name("tasks")).unwrap();
    listen(&socket, Behaviour::default());
    assert_eq!(rig.host.stop(&name("tasks")), Ok(Stopped::Ended));
    assert_eq!(*rig.seen.held_pids.lock().unwrap(), [std::process::id()]);
    assert_eq!(*rig.seen.ended_pids.lock().unwrap(), [std::process::id()]);
}

/// R-19: a process behind the socket that does not run the installed service file is NOT signalled (it is held, then refused).
#[test]
fn r19_a_process_that_is_not_the_service_is_not_signalled() {
    let mut rig = rig(Start::Fails);
    let socket = rig.host.socket_of(&name("tasks")).unwrap();
    listen(&socket, Behaviour::default());
    assert_eq!(rig.host.stop(&name("tasks")), Err(StopError::NotTheService));
    assert!(rig.seen.ended_pids.lock().unwrap().is_empty());
}

/// R-20: a process that cannot be held (gone, or a reused id that no handle can be opened for) is refused as changed; nothing is signalled.
#[test]
fn r20_a_process_that_cannot_be_held_is_not_signalled() {
    let mut rig = rig_custom(Start::Fails, limits(), true, true);
    let socket = rig.host.socket_of(&name("tasks")).unwrap();
    listen(&socket, Behaviour::default());
    assert_eq!(rig.host.stop(&name("tasks")), Err(StopError::Changed));
    assert!(rig.seen.ended_pids.lock().unwrap().is_empty());
}

/// R-21: something behind the socket of a module that is not installed is refused (nothing to compare it with).
#[test]
fn r21_a_socket_of_a_module_that_is_not_installed_is_refused() {
    let mut rig = rig(Start::Fails);
    let socket = rig.host.socket_of(&name("tasks")).unwrap();
    std::fs::rename(&socket, socket.with_file_name("other.sock")).ok();
    listen(&socket.with_file_name("other.sock"), Behaviour::default());
    assert_eq!(rig.host.stop(&name("other")), Err(StopError::NotInstalled));
}

/// R-22: `stop` runs the same private-folder check as `socket_of`: a socket folder others can enter is refused, nothing is connected to.
#[test]
fn r22_stop_checks_the_private_folder() {
    let mut rig = rig(Start::Fails);
    let folder = rig.dir.path().join("run").join(SOCKET_FOLDER);
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(rig.host.stop(&name("tasks")), Err(StopError::Socket));
}

/// R-23: the program file is compared with the listed one right before a start: a replaced file is refused, nothing is started.
#[test]
fn r23_a_replaced_service_file_is_refused_before_the_start() {
    let mut rig = rig(listens(Duration::ZERO));
    let service = rig.dir.path().join("install/tasks/service");
    std::fs::write(&service, "#!/bin/sh\necho changed\n").unwrap();
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::ServiceChanged)
    );
    assert_eq!(starts(&rig), 0);
}
