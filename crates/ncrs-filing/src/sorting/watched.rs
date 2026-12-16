//! Filing from a watched source without being asked: only what one rule
//! decides, and only files that came after the user last filed the source, or
//! after it was watched when that never happened.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ncrs_fs::transfer::Progress;
use ncrs_index::{BatchKind, DocumentStatus, FileStamp, Index, ReviewReason, TargetId};
use ncrs_intake::{OnNoText, OnSeveralTargets, SortSource};

use super::access::{text, SortingAccess};
use super::plan_run::{
    files_of, plan_watched, source_root, PlanError, PlanFiles, PlanRequest, PlanRow, RowPlace,
    RowState,
};
use super::read_unknown::ReadUnknown;
use super::ready::{is_on_own_volume, source_is_mounted, WaitReason};
use super::run::{run_as, RunEntry, RunError, RunRequest, SortReport};
use crate::execute::reconcile;
use crate::reading_support::{walk_sorted, ReadError, ReadProgress};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchedFiles {
    Changed(Vec<PathBuf>),
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchedReport {
    Skipped(WatchedSkip),
    /// The first look at the source. The next one files what came since the
    /// last run the user confirmed; the rest stays.
    BacklogRecorded {
        files: usize,
    },
    SourceWaiting(SourceWait),
    Waiting(Vec<(TargetId, WaitReason)>),
    Done {
        run: SortReport,
        asked: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceWait {
    Folder(ReadError),
    /// The volume the source is on is not there.
    NotMounted,
}

impl SourceWait {
    fn from_error(source: &SortSource, err: ReadError) -> Self {
        match err {
            ReadError::Gone if source.own_volume == Some(true) => Self::NotMounted,
            other => Self::Folder(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchedSkip {
    NotWatched,
    Paused,
    /// The user is looking at a plan of this source.
    Busy,
    InsideTarget,
}

/// `name` is what the history calls the run.
pub fn run_watched<P: Progress>(
    access: &SortingAccess,
    source: &SortSource,
    files: &WatchedFiles,
    busy_source: Option<&Path>,
    name: &str,
    progress: &mut P,
) -> Result<WatchedReport, String> {
    let volume = Volume {
        is_mounted: |root: &Path| source_is_mounted(source, root),
        is_own: is_on_own_volume,
    };
    watch_with(access, source, files, busy_source, name, progress, volume)
}

/// What the system says of the volume a source is on.
pub struct Volume<M, O> {
    pub is_mounted: M,
    pub is_own: O,
}

pub fn watch_with<P: Progress>(
    access: &SortingAccess,
    source: &SortSource,
    files: &WatchedFiles,
    busy_source: Option<&Path>,
    name: &str,
    progress: &mut P,
    volume: Volume<impl Fn(&Path) -> bool, impl Fn(&Path) -> Option<bool>>,
) -> Result<WatchedReport, String> {
    let Volume { is_mounted, is_own } = volume;
    let waiting = |err| WatchedReport::SourceWaiting(SourceWait::from_error(source, err));
    if !source.watch {
        return Ok(WatchedReport::Skipped(WatchedSkip::NotWatched));
    }
    if is_paused(access, source) {
        return Ok(WatchedReport::Skipped(WatchedSkip::Paused));
    }
    let root = match source_root(source) {
        Ok(root) => root,
        Err(err) => return Ok(waiting(err)),
    };
    let is_busy = busy_source.is_some_and(|busy| {
        busy == source.path
            || ncrs_intake::canonical_path(busy).is_ok_and(|canonical_busy| canonical_busy == root)
    });
    if access.is_in_target(&root) {
        return Ok(WatchedReport::Skipped(WatchedSkip::InsideTarget));
    }
    if !is_mounted(&root) {
        return Ok(WatchedReport::SourceWaiting(SourceWait::NotMounted));
    }
    let _work = access.index_work.begin();
    access.with_index(|index| reconcile(index).map_err(text))?;

    let own_volume = is_own(&root);
    let volume_changed = || is_own(&root) != own_volume;
    if needs_backlog(access, source, own_volume)? {
        return match backlog_of(&root) {
            Err(err) => Ok(waiting(err)),
            // Plugged in or out while it was walked, the list is cut short.
            Ok(_) if !is_mounted(&root) || volume_changed() => {
                Ok(WatchedReport::SourceWaiting(SourceWait::NotMounted))
            }
            Ok(backlog) => record_backlog(access, source, &backlog, own_volume),
        };
    }
    // After the stock: that one files nothing, and what comes while the plan is
    // open or ncrs is closed must count as new.
    if is_busy {
        return Ok(WatchedReport::Skipped(WatchedSkip::Busy));
    }
    // Before the walk: while a drive is away this is asked again and again.
    let targets_waiting = access.waiting(&source.targets);
    if !targets_waiting.is_empty() {
        return Ok(WatchedReport::Waiting(targets_waiting));
    }
    // Another drive can appear under the same path, and the last run says
    // nothing about what is on that one.
    let last_run = if own_volume == Some(true) {
        None
    } else {
        access.with_index(|index| {
            index
                .last_confirmed_run_from(&source.path, &root)
                .map_err(text)
        })?
    };
    let new = match new_files(access, source, &root, files, last_run)? {
        Ok(new) => new,
        Err(err) => return Ok(waiting(err)),
    };
    if volume_changed() {
        return Ok(WatchedReport::SourceWaiting(SourceWait::NotMounted));
    }
    let request = PlanRequest {
        source: source.clone(),
        files: PlanFiles::Listed(new),
        read: ReadUnknown::No,
    };
    let planned = match plan_watched(access, &request) {
        Ok(planned) => planned,
        Err(PlanError::Source(err)) => return Ok(waiting(err)),
        Err(err) => return Err(err.to_string()),
    };
    if !planned.waiting.is_empty() {
        return Ok(WatchedReport::Waiting(planned.waiting));
    }
    let mut entries = Vec::new();
    let mut asked = 0;
    for row in &planned.rows {
        match access.with_index(|index| step(index, source, row))? {
            Step::File(entry) => entries.push(entry),
            Step::Asked => asked += 1,
            Step::Leave => {}
        }
    }
    let run_request = RunRequest {
        name: name.to_owned(),
        source: source.clone(),
        entries,
        transfer: source.transfer,
    };
    match run_as(access, &run_request, BatchKind::Filing, progress) {
        Ok(run) => Ok(WatchedReport::Done { run, asked }),
        Err(RunError::Waiting(targets)) => Ok(WatchedReport::Waiting(targets)),
        Err(RunError::Source(err)) => Ok(waiting(err)),
        Err(err) => Err(err.to_string()),
    }
}

/// The sources are taken stock of anew the next time they are watched: what
/// came while nobody watched is only new when it came after a confirmed run.
pub fn forget_backlog(access: &SortingAccess, sources: &[PathBuf]) -> Result<(), String> {
    access.with_index(|index| {
        sources
            .iter()
            .try_for_each(|source| index.forget_backlog(source).map_err(text))
    })
}

fn is_paused(access: &SortingAccess, source: &SortSource) -> bool {
    access
        .sources
        .iter()
        .any(|entry| entry.source.path == source.path && entry.paused.is_some())
}

/// Nothing was taken stock of yet, or what was lay on another volume: an empty
/// mount point then, the drive now.
fn needs_backlog(
    access: &SortingAccess,
    source: &SortSource,
    own_volume: Option<bool>,
) -> Result<bool, String> {
    access.with_index(|index| {
        if !index.has_source_backlog(&source.path).map_err(text)? {
            return Ok(true);
        }
        let recorded = index.source_backlog_volume(&source.path).map_err(text)?;
        Ok(matches!((recorded, own_volume), (Some(then), Some(now)) if then != now))
    })
}

/// All files, whatever the filter says: a filter changed later must not make
/// old files new. The same goes for targets below the source.
fn backlog_of(root: &Path) -> Result<Vec<(PathBuf, FileStamp)>, ReadError> {
    let walked = walk_sorted(root, &[], &ReadProgress::default())?;
    Ok(walked
        .into_iter()
        .map(|file| (root.join(&file.relative), file.stamp))
        .collect())
}

fn record_backlog(
    access: &SortingAccess,
    source: &SortSource,
    backlog: &[(PathBuf, FileStamp)],
    own_volume: Option<bool>,
) -> Result<WatchedReport, String> {
    access.with_index_mut(|index| {
        index
            .set_source_backlog(&source.path, backlog, own_volume)
            .map_err(text)
    })?;
    Ok(WatchedReport::BacklogRecorded {
        files: backlog.len(),
    })
}

fn new_files(
    access: &SortingAccess,
    source: &SortSource,
    root: &Path,
    files: &WatchedFiles,
    last_run: Option<i64>,
) -> Result<Result<Vec<PathBuf>, ReadError>, String> {
    let wanted = match files {
        WatchedFiles::All => PlanFiles::All,
        WatchedFiles::Changed(paths) => PlanFiles::Listed(paths.clone()),
    };
    let found = match files_of(access, root, &wanted, &ReadProgress::default()) {
        Ok(found) => found,
        Err(err) => return Ok(Err(err)),
    };
    let now = SystemTime::now();
    let mut new = Vec::new();
    for file in found {
        let path = root.join(&file.relative);
        let is_new = came_since(last_run, file.stamp, now)
            || !access.with_index(|index| {
                index
                    .is_backlog(&source.path, &path, file.stamp)
                    .map_err(text)
            })?;
        if is_new {
            new.push(path);
        }
    }
    Ok(Ok(new))
}

/// ponytail: the modification time stands for the arrival. A file that kept an
/// older one (unpacked, copied with its times) waits in the plan; the creation
/// time would find more of them, but not every file system has one. A time in
/// the future says nothing about the arrival, so the stock decides.
fn came_since(last_run: Option<i64>, stamp: FileStamp, now: SystemTime) -> bool {
    let Some(started_at) = last_run.and_then(|seconds| u64::try_from(seconds).ok()) else {
        return false;
    };
    stamp.mtime <= now
        && stamp
            .mtime
            .duration_since(UNIX_EPOCH)
            .is_ok_and(|modified| modified.as_secs() >= started_at)
}

enum Step {
    File(RunEntry),
    Asked,
    Leave,
}

fn step(index: &Index, source: &SortSource, row: &PlanRow) -> Result<Step, String> {
    let (Some(id), Some(hash)) = (row.document, row.hash) else {
        return Ok(Step::Leave);
    };
    let Some(document) = index.document(id).map_err(text)? else {
        return Ok(Step::Leave);
    };
    // A copy of a document that lies elsewhere is the user's, and a filed
    // document is done with.
    if document.path != row.path || document.status == DocumentStatus::Filed {
        return Ok(Step::Leave);
    }
    let question = index.open_review_of(id).map_err(text)?;
    let file = |places: &[RowPlace]| {
        Step::File(RunEntry {
            path: row.path.clone(),
            hash,
            document: Some(id),
            places: places
                .iter()
                .map(|place| (place.target.clone(), place.relative.clone()))
                .collect(),
        })
    };
    let ask = |reason: ReviewReason| -> Result<Step, String> {
        index.add_review_shared(id, reason).map_err(text)?;
        Ok(Step::Asked)
    };
    match &row.state {
        RowState::Place(place) => Ok(file(std::slice::from_ref(place))),
        RowState::Several(_) if question.is_some() => Ok(Step::Leave),
        RowState::Several(places) => match source.several {
            OnSeveralTargets::CopyToAll => Ok(file(places)),
            OnSeveralTargets::Ask => ask(ReviewReason::SeveralTargets),
        },
        RowState::NoText if question.is_none() && source.no_text == OnNoText::Ask => {
            ask(ReviewReason::NoText)
        }
        _ => Ok(Step::Leave),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_a_time_between_the_last_run_and_now_counts_as_come_since() {
        let at = |seconds| UNIX_EPOCH + Duration::from_secs(seconds);
        let came = |last_run, seconds| {
            let stamp = FileStamp {
                size: 1,
                mtime: at(seconds),
            };
            came_since(last_run, stamp, at(200))
        };

        assert!(came(Some(100), 100) && came(Some(100), 200));
        assert!(!came(Some(100), 99), "seen by the run");
        assert!(!came(Some(100), 201), "a time in the future");
        assert!(!came(None, 150), "never filed");
    }
}
