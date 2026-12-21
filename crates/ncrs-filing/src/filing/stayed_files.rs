//! The decisions about files an undo left where they are: leave one, leave all, or put one back
//! although it changed or its old place is taken.

use std::path::{Path, PathBuf};

use ncrs_core::INDEX_NOT_OPEN;
use ncrs_index::{BatchId, Index, JournalItem};

use super::work::lock;
use crate::execute::{is_undecided_stay, keep_stayed, put_back_stayed, PutBack};
use crate::sorting::SortingAccess;

/// What the user decided about one file that stayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StayDecision {
    /// "So lassen": it stays, and the page counts it as settled.
    Keep,
    /// "Trotzdem zurücklegen": it goes back to its old place, the way `PutBack` says.
    PutBack(PutBack),
}

/// The batches of a run with the items an undo left and the user has not settled.
fn undecided_items(index: &Index, run: BatchId) -> Result<Vec<(BatchId, JournalItem)>, String> {
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let mut batches = index.batches_of_run(run).map_err(failed)?;
    if batches.is_empty() {
        batches.push(run);
    }
    let mut found = Vec::new();
    for batch in batches {
        for item in index.journal_items(batch).map_err(failed)? {
            if is_undecided_stay(&item) {
                found.push((batch, item));
            }
        }
    }
    Ok(found)
}

/// Settles one file of a run. `Ok(Some(reason))` says why a file could not go back; it stays
/// undecided then.
pub fn decide_stayed(
    access: &SortingAccess,
    run: BatchId,
    path: &Path,
    decision: StayDecision,
) -> Result<Option<String>, String> {
    let _work = access.index_work.begin();
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let (batch, item) = undecided_items(index, run)?
        .into_iter()
        .find(|(_, item)| item.to == path)
        .ok_or_else(|| "this file is not waiting for a decision".to_owned())?;
    match decision {
        StayDecision::Keep => keep_stayed(index, batch, &item)
            .map(|()| None)
            .map_err(|err| err.to_string()),
        StayDecision::PutBack(how) => {
            put_back_stayed(index, batch, &item, how, access.trash.as_ref())
                .map_err(|err| err.to_string())
        }
    }
}

