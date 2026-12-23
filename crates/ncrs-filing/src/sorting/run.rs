//! Carries out a plan. Everything is checked again file by file, and the index
//! is free between two files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ncrs_fs::archive::is_device_name;
use ncrs_fs::transfer::Progress;
use ncrs_index::{BatchId, ContentHash, DocumentId, Index, RuleId, TargetId, Transfer};
use ncrs_intake::{
    has_lost_ending, hash_path, is_plain_literal, stays_below, LocationTransfer, SortSource,
};

use super::access::SortingAccess;
use super::decider::places_of;
use super::error::SortError;
use super::plan_run::{source_root, RowPlace, RowState};
use super::read_unknown::stamp_at;
use super::ready::WaitReason;
use super::run_log::{RunLog, RunStart};
use crate::chat_work::remove_emptied_folders;
use crate::execute::{is_respelling, ExecutionItem, SkipReason};
use crate::rules_work::{order_moves, ArchiveMove};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    /// What the history calls the run.
    pub name: String,
    pub source: SortSource,
    pub entries: Vec<RunEntry>,
    pub transfer: LocationTransfer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEntry {
    pub path: PathBuf,
    /// What the file must still hold.
    pub hash: ContentHash,
    pub document: Option<DocumentId>,
    /// Below the folder of each target, with the file name. More than one
    /// place copies: the file itself then stays where it is.
    pub places: Vec<RunPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlace {
    pub target: TargetId,
    pub relative: PathBuf,
    /// The rule that filed it there; none for a place the user chose.
    pub rule: Option<RuleId>,
}

impl RunPlace {
    /// A place as it is to be filed, for a file the plan has in `state`. It
    /// stays the rule's as long as target and folder are those the rule named;
    /// only the file name may differ.
    pub fn chosen(target: TargetId, relative: PathBuf, state: &RowState) -> Self {
        let offered = match state {
            RowState::NameTaken { place, .. } => std::slice::from_ref(place),
            _ => places_of(state),
        };
        let mut same_target = offered.iter().filter(|place| place.target == target);
        let rule = same_target
            .clone()
            .find(|place| place.relative == relative)
            .or_else(|| same_target.find(|place| place.relative.parent() == relative.parent()))
            .map(|place| place.rule);
        Self {
            target,
            relative,
            rule,
        }
    }
}

impl From<&RowPlace> for RunPlace {
    fn from(place: &RowPlace) -> Self {
        Self {
            target: place.target.clone(),
            relative: place.relative.clone(),
            rule: Some(place.rule),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SortReport {
    /// Any batch of the run, for `SortingAccess::undo`; `None` when nothing
    /// was begun.
    pub run: Option<BatchId>,
    pub entries: Vec<EntryReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryReport {
    pub path: PathBuf,
    /// One per place, in the order asked for.
    pub places: Vec<PlaceReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceReport {
    pub target: TargetId,
    pub relative: PathBuf,
    pub outcome: PlaceOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceOutcome {
    Done,
    Skipped(SkipReason),
    Waiting(WaitReason),
    /// Not a target of the source, or a path that leaves it or is no name on
    /// every system.
    BadPlace,
}

impl EntryReport {
    pub fn is_done(&self) -> bool {
        !self.places.is_empty()
            && self
                .places
                .iter()
                .all(|place| place.outcome == PlaceOutcome::Done)
    }
}

impl SortReport {
    /// The files that reached every place they were to go to.
    pub fn done(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_done()).count()
    }
}

pub fn run<P: Progress>(
    access: &SortingAccess,
    request: &RunRequest,
    progress: &mut P,
) -> Result<SortReport, SortError> {
    run_as(access, request, RunStart::Plan, progress)
}

pub(in crate::sorting) fn run_as<P: Progress>(
    access: &SortingAccess,
    request: &RunRequest,
    start: RunStart,
    progress: &mut P,
) -> Result<SortReport, SortError> {
    let _work = access.index_work.begin();
    let root = source_root(&request.source).map_err(SortError::Source)?;
    let mut log = RunLog::new(access, &request.name, start, &request.source.targets)?;
    let nested = access.targets_below(&root);
    let mut reports = log.each(
        in_order(access, request, &root).into_iter(),
        progress,
        |(at, entry)| {
            let cancelled = PlaceOutcome::Skipped(SkipReason::Cancelled);
            (*at, refused(entry, &cancelled))
        },
        |run_log, (at, entry)| {
            // No file comes out of a target below the source.
            let is_outside = !entry.path.strip_prefix(&root).is_ok_and(stays_below)
                || nested.iter().any(|folder| entry.path.starts_with(folder));
            let unusable = if is_outside {
                Some(SkipReason::OutsideLocation)
            } else {
                changed_since_the_plan(entry)
            };
            let report = match unusable {
                Some(reason) => refused(entry, &PlaceOutcome::Skipped(reason)),
                None => file_entry(run_log, &root, entry, transfer_of(request, entry))?,
            };
            Ok((*at, report))
        },
    )?;
    let moved_from = reports.iter().filter_map(|(at, report)| {
        let entry = request.entries.get(*at)?;
        let is_moved = report.is_done() && transfer_of(request, entry) == Transfer::Move;
        is_moved.then_some(entry.path.as_path())
    });
    remove_emptied_folders(&root, moved_from);
    reports.sort_by_key(|(at, _)| *at);
    Ok(SortReport {
        run: log.run(),
        entries: reports.into_iter().map(|(_, report)| report).collect(),
    })
}

fn transfer_of(request: &RunRequest, entry: &RunEntry) -> Transfer {
    if entry.places.len() > 1 || request.transfer == LocationTransfer::Copy {
        Transfer::Copy
    } else {
        Transfer::Move
    }
}

/// Files that make room for another one go first. What no order can free runs
/// last and is skipped for its taken place.
fn in_order<'r>(
    access: &SortingAccess,
    request: &'r RunRequest,
    root: &Path,
) -> Vec<(usize, &'r RunEntry)> {
    let moves = request.entries.iter().filter_map(|entry| {
        let [place] = entry.places.as_slice() else {
            return None;
        };
        let folder = access.target(&place.target)?.path;
        let is_rename = transfer_of(request, entry) == Transfer::Move
            && root.starts_with(&folder)
            && entry.path.starts_with(&folder);
        is_rename.then(|| ArchiveMove {
            from: entry.path.clone(),
            to: folder.join(&place.relative),
            is_held: false,
        })
    });
    let ordered = order_moves(moves.collect()).into_iter().enumerate();
    let steps: HashMap<PathBuf, usize> = ordered.map(|(step, found)| (found.from, step)).collect();
    let mut entries: Vec<_> = request.entries.iter().enumerate().collect();
    entries.sort_by_key(|(_, entry)| steps.get(&entry.path).copied().unwrap_or(usize::MAX));
    entries
}

/// Hashed before anything is opened, so a changed file begins no run; the move
/// itself compares the content again.
fn changed_since_the_plan(entry: &RunEntry) -> Option<SkipReason> {
    match hash_path(&entry.path) {
        Ok(hash) if hash == entry.hash => None,
        Ok(_) => Some(SkipReason::SourceChanged),
        Err(_) if !entry.path.exists() => Some(SkipReason::SourceMissing),
        Err(err) => Some(SkipReason::Failed(err.to_string())),
    }
}

fn file_entry(
    log: &mut RunLog<'_>,
    root: &Path,
    entry: &RunEntry,
    transfer: Transfer,
) -> Result<EntryReport, SortError> {
    let known = log.access().with_index(|index| known(index, entry))?;
    let mut places = Vec::with_capacity(entry.places.len());
    for place in &entry.places {
        let outcome = match log.target_of(place) {
            Err(problem) => problem,
            Ok(target) => {
                let to = target.path.join(&place.relative);
                if std::fs::symlink_metadata(&to).is_ok() && !is_respelling(&entry.path, &to) {
                    PlaceOutcome::Skipped(SkipReason::TargetExists)
                } else {
                    let item = ExecutionItem {
                        from: entry.path.clone(),
                        to,
                        expected_hash: entry.hash,
                        document_id: known.map(|(document, _)| document),
                        duplicate: known.is_some_and(|(_, is_duplicate)| is_duplicate),
                        rule: place.rule,
                    };
                    log.file(root, &target, transfer, &item, false)?
                }
            }
        };
        places.push(report_of(place, outcome));
    }
    let report = EntryReport {
        path: entry.path.clone(),
        places,
    };
    if let (Some((document, false)), true) = (known, report.is_done()) {
        log.access()
            .with_index(|index| close_question(index, document))?;
    }
    Ok(report)
}

/// The document of the file, and whether the file is a copy of one that lies
/// elsewhere. One whose own file is gone lies here now.
fn known(index: &Index, entry: &RunEntry) -> Result<Option<(DocumentId, bool)>, SortError> {
    let given = match entry.document {
        Some(id) => index.document(id)?,
        None => None,
    };
    let matching = match given {
        Some(found) if found.hash == entry.hash => Some(found),
        _ => index.document_by_hash(&entry.hash)?,
    };
    let Some(document) = matching else {
        return Ok(None);
    };
    let mut is_duplicate = document.path != entry.path;
    if is_duplicate && !document.path.exists() {
        if let Some(stamp) = stamp_at(&entry.path) {
            index.set_document_path(document.id, &entry.path, stamp)?;
            is_duplicate = false;
        }
    }
    Ok(Some((document.id, is_duplicate)))
}

fn report_of(place: &RunPlace, outcome: PlaceOutcome) -> PlaceReport {
    PlaceReport {
        target: place.target.clone(),
        relative: place.relative.clone(),
        outcome,
    }
}

fn refused(entry: &RunEntry, outcome: &PlaceOutcome) -> EntryReport {
    let places = entry.places.iter();
    EntryReport {
        path: entry.path.clone(),
        places: places
            .map(|place| report_of(place, outcome.clone()))
            .collect(),
    }
}

pub fn close_question(index: &Index, document: DocumentId) -> Result<(), SortError> {
    if let Some(question) = index.open_review_of(document)? {
        index.resolve_review(question.id)?;
    }
    Ok(())
}

/// The most bytes a file system takes in one name.
const NAME_LIMIT: usize = 255;

/// A place below the target with names every system can hold, as a place may
/// be typed by hand.
pub(in crate::sorting) fn is_usable(relative: &Path) -> bool {
    stays_below(relative)
        && relative.components().all(|part| {
            part.as_os_str().to_str().is_some_and(|name| {
                is_plain_literal(name)
                    && name.len() <= NAME_LIMIT
                    && !has_lost_ending(name)
                    && !is_device_name(name)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_typed_by_hand_stays_below_the_target_and_is_a_name_everywhere() {
        assert!(is_usable(Path::new("Acme/2025/Invoice 1.pdf")));
        let long = format!("{}.pdf", "a".repeat(NAME_LIMIT));
        for bad in [
            "",
            "../x.pdf",
            "/x.pdf",
            "a/../x.pdf",
            "CON.pdf",
            "a:b.pdf",
            &long,
        ] {
            assert!(!is_usable(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn a_folder_that_ends_in_a_dot_is_usable_where_a_pattern_may_name_one() {
        let may_be_named = ncrs_intake::pattern_is_valid("Company Inc./{year}");
        assert_eq!(is_usable(Path::new("Company Inc./2025.pdf")), may_be_named);
        assert_eq!(
            is_usable(Path::new("Company Inc./2025.pdf")),
            !cfg!(windows)
        );
    }
}
