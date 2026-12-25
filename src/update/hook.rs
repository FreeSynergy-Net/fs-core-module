//! The hook itself: the mark of the last run and the watcher of this run, behind two calls of the host.
//!
//! Pattern: Facade – puts the Observer/Strategy parts of this crate behind `before_open` and `after_end`; the host wraps it in its own
//! start hook (Adapter), so this crate names nothing of the starter.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Mark, Marker, POLL, Role, Running, Say, State, Watched, Watcher};

/// How long the end of the window waits for the watcher.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// What the hook needs to know of one installed module: its name and the file of its `service`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleFact {
    /// The module name.
    pub name: String,
    /// The file the module's service runs from; `None` when the module has none (it is then not watched).
    pub service: Option<PathBuf>,
}

/// The files to watch: the own file and the service of every module that has one; a file that cannot be stamped is left out.
#[must_use]
pub fn watched_files(own: Option<PathBuf>, modules: &[ModuleFact]) -> Vec<Watched> {
    let mut files = Vec::new();
    if let Some(w) = own.and_then(|p| Watched::begin(p, Role::Own)) {
        files.push(w);
    }
    for m in modules {
        if let Some(w) = m
            .service
            .clone()
            .and_then(|p| Watched::begin(p, Role::Module(m.name.clone())))
        {
            files.push(w);
        }
    }
    files
}

/// The hook: the marker of the last run, and the watcher of this run.
pub struct UpdateHook {
    program: String,
    marker: Option<Marker>,
    watcher: Mutex<Option<Watcher>>,
    running: Mutex<Option<Running>>,
    say: Say,
}

impl UpdateHook {
    /// A hook for `program` over given parts: the marker (`None`: no state folder, said at the start), the watcher and where the lines go.
    #[must_use]
    pub fn new(program: &str, marker: Option<Marker>, watcher: Watcher, say: Say) -> Self {
        Self {
            program: program.to_owned(),
            marker,
            watcher: Mutex::new(Some(watcher)),
            running: Mutex::new(None),
            say,
        }
    }

    /// Before the window opens: say how the last run ended, write the mark of this run, start the watcher.
    pub fn before_open(&self, version: &str) {
        let mut after_update = false;
        match &self.marker {
            Some(m) => {
                if let Some(last) = m.read() {
                    (self.say)(&last.said(&self.program).0);
                    after_update = last.after_update || last.state == State::Restarted;
                }
                if m.write(&Mark::running(version, after_update)).is_err() {
                    (self.say)(
                        "update-marker-unwritable note=\"a crash of this run will not be told at the next start\"",
                    );
                }
            }
            None => (self.say)(
                "update-marker-off note=\"no state folder (XDG_STATE_HOME, HOME): a crash will not be told at the next start\"",
            ),
        }
        if let Some(w) = self.watcher.lock().ok().and_then(|mut g| g.take()) {
            if w.is_empty() {
                (self.say)(
                    "update-nothing-to-watch note=\"the own file and the module services cannot be stamped\"",
                );
            } else if let Ok(mut r) = self.running.lock() {
                *r = Some(Running::spawn(w, POLL, Arc::clone(&self.say)));
            }
        }
    }

    /// After the window ended with `code`: stop the watcher, clear the mark (a clean end) or write the exit code.
    pub fn after_end(&self, code: i32) {
        if let Some(r) = self.running.lock().ok().and_then(|mut g| g.take())
            && !r.stop(STOP_WAIT)
        {
            (self.say)(
                "update-watcher-hung note=\"the watcher did not end in time (a call to a module hangs); it is left behind, the window ends\"",
            );
        }
        let Some(m) = &self.marker else { return };
        if code == 0 {
            m.clear();
        } else if let Some(mut mark) = m.read() {
            mark.state = State::Exited(code);
            let _ = m.write(&mark);
        }
    }
}
