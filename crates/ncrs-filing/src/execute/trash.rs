//! Trash runs: files that "can go" because the same content lies elsewhere.
//! The journal keeps the trash's own key for each entry, so an undo puts back
//! exactly that entry.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use ncrs_fs::{RestoreError, Trash, TrashReach, TrashedItem};
use ncrs_index::{
    BatchId, BatchKind, ContentHash, Index, JournalItem, JournalState, NewJournalItem, Transfer,
};
use ncrs_intake::{has_symlink_ancestor_under, hash_path};

use super::{
    has_hash, is_below, is_not_found, leaves_its_location, remember_source_root, ExecuteError,
    ItemOutcome, SkipReason,
};

/// A file to put in the trash, and the file that makes it redundant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    pub path: PathBuf,
    pub expected_hash: ContentHash,
    /// Stays where it is; must hold the same content.
    pub keeper: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrashReport {
    pub trashed: usize,
    pub skipped: usize,
}

/// Whether what ncrs trashed can be listed and put back. Without that no
/// trash run is offered.
pub fn trash_can_restore(trash: &dyn Trash) -> bool {
    trash.reach() != TrashReach::FinderOnly
}

/// An item after its checks: what the journal records and whether it may go.
struct Planned {
    path: PathBuf,
    hash: ContentHash,
    check: Option<SkipReason>,
}

fn journal_entry(item: &Planned, state: JournalState, reason: Option<String>) -> NewJournalItem {
    NewJournalItem {
        from: item.path.clone(),
        to: item.path.clone(),
        hash: item.hash,
        document_id: None,
        duplicate: false,
        rule: None,
        state,
        reason,
    }
}

fn skip(
    index: &Index,
    batch: BatchId,
    item: &Planned,
    reason: SkipReason,
) -> Result<(), ExecuteError> {
    index.add_journal_item(
        batch,
        &journal_entry(item, JournalState::Skipped, Some(reason.text())),
    )?;
    Ok(())
}

/// A file or folder of the user's own to put in the trash, as it was shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnTrashItem {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// The checks of an own item without the content hash: `true` for a folder.
fn check_own(root: &Path, item: &OwnTrashItem) -> Result<bool, SkipReason> {
    if !is_below(root, &item.path) {
        return Err(SkipReason::OutsideLocation);
    }
    match has_symlink_ancestor_under(root, &item.path) {
        Ok(false) => {}
        Ok(true) => return Err(SkipReason::LeavesLocation),
        Err(err) => return Err(SkipReason::Failed(err.to_string())),
    }
    let meta = match std::fs::symlink_metadata(&item.path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(SkipReason::SourceMissing)
        }
        Err(err) => return Err(SkipReason::Failed(err.to_string())),
    };
    if meta.file_type().is_symlink() {
        return Err(SkipReason::LeavesLocation);
    }
    if meta.modified().ok() != item.modified {
        return Err(SkipReason::SourceChanged);
    }
    if meta.is_dir() {
        let never_stopped = AtomicBool::new(false);
        return match ncrs_fs::measure_folder(&item.path, &never_stopped) {
            Some(size) if size.bytes == item.size => Ok(true),
            Some(_) => Err(SkipReason::SourceChanged),
            None => Err(SkipReason::Cancelled),
        };
    }
    if meta.len() != item.size {
        return Err(SkipReason::SourceChanged);
    }
    Ok(false)
}

/// Why this own item must not be trashed, if there is a reason. A folder has
/// no content hash; its journal entry carries the all-zero hash, and its undo
/// trusts the key the trash gave.
fn refusal_own(root: &Path, item: &OwnTrashItem) -> Result<ContentHash, SkipReason> {
    if check_own(root, item)? {
        return Ok(ContentHash([0; 32]));
    }
    match hash_path(&item.path) {
        Ok(hash) => Ok(hash),
        Err(err) if is_not_found(&err) => Err(SkipReason::SourceMissing),
        Err(err) => Err(SkipReason::Failed(err.to_string())),
    }
}

/// Each own item with its checks done: only an item still as it was shown (size and
/// change time) has no `check`.
fn plan_own(root: &Path, items: &[OwnTrashItem]) -> Vec<Planned> {
    items
        .iter()
        .map(|item| match refusal_own(root, item) {
            Ok(hash) => Planned {
                path: item.path.clone(),
                hash,
                check: None,
            },
            Err(reason) => Planned {
                path: item.path.clone(),
                hash: ContentHash([0; 32]),
                check: Some(reason),
            },
        })
        .collect()
}

