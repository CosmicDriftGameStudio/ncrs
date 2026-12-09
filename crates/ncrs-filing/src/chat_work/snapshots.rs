//! What the UI shows while a run holds the index: the kinds last read. Every
//! handle of one module shares them, so a write through any of them drops what
//! the others would still show.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ncrs_index::Kinds;

/// Which state of the snapshots a read began in; a write in between makes it stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generation(u64);

#[derive(Debug, Default)]
struct Held {
    generation: u64,
    kinds: Option<Kinds>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshots {
    held: Arc<Mutex<Held>>,
}

impl Snapshots {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn kinds(&self) -> Option<Kinds> {
        self.held().kinds.clone()
    }

    /// Taken before the index is read: a read that is remembered later is dropped when a write
    /// came in between, because the writers do not wait for the index.
    pub(crate) fn generation(&self) -> Generation {
        Generation(self.held().generation)
    }

    pub(crate) fn remember_kinds(&self, read_in: Generation, kinds: &Kinds) {
        let mut held = self.held();
        if held.generation == read_in.0 {
            held.kinds = Some(kinds.clone());
        }
    }

    /// Called after every write to rules or kinds: the next read while the
    /// index is busy has nothing to show rather than something outdated.
    pub(crate) fn forget(&self) {
        let mut held = self.held();
        held.generation = held.generation.wrapping_add(1);
        held.kinds = None;
    }
}
