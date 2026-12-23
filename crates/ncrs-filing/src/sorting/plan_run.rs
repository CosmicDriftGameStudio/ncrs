//! What a run over a source would do. Nothing is moved here; files the index
//! does not know are read into it when the caller allows that.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use ncrs_fs::search::PathFilter;
use ncrs_index::{ContentHash, DocumentId, FileStamp, RuleId, TargetId};
use ncrs_intake::{
    canonical_path, has_symlink_ancestor_under, Location, LocationMode, LocationTransfer,
    SortSource, Subject,
};

use super::access::SortingAccess;
use super::decider::{Candidate, Decider};
use super::error::SortError;
use super::read_unknown::{find, stamp_at, Found, KnownFile, NotRead, ReadUnknown};
use super::ready::WaitReason;
use crate::reading_support::{
    in_parallel, is_stopped, read_error, walk_sorted, ReadError, ReadProgress, Walked,
};
use crate::rules_work::{order_moves, ArchiveMove};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRequest {
    /// Need not be a configured one: a one-time run builds its own.
    pub source: SortSource,
    pub files: PlanFiles,
    pub read: ReadUnknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanFiles {
    All,
    Listed(Vec<PathBuf>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortPlan {
    /// The folder of the source; the rows are below it.
    pub root: PathBuf,
    pub rows: Vec<PlanRow>,
    /// The targets that cannot be filed into. While there is one, nothing of
    /// the source may be run.
    pub waiting: Vec<(TargetId, WaitReason)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRow {
    /// Below `SortPlan::root`.
    pub relative: PathBuf,
    pub path: PathBuf,
    pub stamp: FileStamp,
    pub hash: Option<ContentHash>,
    pub document: Option<DocumentId>,
    pub state: RowState,
}

pub use ncrs_intake::{Place as RowPlace, RowState, TakenBy as Taken};

/// How a plan is made beyond what is asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlanHow<'a> {
    /// Nobody looks at the plan before it is run: what the user set aside
    /// stays where it is.
    pub watched: bool,
    /// Planned as one of the rules without being saved.
    pub candidate: Option<Candidate<'a>>,
    pub progress: Option<&'a ReadProgress>,
    pub stop: Option<&'a AtomicBool>,
    /// The clock of the plan, so a test does not depend on how long it runs.
    pub now: Option<SystemTime>,
}

/// For what the app does without a plan the user sees.
pub const WATCHED: PlanHow<'_> = PlanHow {
    watched: true,
    candidate: None,
    progress: None,
    stop: None,
    now: None,
};

/// The folder of a source as its files are spelled.
pub fn source_root(source: &SortSource) -> Result<PathBuf, ReadError> {
    canonical_path(&source.path).map_err(|err| read_error(&source.path, &err))
}

pub fn filter_of(source: &SortSource, root: &Path) -> Result<PathFilter, SortError> {
    let (include, exclude) = (&source.include, &source.exclude);
    Ok(PathFilter::new(
        root.to_path_buf(),
        include,
        exclude,
        false,
    )?)
}

/// Blocking. `progress` gets the number of files once the source is walked.
pub fn plan(
    access: &SortingAccess,
    request: &PlanRequest,
    progress: &ReadProgress,
    stop: Option<&AtomicBool>,
) -> Result<SortPlan, SortError> {
    let how = PlanHow {
        progress: Some(progress),
        stop,
        ..PlanHow::default()
    };
    plan_as(access, request, how).map(|(plan, _)| plan)
}

/// `plan`, with the id the candidate has in it when the source files into its
/// target.
pub fn plan_as(
    access: &SortingAccess,
    request: &PlanRequest,
    how: PlanHow<'_>,
) -> Result<(SortPlan, Option<RuleId>), SortError> {
    let _work = access.index_work.begin();
    let source = &request.source;
    let root = source_root(source).map_err(SortError::Source)?;
    let filter = filter_of(source, &root)?;
    let own_progress = ReadProgress::default();
    let progress = how.progress.unwrap_or(&own_progress);
    let mut files = files_of(access, &root, &request.files, progress).map_err(SortError::Source)?;
    files.retain(|file| filter.admits_file(&root.join(&file.relative)));
    progress.total.store(files.len(), Ordering::Relaxed);

    // The files of a target are filed already; they are not taken in as new
    // ones that wait for a place.
    let in_target = access.is_in_target(&root);
    let mode = if in_target {
        LocationMode::Archive
    } else {
        LocationMode::Inbox
    };
    let location = Location::new(&root, mode, true).map_err(|err| {
        let detail = format!("{}: {err}", root.display());
        SortError::Source(ReadError::Io(detail))
    })?;
    let moves = source.transfer == LocationTransfer::Move;
    let (decider, candidate) = Decider::new(
        access,
        (root.clone(), moves),
        &source.targets,
        how.candidate,
    )?;
    let now = how.now.unwrap_or_else(SystemTime::now);

    let outcomes = in_parallel(&files, access.load, |file| {
        if is_stopped(how.stop) {
            return Err(SortError::Stopped);
        }
        let path = root.join(&file.relative);
        let found = find(access, &location, &path, file.stamp, request.read, now)?;
        let (hash, document, (state, is_held)) = match found {
            Found::Nothing => {
                progress.done.fetch_add(1, Ordering::Relaxed);
                return Ok(None);
            }
            Found::NotRead(NotRead {
                hash,
                document,
                problem,
            }) => (hash, document, (RowState::NotRead(problem), false)),
            Found::Known(known) => {
                let set_aside = how
                    .watched
                    .then(|| set_aside(&decider, &known, in_target))
                    .flatten();
                let state = set_aside.map_or_else(
                    || state_of(&decider, &file.relative, &path, &known),
                    |state| (state, false),
                );
                (Some(known.hash), Some(known.document.id), state)
            }
        };
        let row = PlanRow {
            relative: file.relative.clone(),
            path,
            stamp: file.stamp,
            hash,
            document,
            state,
        };
        progress.stream_row(&row);
        progress.done.fetch_add(1, Ordering::Relaxed);
        Ok(Some((row, is_held)))
    });
    let mut rows: Vec<(PlanRow, bool)> = outcomes
        .into_iter()
        .filter_map(Result::transpose)
        .collect::<Result<_, _>>()?;
    drop_held_places(&decider, &mut rows);
    decider.settle_names(rows.iter_mut().map(|(row, _)| (&mut row.state, None)));
    let plan = SortPlan {
        waiting: access.waiting(&source.targets),
        rows: rows.into_iter().map(|(row, _)| row).collect(),
        root,
    };
    Ok((plan, candidate))
}

/// The files of the source with nothing filtered out but hidden ones, links
/// and what lies in a target below it.
pub fn files_of(
    access: &SortingAccess,
    root: &Path,
    files: &PlanFiles,
    progress: &ReadProgress,
) -> Result<Vec<Walked>, ReadError> {
    let omitted = access.targets_below(root);
    let PlanFiles::Listed(paths) = files else {
        return walk_sorted(root, &omitted, progress);
    };
    std::fs::read_dir(root).map_err(|err| read_error(root, &err))?;
    let mut found: Vec<Walked> = paths
        .iter()
        .filter_map(|path| listed(root, path))
        .filter(|file| {
            let path = root.join(&file.relative);
            !omitted.iter().any(|folder| path.starts_with(folder))
        })
        .collect();
    found.sort_by(|left, right| left.relative.cmp(&right.relative));
    found.dedup_by(|left, right| left.relative == right.relative);
    Ok(found)
}

/// A file named by its path; `None` for one that is gone, hidden, a link or
/// not below `root`.
fn listed(root: &Path, path: &Path) -> Option<Walked> {
    let spelled = if path.starts_with(root) {
        path.to_path_buf()
    } else {
        canonical_path(path.parent()?).ok()?.join(path.file_name()?)
    };
    let relative = spelled.strip_prefix(root).ok()?.to_path_buf();
    let is_hidden = relative.components().any(|part| match part {
        std::path::Component::Normal(name) => name.to_string_lossy().starts_with('.'),
        _ => true,
    });
    if is_hidden || has_symlink_ancestor_under(root, &spelled).unwrap_or(true) {
        return None;
    }
    let stamp = stamp_at(&spelled)?;
    Some(Walked { relative, stamp })
}

fn state_of(
    decider: &Decider,
    relative: &Path,
    path: &Path,
    known: &KnownFile,
) -> (RowState, bool) {
    let subject = Subject {
        relative,
        text: Some(&known.text),
        fields: &known.document.fields,
        origins: &known.origins,
        known_at: &known.known_at,
        mail: None,
    };
    decider.state(&subject, Some(path), known.hash)
}

/// What a watched source leaves alone, and why; `None` for a file to decide.
fn set_aside(decider: &Decider, known: &KnownFile, in_target: bool) -> Option<RowState> {
    if known.aside {
        return Some(RowState::SetAside);
    }
    if !known.copied_from_here || in_target {
        return None;
    }
    let copy = decider.targets.iter().find_map(|(target, _)| {
        let mut places = known.known_at.iter();
        let path = places.find(|place| place.starts_with(&target.path))?;
        Some(RowState::AlreadyThere {
            target: target.id.clone(),
            path: path.clone(),
        })
    });
    Some(copy.unwrap_or(RowState::SetAside))
}

/// A place held by a file counts as free only when that file moves away in
/// the same run.
fn drop_held_places(decider: &Decider, rows: &mut [(PlanRow, bool)]) {
    if !rows.iter().any(|(_, is_held)| *is_held) {
        return;
    }
    let move_of = |(row, is_held): &(PlanRow, bool)| {
        let RowState::Place(place) = &row.state else {
            return None;
        };
        row.path
            .starts_with(decider.target_path(&place.target)?)
            .then_some(ArchiveMove {
                from: row.path.clone(),
                to: decider.absolute(place)?,
                is_held: *is_held,
            })
    };
    let runs: HashSet<PathBuf> = order_moves(rows.iter().filter_map(move_of).collect())
        .into_iter()
        .map(|found| found.from)
        .collect();
    for (row, _) in rows
        .iter_mut()
        .filter(|(row, is_held)| *is_held && !runs.contains(&row.path))
    {
        if let RowState::Place(place) = row.state.clone() {
            let by = Taken::OnDisk;
            row.state = RowState::NameTaken { place, by };
        }
    }
}
