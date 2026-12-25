//! The ONE place that holds the list pattern of the installed modules: a plain list with a revision, an entry log and a live view.
//!
//! Pattern: Registry (minimal) + Observer. THIS FILE WILL BE REPLACED by the registry repo `fs-core-registry` when it has a head; it is kept
//! small on purpose (no second registry design): one writer (the host), a revision raised by every change, a bounded entry log, and a
//! view that readers hold instead of a copy. Everything else in this crate reaches the list only through this file.

use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

/// The most log lines kept; older ones go and are counted.
pub const LOG_BOUND: usize = 1024;

/// What an entry of the list has: its key.
pub trait Keyed {
    /// The key of this entry; the same on every call.
    fn key(&self) -> &str;
}

/// What happened to an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// An entry was added.
    Registered,
    /// An entry was taken away.
    Removed,
}

/// One line of the entry log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    /// The list revision this change produced.
    pub revision: u64,
    /// What happened.
    pub action: Action,
    /// The key of the entry.
    pub key: String,
    /// When, in monotonic milliseconds the caller read.
    pub at_ms: u64,
}

/// The list: entries by key, a revision, a bounded log.
pub struct List<T> {
    entries: BTreeMap<String, T>,
    revision: u64,
    log: VecDeque<LogEntry>,
    dropped: u64,
}

impl<T: Keyed> Default for List<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Keyed> List<T> {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            revision: 0,
            log: VecDeque::new(),
            dropped: 0,
        }
    }

    fn note(&mut self, action: Action, key: &str, at_ms: u64) {
        self.revision += 1;
        self.log.push_back(LogEntry {
            revision: self.revision,
            action,
            key: key.to_owned(),
            at_ms,
        });
        while self.log.len() > LOG_BOUND {
            self.log.pop_front();
            self.dropped += 1;
        }
    }

    /// Adds an entry under its key, replacing none: a taken key is refused (`false`).
    pub fn register(&mut self, entry: T, at_ms: u64) -> bool {
        let key = entry.key().to_owned();
        if self.entries.contains_key(&key) {
            return false;
        }
        self.entries.insert(key.clone(), entry);
        self.note(Action::Registered, &key, at_ms);
        true
    }

    /// Takes the entry under `key` away; `false` when there is none.
    pub fn remove(&mut self, key: &str, at_ms: u64) -> bool {
        let gone = self.entries.remove(key).is_some();
        if gone {
            self.note(Action::Removed, key, at_ms);
        }
        gone
    }

    /// The entry under `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&T> {
        self.entries.get(key)
    }

    /// All entries in key order.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.entries.values()
    }

    /// The revision: 0 for a new list, raised by every change.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The log lines, oldest first.
    pub fn log(&self) -> impl Iterator<Item = &LogEntry> {
        self.log.iter()
    }

    /// How many log lines were dropped because the log was full.
    #[must_use]
    pub fn log_dropped(&self) -> u64 {
        self.dropped
    }
}

/// What a read of the view gives: the list as the host last said it, with its revision.
#[derive(Debug)]
pub struct Seen<T> {
    /// The entries (shared; never a private copy that could drift).
    pub value: Arc<Vec<T>>,
    /// The list revision of this state.
    pub revision: u64,
}

/// What a subscriber hears: the list changed, at this revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed(pub u64);

struct Inner<T> {
    seen: Seen<T>,
    subscribers: Vec<Sender<Changed>>,
}

/// The live view of the list: readers hold this and are told when it changes.
pub struct View<T> {
    inner: Mutex<Inner<T>>,
}

impl<T> View<T> {
    /// A view that shows an empty list at revision 0.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                seen: Seen {
                    value: Arc::new(Vec::new()),
                    revision: 0,
                },
                subscribers: Vec::new(),
            }),
        }
    }

    /// The host says the list is now `value` at `revision` (only the host calls this); subscribers are told.
    pub fn publish(&self, revision: u64, value: Vec<T>) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.seen = Seen {
            value: Arc::new(value),
            revision,
        };
        inner
            .subscribers
            .retain(|s| s.send(Changed(revision)).is_ok());
    }

    /// The list as the host last said it.
    #[must_use]
    pub fn read(&self) -> Seen<T> {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        Seen {
            value: Arc::clone(&inner.seen.value),
            revision: inner.seen.revision,
        }
    }

    /// Hears every change from now on.
    #[must_use]
    pub fn subscribe(&self) -> Receiver<Changed> {
        let (tx, rx) = channel();
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .subscribers
            .push(tx);
        rx
    }
}

impl<T> Default for View<T> {
    fn default() -> Self {
        Self::new()
    }
}
