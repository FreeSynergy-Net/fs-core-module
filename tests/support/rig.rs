//! The rig of the run rows: a module host over a fake starter in a private temporary folder (install folder and runtime folder).
//!
//! Pattern: Test Fixture.

use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use fs_core_module::installed::Installed;
use fs_core_module::run::{Levels, Limits, ModuleHost, Starter};

use super::{Behaviour, FakeStarter, Seen, Start, module, scratch};

pub struct Rig {
    pub host: ModuleHost,
    pub seen: Arc<Seen>,
    pub dir: tempfile::TempDir,
}

pub fn limits() -> Limits {
    Limits {
        cold_wait: Duration::from_secs(5),
        step_first: Duration::from_millis(5),
        step_longest: Duration::from_millis(20),
        call: Duration::from_secs(2),
        end_grace: Duration::from_millis(50),
    }
}

pub fn rig_with(how: Start, limits: Limits) -> Rig {
    let dir = scratch();
    let install = dir.path().join("install");
    std::fs::create_dir(&install).unwrap();
    module(&install, "tasks", "1.0.0", None);
    let runtime = dir.path().join("run");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let seen = Arc::new(Seen::default());
    let starter: Box<dyn Starter> = Box::new(FakeStarter {
        how,
        seen: Arc::clone(&seen),
    });
    let host = ModuleHost::new(
        Installed::open(&install, 0).unwrap(),
        starter,
        &runtime,
        limits,
        Levels::default(),
    );
    Rig { host, seen, dir }
}

pub fn rig(how: Start) -> Rig {
    rig_with(how, limits())
}

pub fn listens(after: Duration) -> Start {
    Start::Listens {
        after,
        behaviour: Behaviour::default(),
    }
}

pub fn starts(rig: &Rig) -> u32 {
    rig.seen.starts.load(Ordering::SeqCst)
}

pub fn level(level: u32) -> Start {
    Start::Listens {
        after: Duration::ZERO,
        behaviour: Behaviour {
            level,
            ..Behaviour::default()
        },
    }
}
