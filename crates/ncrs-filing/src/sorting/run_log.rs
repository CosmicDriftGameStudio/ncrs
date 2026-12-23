//! One run in the journal, of files or of mail: its batches, one per target
//! and transfer, opened when the first file needs them.

use std::path::Path;

use ncrs_fs::transfer::Progress;
use ncrs_index::{BatchId, BatchKind, Index, TargetId, Transfer};
use ncrs_intake::SortTarget;

use super::access::SortingAccess;
use super::error::SortError;
use super::ready::TargetState;
use super::run::{is_usable, PlaceOutcome, RunPlace};
use crate::execute::{open_run_batch, run_one, ExecutionItem, ItemOutcome, RunPlaces};

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStart {
    Plan,
    Answer,
    Watcher,
    Mail { automatic: bool },
}

pub struct RunLog<'a> {
    access: &'a SortingAccess,
    /// What the history calls the run.
    name: &'a str,
    start: RunStart,
    /// The targets of the source.
    allowed: &'a [TargetId],
    batches: Vec<(BatchId, Option<(TargetId, Transfer)>)>,
}

impl<'a> RunLog<'a> {
    /// Nothing is begun while a target waits.
    pub fn new(
        access: &'a SortingAccess,
        name: &'a str,
        start: RunStart,
        allowed: &'a [TargetId],
    ) -> Result<Self, SortError> {
        let waiting = access.waiting(allowed);
        if !waiting.is_empty() {
            return Err(SortError::Waiting(waiting));
        }
        Ok(Self {
            access,
            name,
            start,
            allowed,
            batches: Vec::new(),
        })
    }

    pub fn access(&self) -> &'a SortingAccess {
        self.access
    }

    pub fn name(&self) -> &'a str {
        self.name
    }

    /// The first batch, which is the id of the run.
    pub fn run(&self) -> Option<BatchId> {
        self.batches.first().map(|(batch, _)| *batch)
    }

    /// Makes `batch` one of the run.
    pub fn join(&self, index: &Index, batch: BatchId) -> Result<(), SortError> {
        index.join_run(batch, self.run().unwrap_or(batch))?;
        match self.start {
            RunStart::Answer => index.mark_as_answer(batch)?,
            RunStart::Mail { automatic } => index.record_mail_run(batch, automatic)?,
            RunStart::Plan | RunStart::Watcher => {}
        }
        Ok(())
    }

    /// The first batch of the run; one that holds no files when there is none.
    pub fn run_or_empty(&mut self) -> Result<BatchId, SortError> {
        if let Some(run) = self.run() {
            return Ok(run);
        }
        let batch = self.access.with_index(|index| {
            let batch = index.begin_named_batch(BatchKind::Hermes, self.name, Transfer::Copy)?;
            self.join(index, batch)?;
            Ok(batch)
        })?;
        self.batches.push((batch, None));
        Ok(batch)
    }

    /// The target of a place, asked again before every file.
    pub fn target_of(&self, place: &RunPlace) -> Result<SortTarget, PlaceOutcome> {
        let is_allowed = self.allowed.contains(&place.target) && is_usable(&place.relative);
        let found = self.access.target(&place.target).filter(|_| is_allowed);
        let target = found.ok_or(PlaceOutcome::BadPlace)?;
        match self.access.target_state(&place.target) {
            TargetState::Waiting(reason) => Err(PlaceOutcome::Waiting(reason)),
            TargetState::Ready => Ok(target),
        }
    }

    /// Carries one file out. `own_batch` opens a new batch for it.
    pub fn file(
        &mut self,
        source: &Path,
        target: &SortTarget,
        transfer: Transfer,
        item: &ExecutionItem,
        own_batch: bool,
    ) -> Result<PlaceOutcome, SortError> {
        let places = RunPlaces {
            source,
            target: &target.path,
            inside_target: source.starts_with(&target.path),
        };
        let key = Some((target.id.clone(), transfer));
        let open = self.batches.iter().find(|(_, of)| *of == key && !own_batch);
        let batch = match open {
            Some((batch, _)) => *batch,
            None => {
                let kind = match self.start {
                    RunStart::Watcher => BatchKind::Filing,
                    _ => BatchKind::Hermes,
                };
                let batch = self.access.with_index(|index| {
                    let batch = open_run_batch(index, kind, self.name, transfer, &places)?;
                    self.join(index, batch)?;
                    Ok(batch)
                })?;
                self.batches.push((batch, key));
                batch
            }
        };
        // An error leaves the journal entry `pending` for `reconcile`.
        let outcome = self
            .access
            .with_index(|index| Ok(run_one(index, batch, transfer, &places, item)?))?;
        Ok(match outcome {
            ItemOutcome::Moved => PlaceOutcome::Done,
            ItemOutcome::Skipped(reason) => PlaceOutcome::Skipped(reason),
        })
    }

    /// Does `work` for each entry, and closes the batches however it went.
    /// After a stop the rest is `refused`.
    pub fn each<E, R, P: Progress>(
        &mut self,
        entries: impl ExactSizeIterator<Item = E>,
        progress: &mut P,
        refused: impl Fn(&E) -> R,
        mut work: impl FnMut(&mut Self, &E) -> Result<R, SortError>,
    ) -> Result<Vec<R>, SortError> {
        let total = entries.len();
        let mut stopped = false;
        let done = entries
            .enumerate()
            .map(|(at, entry)| {
                let report = if stopped {
                    refused(&entry)
                } else {
                    work(self, &entry)?
                };
                stopped = stopped || progress.advanced(at + 1, total).is_err();
                Ok(report)
            })
            .collect::<Result<Vec<_>, SortError>>();
        let closed = self.batches.iter().try_for_each(|(batch, _)| {
            self.access
                .with_index(|index| Ok(index.finish_batch(*batch)?))
        });
        let reports = done?;
        closed?;
        Ok(reports)
    }
}
