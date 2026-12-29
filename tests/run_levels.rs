//! Rows of the `hello` handshake: the level gate (too old, too new), the stamp, a bad answer, the stable words.
//!
//! Pattern: Conformance rows - one test per rule; no real process is started (the starter is a fake), the socket and the framing are real.

#![cfg(unix)]

mod support;

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use fs_core_module::installed::Installed;
use fs_core_module::run::{EnsureError, Levels, Limits, Mint as _, ModuleHost, Why, handshake};
use support::rig::{level, limits, listens, rig};
use support::{Behaviour, FakeStarter, NoStamp, Stamper, Start, WrongStamp, name, serve_one};

/// R-9: a level below the minimum is refused (version too old); the service this call started is ended again.
#[test]
fn r9_a_level_that_is_too_old_is_refused() {
    let rig = rig(level(0));
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::VersionTooOld {
            said: 0,
            minimum: 1
        })
    );
    assert_eq!(rig.seen.ended_children.load(Ordering::SeqCst), 1);
}

/// R-10: a level above the maximum is refused (version too new); the service this call started is ended again.
#[test]
fn r10_a_level_that_is_too_new_is_refused() {
    let rig = rig(level(2));
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::VersionTooNew {
            said: 2,
            maximum: 1
        })
    );
    assert_eq!(rig.seen.ended_children.load(Ordering::SeqCst), 1);
}

/// R-11: the levels are data: with a wider range the same service is accepted.
#[test]
fn r11_the_accepted_levels_are_data() {
    let rig = rig(level(2));
    let host = ModuleHost::new(
        support::node(),
        Installed::open(&rig.dir.path().join("install"), 0).unwrap(),
        Box::new(FakeStarter {
            hold_fails: false,
            how: level(2),
            seen: Arc::clone(&rig.seen),
        }),
        &rig.dir.path().join("run"),
        limits(),
        Levels {
            minimum: 1,
            maximum: 3,
        },
    );
    assert_eq!(
        host.ensure_running(&name("tasks"), &Stamper).unwrap().level,
        2
    );
}

/// R-12: no stamp from the caller, a stamp the module refuses, and an answer that is no `hello` are three different refusals.
#[test]
fn r12_stamp_refusal_and_bad_answer_are_told_apart() {
    let rig = rig(listens(Duration::ZERO));
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &NoStamp).err(),
        Some(EnsureError::NoStamp)
    );
    assert_eq!(
        rig.host.ensure_running(&name("tasks"), &WrongStamp).err(),
        Some(EnsureError::Refused)
    );
    let garbage = Start::Listens {
        after: Duration::ZERO,
        behaviour: Behaviour {
            garbage: true,
            ..Behaviour::default()
        },
    };
    let other = self::rig(garbage);
    assert_eq!(
        other.host.ensure_running(&name("tasks"), &Stamper).err(),
        Some(EnsureError::BadAnswer)
    );
}

/// R-17: the handshake alone over a socket pair: the level gate and the stamp, with the `Client` of the local connection.
#[test]
fn r17_the_handshake_over_a_socket_pair() {
    let pair = |level| {
        let (mine, theirs) = UnixStream::pair().unwrap();
        let behaviour = Behaviour {
            level,
            ..Behaviour::default()
        };
        std::thread::spawn(move || serve_one(theirs, &behaviour, Duration::ZERO));
        fs_os_unix_peer::local_link(mine)
    };
    let ok = handshake(pair(1), &name("tasks"), &Stamper, Levels::default()).unwrap();
    assert_eq!((ok.level, ok.provider.as_str()), (1, "fake"));
    assert_eq!(
        handshake(pair(0), &name("tasks"), &Stamper, Levels::default()).err(),
        Some(EnsureError::VersionTooOld {
            said: 0,
            minimum: 1
        })
    );
    assert_eq!(
        handshake(pair(2), &name("tasks"), &Stamper, Levels::default()).err(),
        Some(EnsureError::VersionTooNew {
            said: 2,
            maximum: 1
        })
    );
    assert_eq!(
        handshake(pair(1), &name("tasks"), &WrongStamp, Levels::default()).err(),
        Some(EnsureError::Refused)
    );
}

/// R-18: the words of the refusals are stable.
#[test]
fn r18_the_refusal_words_are_stable() {
    let words = [
        EnsureError::NotInstalled.word(),
        EnsureError::Unreachable(Why::Start).word(),
        EnsureError::VersionTooOld {
            said: 0,
            minimum: 1,
        }
        .word(),
        EnsureError::VersionTooNew {
            said: 2,
            maximum: 1,
        }
        .word(),
        EnsureError::NoStamp.word(),
        EnsureError::Refused.word(),
        EnsureError::BadAnswer.word(),
    ];
    assert_eq!(
        words,
        [
            "module-not-installed",
            "module-unreachable",
            "module-version-too-old",
            "module-version-too-new",
            "module-no-stamp",
            "module-refused",
            "module-bad-answer",
        ]
    );
}

/// R-18: the bound of a call is a property of the link: a module that answered `hello` and then stays silent ends a later call at the
/// bound of the host (`Limits::call`), not never.
#[test]
fn r18_a_silent_module_ends_a_call_at_the_bound() {
    let how = Start::Listens {
        after: Duration::ZERO,
        behaviour: Behaviour {
            stall_later_calls: Duration::from_secs(30),
            ..Behaviour::default()
        },
    };
    let bound = Limits {
        call: Duration::from_millis(300),
        ..limits()
    };
    let rig = support::rig::rig_with(how, bound);
    let mut connected = rig
        .host
        .ensure_running(&name("tasks"), &Stamper)
        .expect("hello is answered");
    let stamp = Stamper
        .mint(connected.client.connection().as_bytes(), &name("tasks"))
        .expect("a stamp");
    let started = std::time::Instant::now();
    let answer = connected.client.call(
        Some(stamp),
        fs_connection_local_contract::encode_call(fs_connection_local_contract::Word::Page, &[1]),
    );
    assert!(
        matches!(answer, Err(fs_connection_local::CallError::Frame(_))),
        "{answer:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the call must end near the bound, not wait for the module"
    );
}