/// Why this item must not be trashed, if there is a reason.
fn refusal(root: &Path, item: &TrashItem) -> Option<SkipReason> {
    if !is_below(root, &item.path) {
        return Some(SkipReason::OutsideLocation);
    }
    match has_symlink_ancestor_under(root, &item.path) {
        Ok(false) => {}
        Ok(true) => return Some(SkipReason::LeavesLocation),
        Err(err) => return Some(SkipReason::Failed(err.to_string())),
    }
    match hash_path(&item.path) {
        Ok(hash) if hash == item.expected_hash => {}
        Ok(_) => return Some(SkipReason::SourceChanged),
        Err(err) if is_not_found(&err) => return Some(SkipReason::SourceMissing),
        Err(err) => return Some(SkipReason::Failed(err.to_string())),
    }
    (item.keeper == item.path || !has_hash(&item.keeper, item.expected_hash))
        .then(|| SkipReason::Failed("the file that makes it redundant is gone".to_owned()))
}

/// Puts the items in the trash, each only while it still holds the content it
/// was planned with and its keeper still holds it too. Journaled as a
/// `Hermes` batch of the trash kind.
pub fn trash_run(
    index: &Index,
    name: &str,
    root: &Path,
    items: &[TrashItem],
    trash: &dyn Trash,
) -> Result<TrashReport, ExecuteError> {
    let planned: Vec<Planned> = items
        .iter()
        .map(|item| Planned {
            path: item.path.clone(),
            hash: item.expected_hash,
            check: refusal(root, item),
        })
        .collect();
    run_planned(index, name, root, planned, trash)
}

/// What `trash_replaced` did: the batch it journaled, and why the file did not go.
#[derive(Debug)]
pub struct ReplacedTrash {
    pub batch: BatchId,
    pub refused: Option<SkipReason>,
}

/// Puts the file that a newer one takes the place of in the trash, journaled as a batch of its
/// own, so that the undo can put it back after the newer one is taken away.
pub fn trash_replaced(
    index: &Index,
    name: &str,
    root: &Path,
    path: &Path,
    trash: &dyn Trash,
) -> Result<ReplacedTrash, ExecuteError> {
    let (hash, check) = match refusal_replaced(root, path) {
        Ok(hash) => (hash, None),
        Err(reason) => (ContentHash([0; 32]), Some(reason)),
    };
    let planned = vec![Planned {
        path: path.to_path_buf(),
        hash,
        check,
    }];
    let run = run_planned_detailed(index, name, root, planned, trash)?;
    match run.error {
        Some(err) => Err(err),
        None => Ok(ReplacedTrash {
            batch: run.batch,
            refused: run.refused.into_iter().next(),
        }),
    }
}

fn refusal_replaced(root: &Path, path: &Path) -> Result<ContentHash, SkipReason> {
    if !is_below(root, path) {
        return Err(SkipReason::OutsideLocation);
    }
    match has_symlink_ancestor_under(root, path) {
        Ok(false) => {}
        Ok(true) => return Err(SkipReason::LeavesLocation),
        Err(err) => return Err(SkipReason::Failed(err.to_string())),
    }
    match hash_path(path) {
        Ok(hash) => Ok(hash),
        Err(err) if is_not_found(&err) => Err(SkipReason::SourceMissing),
        Err(err) => Err(SkipReason::Failed(err.to_string())),
    }
}

fn run_planned(
    index: &Index,
    name: &str,
    root: &Path,
    items: Vec<Planned>,
    trash: &dyn Trash,
) -> Result<TrashReport, ExecuteError> {
    let run = run_planned_detailed(index, name, root, items, trash)?;
    match run.error {
        Some(err) => Err(err),
        None => Ok(run.report),
    }
}

/// What a journaled run did: the counts, the paths that went, why the rest did not, and
/// the error that stopped it, if one did. What went stays true when the run stopped.
struct PlannedRun {
    report: TrashReport,
    gone: Vec<PathBuf>,
    refused: Vec<SkipReason>,
    batch: BatchId,
    error: Option<ExecuteError>,
}

fn run_planned_detailed(
    index: &Index,
    name: &str,
    root: &Path,
    items: Vec<Planned>,
    trash: &dyn Trash,
) -> Result<PlannedRun, ExecuteError> {
    let source = remember_source_root(root)?;
    let batch = index.begin_named_batch(BatchKind::Hermes, name, Transfer::Trash)?;
    index.set_batch_source_root(batch, &source)?;
    let mut run = PlannedRun {
        report: TrashReport::default(),
        gone: Vec::new(),
        refused: Vec::new(),
        batch,
        error: None,
    };
    let moved = move_planned(index, batch, items, trash, &mut run);
    let finished = index.finish_batch(batch).map_err(ExecuteError::from);
    run.error = moved.err().or(finished.err());
    Ok(run)
}

