//! Rows of the bounded start: only "text file busy" is tried again, at most N times and never longer than the cap; any other error fails at once.
//!
//! Pattern: Conformance rows - a fake starter that answers busy a chosen number of times.

#![cfg(unix)]

mod support;

use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fs_core_module::installed::Installed;
use fs_core_module::run::{
    Child, EnsureError, Held, Levels, Limits, ModuleHost, StartSpec, Starter, Why,
};
use support::{Behaviour, Stamper, listen, module, name, scratch};

struct Flaky {
    rewrite: Arc<Mutex<Option<std::path::PathBuf>>>,
    calls: Arc<AtomicU32>,
    busy_times: u32,
    other: Option<io::ErrorKind>,
}

struct Gone;

impl Child for Gone {
    fn alive(&mut self) -> bool {
        true
    }

    fn end(&mut self, _grace: Duration) {}
}

impl Starter for Flaky {
    fn start(&self, spec: &StartSpec) -> io::Result<Box<dyn Child>> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(kind) = self.other {
            return Err(io::Error::from(kind));
        }
        if call <= self.busy_times {
            if let Some(file) = self.rewrite.lock().unwrap().as_ref() {
                // the installer is still writing the file: it is rewritten right while the start answers busy
                std::fs::write(file, "#!/bin/sh\necho rewritten\n").unwrap();
            }
            return Err(io::Error::from(io::ErrorKind::ExecutableFileBusy));
        }
        listen(&spec.socket, Behaviour::default());
        Ok(Box::new(Gone))
    }

    fn hold(&self, _pid: u32) -> io::Result<Box<dyn Held>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

fn host(flaky: Flaky, limits: Limits) -> (ModuleHost, tempfile::TempDir) {
    let dir = scratch();
    let install = dir.path().join("install");
    std::fs::create_dir(&install).unwrap();
    module(&install, "tasks", "1.0.0", None);
    let runtime = dir.path().join("run");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let host = ModuleHost::new(
        support::node(),
        Installed::open(&install, 0).unwrap(),
        Box::new(flaky),
        &runtime,
        limits,
        Levels::default(),
    );
    (host, dir)
}

fn limits() -> Limits {
    Limits {
        busy_tries: 40,
        busy_pause: Duration::from_millis(10),
        busy_cap: Duration::from_millis(300),
        ..Limits::default()
    }
}

/// B-1: busy twice, then the start works: the service runs and the third try was the last.
#[test]
fn b1_a_busy_start_is_tried_again_and_then_works() {
    let calls = Arc::new(AtomicU32::new(0));
    let flaky = Flaky {
        calls: Arc::clone(&calls),
        busy_times: 2,
        other: None,
        rewrite: Arc::default(),
    };
    let (host, _dir) = host(flaky, limits());
    assert_eq!(
        host.ensure_running(&name("tasks"), &Stamper).unwrap().level,
        1
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

/// B-2: a start that stays busy is refused with the cause `executable-busy` after the cap, and the wait stays under the cap.
#[test]
fn b2_a_start_that_stays_busy_is_refused_after_the_cap() {
    let calls = Arc::new(AtomicU32::new(0));
    let flaky = Flaky {
        calls: Arc::clone(&calls),
        busy_times: u32::MAX,
        other: None,
        rewrite: Arc::default(),
    };
    let (host, _dir) = host(
        flaky,
        Limits {
            busy_tries: 10_000,
            ..limits()
        },
    );
    let began = Instant::now();
    let error = host.ensure_running(&name("tasks"), &Stamper).err();
    assert_eq!(error, Some(EnsureError::Unreachable(Why::ExecutableBusy)));
    assert_eq!(Why::ExecutableBusy.cause(), "executable-busy");
    let took = began.elapsed();
    assert!(
        took < Duration::from_millis(300) + Duration::from_millis(250),
        "waited {took:?}"
    );
    assert!(calls.load(Ordering::SeqCst) > 1);
}

/// B-3: the number of tries is a bound too: three tries are three calls.
#[test]
fn b3_the_number_of_tries_is_bounded() {
    let calls = Arc::new(AtomicU32::new(0));
    let flaky = Flaky {
        calls: Arc::clone(&calls),
        busy_times: u32::MAX,
        other: None,
        rewrite: Arc::default(),
    };
    let (host, _dir) = host(
        flaky,
        Limits {
            busy_tries: 3,
            ..limits()
        },
    );
    assert_eq!(
        host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::Unreachable(Why::ExecutableBusy))
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

/// B-4: any other start error fails at once, with one call.
#[test]
fn b4_another_error_is_not_tried_again() {
    let calls = Arc::new(AtomicU32::new(0));
    let flaky = Flaky {
        calls: Arc::clone(&calls),
        busy_times: 0,
        other: Some(io::ErrorKind::PermissionDenied),
        rewrite: Arc::default(),
    };
    let (host, _dir) = host(flaky, limits());
    assert_eq!(
        host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::Unreachable(Why::Start))
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

/// B-5: the default cap is below the default cold wait.
#[test]
fn b5_the_default_cap_is_below_the_cold_wait() {
    let defaults = Limits::default();
    assert!(defaults.busy_cap < defaults.cold_wait);
}

/// B-6: busy once while the service file is rewritten: the file is checked again before the next try, the answer is `ServiceChanged`, and
/// the starter is never called again after the busy answer.
#[test]
fn b6_a_service_file_that_changes_while_busy_is_never_started() {
    let calls = Arc::new(AtomicU32::new(0));
    let rewrite = Arc::new(Mutex::new(None));
    let flaky = Flaky {
        calls: Arc::clone(&calls),
        busy_times: 1,
        other: None,
        rewrite: Arc::clone(&rewrite),
    };
    let (host, dir) = host(flaky, limits());
    *rewrite.lock().unwrap() = Some(dir.path().join("install/tasks/service"));
    assert_eq!(
        host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::ServiceChanged)
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the starter was called again after the busy answer"
    );
}
