//! The index behind the Hermes column, and the runs that can be put back.

use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use ncrs_core::INDEX_NOT_OPEN;
use ncrs_index::Index;

mod runs;

#[cfg(test)]
mod tests;

pub use crate::execute::UndoReport;
pub use crate::reading_support::ReadProgress;
pub use runs::{remove_emptied_folders, runs_of_index, undo_run, undo_run_matching};
pub use runs::{RecentRun, RunSummary};

type IndexSlot = Arc<Mutex<Option<Index>>>;

/// The handle of the column: the index the pipeline shares.
#[derive(Clone)]
pub struct ChatAccess {
    slot: IndexSlot,
}

impl fmt::Debug for ChatAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatAccess").finish_non_exhaustive()
    }
}

impl ChatAccess {
    pub fn new(slot: IndexSlot) -> Self {
        Self { slot }
    }

    /// How many documents the index holds below `folder`.
    pub fn documents_under(&self, folder: &Path) -> Result<usize, String> {
        self.with_index(|index| {
            index
                .documents_under(folder)
                .map(|found| found.len())
                .map_err(|err| err.to_string())
        })
    }

    /// How many documents below `folder` have a text, and how many of them
    /// the AI has read and sorted.
    pub fn ai_coverage_under(&self, folder: &Path) -> Result<(usize, usize), String> {
        self.with_index(|index| {
            index
                .ai_coverage_beneath(folder)
                .map_err(|err| err.to_string())
        })
    }

    fn with_index<T>(&self, work: impl FnOnce(&Index) -> Result<T, String>) -> Result<T, String> {
        let guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        work(index)
    }
}