fn move_planned(
    index: &Index,
    batch: BatchId,
    items: Vec<Planned>,
    trash: &dyn Trash,
    run: &mut PlannedRun,
) -> Result<(), ExecuteError> {
    let mut trashed = Vec::new();
    for item in items {
        if let Some(reason) = item.check {
            skip(
                index,
                batch,
                &Planned {
                    check: None,
                    ..item
                },
                reason.clone(),
            )?;
            run.refused.push(reason);
            run.report.skipped += 1;
            continue;
        }
        let seq =
            index.add_journal_item(batch, &journal_entry(&item, JournalState::Pending, None))?;
        if let Err(err) = trash.trash(&item.path) {
            let reason = SkipReason::Failed(err);
            index.set_journal_state(batch, seq, JournalState::Skipped, Some(&reason.text()))?;
            run.refused.push(reason);
            run.report.skipped += 1;
            continue;
        }
        run.gone.push(item.path.clone());
        run.report.trashed += 1;
        index.set_journal_state(batch, seq, JournalState::Moved, None)?;
        trashed.push((seq, item.path));
    }
    if let Ok(listed) = trash.list() {
        for (seq, original) in trashed {
            if let Some(entry) = newest_listed(&listed, |entry| entry.original == original) {
                // A key that is not text cannot be journaled; the undo then
                // finds the entry by its old place.
                let _best_effort = index.set_journal_target(batch, seq, &PathBuf::from(&entry.key));
            }
        }
    }
    Ok(())
}

/// What a run of own items did: the paths that went to the trash, and why the others stayed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OwnTrashRun {
    pub gone: Vec<PathBuf>,
    pub refused: Vec<SkipReason>,
    /// The journal batch of the run, when there was an index: what undoes it.
    pub batch: Option<BatchId>,
    /// The journal failed after the items were handled; no item is counted for it.
    pub batch_error: Option<String>,
    /// `empty_after` was asked and the entries of this run are gone from the trash for good.
    pub purged: bool,
}

/// Puts your own files and folders in the trash, each only while it is still
/// as it was shown (size and change time), journaled when there
/// is an index, with the same checks (without the content hash) when there is
/// none. With `empty_after` only the entries this run created are deleted for
/// good: the ones that were not listed before it and come from a trashed place.
pub fn trash_own_items(
    index: Option<&Index>,
    name: &str,
    root: &Path,
    items: &[OwnTrashItem],
    trash: &dyn Trash,
    empty_after: bool,
) -> OwnTrashRun {
    let keys_before = (empty_after && trash.can_purge())
        .then(|| trash.list().ok())
        .flatten()
        .map(|listed| {
            listed
                .into_iter()
                .map(|entry| entry.key)
                .collect::<HashSet<_>>()
        });
    let mut run = match index {
        Some(journal) => journaled_own_run(journal, name, root, items, trash),
        None => unjournaled_own_run(root, items, trash),
    };
    if let Some(before) = keys_before {
        run.purged = purge_new_entries(trash, &before, &run.gone);
    }
    run
}

fn journaled_own_run(
    index: &Index,
    name: &str,
    root: &Path,
    items: &[OwnTrashItem],
    trash: &dyn Trash,
) -> OwnTrashRun {
    let planned = plan_own(root, items);
    match run_planned_detailed(index, name, root, planned, trash) {
        Ok(run) => {
            let mut refused = run.refused;
            let batch_error = run.error.map(|err| err.to_string());
            if let Some(err) = &batch_error {
                // What was not reached stays; what went is still reported. An error after
                // every item was handled counts no item.
                let unreached = items.len().saturating_sub(run.gone.len() + refused.len());
                refused.extend(vec![SkipReason::Failed(err.clone()); unreached]);
            }
            OwnTrashRun {
                gone: run.gone,
                refused,
                batch: Some(run.batch),
                batch_error,
                purged: false,
            }
        }
        Err(err) => OwnTrashRun {
            gone: Vec::new(),
            refused: vec![SkipReason::Failed(err.to_string()); items.len()],
            batch: None,
            batch_error: None,
            purged: false,
        },
    }
}

fn unjournaled_own_run(root: &Path, items: &[OwnTrashItem], trash: &dyn Trash) -> OwnTrashRun {
    let mut run = OwnTrashRun::default();
    for item in items {
        match check_own(root, item) {
            Err(reason) => run.refused.push(reason),
            Ok(_) => match trash.trash(&item.path) {
                Ok(()) => run.gone.push(item.path.clone()),
                Err(err) => run.refused.push(SkipReason::Failed(err)),
            },
        }
    }
    run
}

