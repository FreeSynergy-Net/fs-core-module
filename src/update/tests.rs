//! The hook as a whole: the marker over two starts, and a real replacement of a file in a temporary folder.
//!
//! Pattern: Observer – the files are watched, what happens is a replaceable strategy.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;

struct Quiet;
impl Transaction for Quiet {
    fn busy(&self) -> bool {
        false
    }
}

#[derive(Clone, Default)]
struct Rec(Arc<Mutex<Vec<String>>>);
impl Act for Rec {
    fn end_module(&self, m: &str) -> Result<Option<super::saved::Saved>, String> {
        self.0.lock().unwrap().push(format!("end {m}"));
        Ok(Some(super::saved::Saved::Saved))
    }
    fn restart_own(&self) -> Result<(), String> {
        self.0.lock().unwrap().push("restart".into());
        Ok(())
    }
}

fn lines() -> (Say, Arc<Mutex<Vec<String>>>) {
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = Arc::clone(&got);
    (
        Arc::new(move |l: &str| g.lock().unwrap().push(l.to_owned())),
        got,
    )
}

fn hook(dir: &std::path::Path, files: Vec<Watched>, rec: &Rec, say: Say) -> UpdateHook {
    let w = Watcher::new(
        files,
        Box::new(Quiet),
        Box::new(NoSignal),
        Box::new(rec.clone()),
        Duration::ZERO,
    );
    UpdateHook::new("starter", Some(Marker::in_folder(dir, "starter")), w, say)
}

#[test]
fn a_clean_end_leaves_no_mark_and_a_failed_end_is_told_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let rec = Rec::default();

    let (say, got) = lines();
    let h = hook(dir.path(), vec![], &rec, say);
    h.before_open("0.0.8");
    h.after_end(0);
    assert!(Marker::in_folder(dir.path(), "starter").read().is_none());
    assert!(
        got.lock()
            .unwrap()
            .iter()
            .all(|l| !l.starts_with("update-crash")),
        "{:?}",
        got.lock().unwrap()
    );

    let h = hook(dir.path(), vec![], &rec, lines().0);
    h.before_open("0.0.8");
    h.after_end(3);
    let (say, got) = lines();
    hook(dir.path(), vec![], &rec, say).before_open("0.0.8");
    let said = got.lock().unwrap().clone();
    assert!(
        said.iter()
            .any(|l| l.starts_with("update-crash program=starter version=0.0.8 exit=3")),
        "{said:?}"
    );
}

#[test]
fn a_run_that_never_reached_after_end_is_a_crash_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    hook(dir.path(), vec![], &Rec::default(), lines().0).before_open("0.0.8");
    // no after_end: a panic or a signal
    let (say, got) = lines();
    hook(dir.path(), vec![], &Rec::default(), say).before_open("0.0.8");
    assert!(
        got.lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("update-crash program=starter version=0.0.8 exit=unknown"))
    );
}

#[test]
fn a_restart_without_session_is_told_and_a_crash_after_it_is_a_crash_after_update() {
    let dir = tempfile::tempdir().unwrap();
    let m = Marker::in_folder(dir.path(), "starter");
    let mut mark = Mark::running("0.0.7", true);
    mark.state = State::Restarted;
    m.write(&mark).unwrap();
    let (say, got) = lines();
    hook(dir.path(), vec![], &Rec::default(), say).before_open("0.0.8");
    assert!(
        got.lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("update-session-not-restored program=starter"))
    );
    // this run (the first after the update) dies without a word
    let (say, got) = lines();
    hook(dir.path(), vec![], &Rec::default(), say).before_open("0.0.8");
    assert!(
        got.lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("update-crash-after-update program=starter")),
        "{:?}",
        got.lock().unwrap()
    );
}

#[test]
fn a_service_file_replaced_during_the_window_is_ended_through_the_hook() {
    let dir = tempfile::tempdir().unwrap();
    let svc = dir.path().join("service");
    std::fs::write(&svc, "v1").unwrap();
    let rec = Rec::default();
    let (say, got) = lines();
    let files = vec![Watched::begin(svc.clone(), Role::Module("planning".into())).unwrap()];
    let w = Watcher::new(
        files,
        Box::new(Quiet),
        Box::new(NoSignal),
        Box::new(rec.clone()),
        Duration::ZERO,
    );
    let h = UpdateHook::new(
        "starter",
        Some(Marker::in_folder(dir.path(), "starter")),
        w,
        say,
    );
    h.before_open("0.0.8");
    let new = dir.path().join("service.new");
    std::fs::write(&new, "v2 is longer").unwrap();
    std::fs::rename(&new, &svc).unwrap();
    // the thread polls every POLL (5 s): wait for one look, then the second acts (settle is zero)
    std::thread::sleep(POLL * 2 + Duration::from_secs(1));
    h.after_end(0);
    assert_eq!(
        *rec.0.lock().unwrap(),
        ["end planning"],
        "{:?}",
        got.lock().unwrap()
    );
    assert!(
        got.lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("update-module-ended module=planning saved=saved"))
    );
}

#[test]
fn two_windows_of_one_program_keep_their_own_marks() {
    let dir = tempfile::tempdir().unwrap();
    let one = |name: &str, say: Say| {
        let w = Watcher::new(
            vec![],
            Box::new(Quiet),
            Box::new(NoSignal),
            Box::new(Rec::default()),
            Duration::ZERO,
        );
        UpdateHook::new("starter", Some(Marker::in_folder(dir.path(), name)), w, say)
    };
    let (say1, got1) = lines();
    let (say2, got2) = lines();
    let first = one("starter", say1);
    let second = one("starter-2", say2);
    first.before_open("0.0.8");
    second.before_open("0.0.8");
    assert!(
        got2.lock()
            .unwrap()
            .iter()
            .all(|l| !l.starts_with("update-crash")),
        "{:?}",
        got2.lock().unwrap()
    );
    // the first window ends cleanly: the mark of the second stays (a later crash of the second is not lost)
    first.after_end(0);
    assert!(Marker::in_folder(dir.path(), "starter").read().is_none());
    assert_eq!(
        Marker::in_folder(dir.path(), "starter-2")
            .read()
            .unwrap()
            .state,
        State::Running
    );
    assert!(
        got1.lock()
            .unwrap()
            .iter()
            .all(|l| !l.starts_with("update-crash"))
    );
}