/// "Alle so lassen": every file of the run that stayed is settled. Returns them.
pub fn keep_all_stayed(access: &SortingAccess, run: BatchId) -> Result<Vec<PathBuf>, String> {
    let _work = access.index_work.begin();
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let mut kept = Vec::new();
    for (batch, item) in undecided_items(index, run)? {
        keep_stayed(index, batch, &item).map_err(|err| err.to_string())?;
        kept.push(item.to);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use ncrs_index::{BatchKind, ContentHash, JournalState, NewJournalItem, Transfer};
    use tempfile::TempDir;

    use super::*;
    use crate::execute::KEPT_REASON;

    fn index_with_stayed_file(dir: &TempDir) -> (Index, BatchId, PathBuf, PathBuf) {
        let index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        let from = dir.path().join("Downloads/Vertrag.pdf");
        let to = dir.path().join("Documents/Vertrag.pdf");
        std::fs::create_dir_all(from.parent().unwrap()).unwrap();
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(&to, b"filed").unwrap();
        let batch = index
            .begin_named_batch(BatchKind::Hermes, "test", Transfer::Move)
            .unwrap();
        index
            .set_batch_source_root(
                batch,
                &ncrs_index::SourceRoot {
                    given: dir.path().to_path_buf(),
                    resolved: ncrs_intake::canonical_path(dir.path()).unwrap(),
                },
            )
            .unwrap();
        let seq = index
            .add_journal_item(
                batch,
                &NewJournalItem {
                    from: from.clone(),
                    to: to.clone(),
                    hash: ContentHash([1; 32]),
                    document_id: None,
                    duplicate: false,
                    rule: None,
                    state: JournalState::Pending,
                    reason: None,
                },
            )
            .unwrap();
        index
            .set_journal_state(batch, seq, JournalState::UndoSkipped, Some("target_exists"))
            .unwrap();
        index.finish_batch(batch).unwrap();
        (index, batch, from, to)
    }

    #[test]
    fn a_kept_file_is_settled_and_no_longer_waits() {
        let dir = TempDir::new().unwrap();
        let (index, batch, _from, to) = index_with_stayed_file(&dir);
        let (_, item) = undecided_items(&index, batch).unwrap().remove(0);
        keep_stayed(&index, batch, &item).unwrap();
        assert!(undecided_items(&index, batch).unwrap().is_empty());
        let kept = index.journal_items(batch).unwrap().remove(0);
        assert_eq!(kept.reason.as_deref(), Some(KEPT_REASON));
        assert!(to.exists());
    }

    fn bin(dir: &TempDir) -> ncrs_fs::JournaledTrash<ncrs_fs::FolderBackend> {
        let folder = dir.path().join("bin");
        std::fs::create_dir_all(&folder).unwrap();
        ncrs_fs::JournaledTrash::new(
            dir.path().join("trash.toml"),
            ncrs_fs::FolderBackend(folder),
        )
    }

    #[test]
    fn put_back_replacing_sends_the_file_at_the_old_place_to_the_trash() {
        let dir = TempDir::new().unwrap();
        let (index, batch, from, to) = index_with_stayed_file(&dir);
        std::fs::write(&from, b"newer").unwrap();
        let trash = bin(&dir);
        let (_, item) = undecided_items(&index, batch).unwrap().remove(0);
        let outcome =
            put_back_stayed(&index, batch, &item, PutBack::ReplaceExisting, &trash).unwrap();
        assert_eq!(outcome, None);
        assert_eq!(std::fs::read(&from).unwrap(), b"filed");
        assert!(!to.exists());
        assert_eq!(
            std::fs::read_dir(dir.path().join("bin")).unwrap().count(),
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_put_back_that_fails_after_the_replacement_brings_the_replaced_file_back() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = TempDir::new().unwrap();
        let (index, batch, from, to) = index_with_stayed_file(&dir);
        std::fs::write(&from, b"newer").unwrap();
        let trash = bin(&dir);
        let (_, item) = undecided_items(&index, batch).unwrap().remove(0);
        let documents = to.parent().unwrap();
        std::fs::set_permissions(documents, std::fs::Permissions::from_mode(0o555)).unwrap();

        let outcome =
            put_back_stayed(&index, batch, &item, PutBack::ReplaceExisting, &trash).unwrap();

        std::fs::set_permissions(documents, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            outcome.is_some(),
            "the move out of a read-only folder fails"
        );
        assert_eq!(std::fs::read(&from).unwrap(), b"newer");
        assert_eq!(std::fs::read(&to).unwrap(), b"filed");
        assert_eq!(
            std::fs::read_dir(dir.path().join("bin")).unwrap().count(),
            0
        );
    }

    #[test]
    fn the_file_a_put_back_replaces_is_journaled_in_the_run() {
        let dir = TempDir::new().unwrap();
        let (index, batch, from, _to) = index_with_stayed_file(&dir);
        std::fs::write(&from, b"newer").unwrap();
        let trash = bin(&dir);
        let (_, item) = undecided_items(&index, batch).unwrap().remove(0);

        put_back_stayed(&index, batch, &item, PutBack::ReplaceExisting, &trash).unwrap();

        let trashed: Vec<_> = index
            .batches_of_run(batch)
            .unwrap()
            .into_iter()
            .filter(|part| index.batch_transfer(*part).unwrap() == Some(Transfer::Trash))
            .collect();
        assert_eq!(trashed.len(), 1);
        let items = index.journal_items(trashed[0]).unwrap();
        assert_eq!(
            items.iter().map(|moved| &moved.from).collect::<Vec<_>>(),
            [&from]
        );
    }

    #[test]
    fn put_back_beside_keeps_both_files() {
        let dir = TempDir::new().unwrap();
        let (index, batch, from, to) = index_with_stayed_file(&dir);
        std::fs::write(&from, b"newer").unwrap();
        let trash = bin(&dir);
        let (_, item) = undecided_items(&index, batch).unwrap().remove(0);
        let outcome = put_back_stayed(&index, batch, &item, PutBack::NextTo, &trash).unwrap();
        assert_eq!(outcome, None);
        assert_eq!(std::fs::read(&from).unwrap(), b"newer");
        assert_eq!(
            std::fs::read(dir.path().join("Downloads/Vertrag (2).pdf")).unwrap(),
            b"filed"
        );
        assert!(!to.exists());
        assert!(undecided_items(&index, batch).unwrap().is_empty());
    }
}