/// Puts back the newest trash entry of each place in `wanted`; the places that stayed empty.
pub fn restore_own_items(trash: &dyn Trash, wanted: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let listed = trash.list()?;
    let is_back = |original: &PathBuf| {
        newest_listed(&listed, |entry| entry.original == *original)
            .is_some_and(|entry| trash.restore(entry).is_ok())
    };
    Ok(wanted
        .iter()
        .filter(|original| !is_back(original))
        .cloned()
        .collect())
}

/// Whether the entries this run made, one for every file in `gone`, are out of the trash; a failure leaves them there, so the
/// caller keeps the undo.
fn purge_new_entries(trash: &dyn Trash, before: &HashSet<OsString>, gone: &[PathBuf]) -> bool {
    let Ok(listed) = trash.list() else {
        return false;
    };
    let created: Vec<TrashedItem> = listed
        .into_iter()
        .filter(|entry| !before.contains(&entry.key) && gone.contains(&entry.original))
        .collect();
    if created.is_empty() {
        // Trashed but not listed (another volume's trash): nothing was purged.
        return gone.is_empty();
    }
    // Entries of only some of the files cannot vouch for the rest, which may still lie there.
    let all_listed = gone
        .iter()
        .all(|path| created.iter().any(|entry| entry.original == *path));
    all_listed && trash.purge(&created).is_ok()
}

fn newest_listed(
    listed: &[TrashedItem],
    wanted: impl Fn(&TrashedItem) -> bool,
) -> Option<&TrashedItem> {
    // The list names the newest first, which wins a tie of the seconds.
    listed
        .iter()
        .rev()
        .filter(|entry| wanted(entry))
        .max_by_key(|entry| entry.deleted_at)
}

/// The file an entry holds, where the trash keeps it where an app can read it:
/// the path itself on macOS, the file beside the `.trashinfo` on Linux. The
/// Windows trash names no such place.
fn trashed_file_of(entry_key: &std::ffi::OsStr) -> Option<PathBuf> {
    let key_path = Path::new(entry_key);
    let held = if key_path
        .extension()
        .is_some_and(|extension| extension == "trashinfo")
    {
        key_path
            .parent()?
            .parent()?
            .join("files")
            .join(key_path.file_stem()?)
    } else {
        key_path.to_path_buf()
    };
    std::fs::symlink_metadata(&held)
        .is_ok_and(|meta| meta.is_file())
        .then_some(held)
}

/// An interrupted trash item is done when the file is gone from its place
/// (the key is then unknown), and never happened when it is still there.
pub fn settle_trash(
    index: &Index,
    batch: BatchId,
    item: &JournalItem,
) -> Result<ItemOutcome, ExecuteError> {
    if std::fs::symlink_metadata(&item.from).is_err() {
        index.set_journal_state(batch, item.seq, JournalState::Moved, None)?;
        return Ok(ItemOutcome::Moved);
    }
    let reason = SkipReason::Interrupted;
    index.set_journal_state(batch, item.seq, JournalState::Skipped, Some(&reason.text()))?;
    Ok(ItemOutcome::Skipped(reason))
}

/// Puts the entry back that the journal recorded. When the key is unknown
/// (`to` is still the old place) the newest entry from that place is taken.
pub fn undo_trash_item(
    item: &JournalItem,
    bin: Option<&dyn Trash>,
    roots: &[PathBuf],
) -> Option<SkipReason> {
    if let Some(reason) = leaves_its_location(roots, item) {
        return Some(reason);
    }
    let Some(trash) = bin else {
        return Some(SkipReason::Failed(
            "no trash to put it back from".to_owned(),
        ));
    };
    let listed = match trash.list() {
        Ok(listed) => listed,
        Err(err) => return Some(SkipReason::Failed(err)),
    };
    let key_known = item.to != item.from;
    let wanted = if key_known {
        listed.iter().find(|entry| entry.key == item.to.as_os_str())
    } else {
        newest_listed(&listed, |entry| entry.original == item.from)
    };
    let Some(found) = wanted else {
        return Some(SkipReason::SourceMissing);
    };
    // A file this run did not trash is never put back in its place. An entry
    // the trash keeps unreadable (Windows) is only trusted under the exact key
    // the journal recorded, never as the newest entry from that place.
    if found.original != item.from {
        return Some(SkipReason::SourceChanged);
    }
    let held_matches = match trashed_file_of(&found.key) {
        Some(held) => has_hash(&held, item.hash),
        None => key_known,
    };
    if !held_matches {
        return Some(SkipReason::SourceChanged);
    }
    match trash.restore(found) {
        Ok(()) => None,
        Err(RestoreError::Taken) => Some(SkipReason::TargetExists),
        Err(RestoreError::NotGranted) => Some(SkipReason::Failed("not granted".to_owned())),
        Err(RestoreError::Failed(reason)) => Some(SkipReason::Failed(reason)),
    }
}
