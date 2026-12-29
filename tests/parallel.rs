//! Rows of the shared host: its methods take `&self`, the host is `Send + Sync`, the lock is per module, and the bookkeeping map is never
//! held across a start, a socket read or a wait.
//!
//! Pattern: Conformance rows - threads and a slow fake starter; the times are bounds with a wide margin, not exact values.

#![cfg(unix)]

mod support;

use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use fs_core_module::installed::Installed;
use fs_core_module::run::{
    Child, EnsureError, Levels, Limits, ModuleHost, StartSpec, Starter, Stopped, Why,
};
use fs_core_value::CheckedName as _;
use support::{Behaviour, FakeStarter, Seen, Stamper, Start, listen, module, name, scratch};

const COLD: Duration = Duration::from_millis(400);

fn limits() -> Limits {
    Limits {
        cold_wait: Duration::from_secs(5),
        step_first: Duration::from_millis(5),
        step_longest: Duration::from_millis(20),
        call: Duration::from_secs(2),
        end_grace: Duration::from_millis(50),
        ..Limits::default()
    }
}

fn host_with(starter: Box<dyn Starter>) -> (ModuleHost, tempfile::TempDir) {
    let dir = scratch();
    let install = dir.path().join("install");
    std::fs::create_dir(&install).unwrap();
    for module_name in ["tasks", "notes", "slow-bad"] {
        module(&install, module_name, "1.0.0", None);
    }
    let runtime = dir.path().join("run");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let host = ModuleHost::new(
        support::node(),
        Installed::open(&install, 0).unwrap(),
        starter,
        &runtime,
        limits(),
        Levels::default(),
    );
    (host, dir)
}

fn slow() -> (Box<dyn Starter>, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let starter = FakeStarter {
        hold_fails: false,
        how: Start::Listens {
            after: COLD,
            behaviour: Behaviour::default(),
        },
        seen: Arc::clone(&seen),
    };
    (Box::new(starter), seen)
}

/// Starts `tasks` at once; starts `slow-bad` only after a delay and then refuses.
struct Mixed;

struct Gone;

impl Child for Gone {
    fn alive(&mut self) -> bool {
        false
    }

    fn end(&mut self, _grace: Duration) {}
}

impl Starter for Mixed {
    fn start(&self, spec: &StartSpec) -> io::Result<Box<dyn Child>> {
        if spec.module.as_str() == "slow-bad" {
            std::thread::sleep(COLD);
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        listen(&spec.socket, Behaviour::default());
        Ok(Box::new(Gone))
    }

    fn hold(&self, _pid: u32) -> io::Result<Box<dyn fs_core_module::run::Held>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// PAR-1: the host is `Send + Sync` and its methods take `&self`.
#[test]
fn par1_the_host_is_send_and_sync() {
    fn shared<T: Send + Sync>() {}
    shared::<ModuleHost>();
}

/// PAR-2: two different modules start in parallel: the total time is below the sum of their cold waits.
#[test]
fn par2_two_modules_start_in_parallel() {
    let (starter, seen) = slow();
    let (host, _dir) = host_with(starter);
    let began = Instant::now();
    std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            host.ensure_running(&name("tasks"), &Stamper)
                .map(|c| c.level)
        });
        let b = scope.spawn(|| {
            host.ensure_running(&name("notes"), &Stamper)
                .map(|c| c.level)
        });
        assert_eq!(a.join().unwrap(), Ok(1));
        assert_eq!(b.join().unwrap(), Ok(1));
    });
    let took = began.elapsed();
    assert!(took >= COLD, "took {took:?}");
    assert!(
        took + Duration::from_millis(50) < COLD * 2,
        "the starts ran one after the other: {took:?}"
    );
    assert_eq!(seen.starts.load(Ordering::SeqCst), 2);
}

/// PAR-3: two callers of the SAME module start the service once; the second waits for the first and gets its own connection to the
/// same service (no second process).
#[test]
fn par3_two_callers_on_one_module_start_the_service_once() {
    let (starter, seen) = slow();
    let (host, _dir) = host_with(starter);
    std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            host.ensure_running(&name("tasks"), &Stamper)
                .map(|c| c.provider)
        });
        let b = scope.spawn(|| {
            host.ensure_running(&name("tasks"), &Stamper)
                .map(|c| c.provider)
        });
        assert_eq!(a.join().unwrap().as_deref(), Ok("fake"));
        assert_eq!(b.join().unwrap().as_deref(), Ok("fake"));
    });
    assert_eq!(seen.starts.load(Ordering::SeqCst), 1);
}

/// PAR-4: a start of one module that is slow and refused does not block another module.
#[test]
fn par4_a_refusing_start_of_one_module_does_not_block_another() {
    let (host, _dir) = host_with(Box::new(Mixed));
    std::thread::scope(|scope| {
        let bad = scope.spawn(|| host.ensure_running(&name("slow-bad"), &Stamper).err());
        std::thread::sleep(Duration::from_millis(80));
        let began = Instant::now();
        let good = host.ensure_running(&name("tasks"), &Stamper);
        assert!(good.is_ok());
        assert!(
            began.elapsed() + Duration::from_millis(100) < COLD,
            "blocked by the other module: {:?}",
            began.elapsed()
        );
        assert_eq!(
            bad.join().unwrap(),
            Some(EnsureError::Unreachable(Why::Start))
        );
    });
}

/// PAR-5: `stop` during a start of the same module WAITS for that start (the module lock) and then ends what it started; nothing is
/// ended half started.
#[test]
fn par5_stop_during_a_start_of_the_same_module_waits() {
    let (starter, seen) = slow();
    let (host, _dir) = host_with(starter);
    std::thread::scope(|scope| {
        let start = scope.spawn(|| {
            host.ensure_running(&name("tasks"), &Stamper)
                .map(|c| c.level)
        });
        std::thread::sleep(Duration::from_millis(80));
        let began = Instant::now();
        assert_eq!(host.stop(&name("tasks")), Ok(Stopped::Ended));
        assert!(
            began.elapsed() >= Duration::from_millis(150),
            "stop did not wait: {:?}",
            began.elapsed()
        );
        assert_eq!(
            start.join().unwrap(),
            Ok(1),
            "the start finished before the stop ended it"
        );
    });
    assert_eq!(seen.ended_children.load(Ordering::SeqCst), 1);
}
