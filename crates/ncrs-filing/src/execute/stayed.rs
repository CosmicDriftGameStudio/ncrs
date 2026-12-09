//! What the user decides about a file an undo left where it is: put it back anyway, or leave it.

use super::*;

/// The reason the journal keeps for a file the user chose to leave where it is.
pub const KEPT_REASON: &str = "kept";

/// How a file that stayed goes back to its old place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutBack {
    /// At its old name; what lies there goes to the trash first.
    ReplaceExisting,
    /// Beside what lies there, as "Name (2).pdf".
    NextTo,
}

/// Why the file stayed, as the journal recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StayReason {
    /// Another file lies at the old place.
    Occupied,
    /// The user changed the file after it was filed.
    Changed,
    /// Gone, a link out of the folder, or another failure.
    Other,
}

impl StayReason {
    pub fn of_journal(reason: Option<&str>) -> Self {
        match reason {
            Some("target_exists") => Self::Occupied,
            Some("source_changed") => Self::Changed,
            _ => Self::Other,
        }
    }
}

/// An item an undo skipped and the user has not decided about yet.
pub fn is_undecided_stay(item: &JournalItem) -> bool {
    item.state == JournalState::UndoSkipped && item.reason.as_deref() != Some(KEPT_REASON)
}

/// Whether a file of the batch still waits: to go back, or for the user's decision.
fn none_waits(index: &Index, batch: BatchId) -> Result<bool, ExecuteError> {
    Ok(index
        .journal_items(batch)?
        .iter()
        .all(|item| item.state != JournalState::Moved && !is_undecided_stay(item)))
}

/// The batch counts as undone once no file of it is left to go back or to decide about.
pub(in crate::execute) fn mark_undone_when_none_waits(
    index: &Index,
    batch: BatchId,
) -> Result<(), ExecuteError> {
    if none_waits(index, batch)? {
        index.mark_batch_undone(batch)?;
    }
    Ok(())
}

/// "Name (2).pdf" beside `path`, the first of "(2)", "(3)", … that is free.
pub fn free_name_beside(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let mut number: u32 = 2;
    loop {
        let candidate = path.with_file_name(format!("{stem} ({number}){extension}"));
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
        number += 1;
    }
}

/// The user leaves the file where it is: the journal keeps that, so no later undo tries it again.
pub fn keep_stayed(index: &Index, batch: BatchId, item: &JournalItem) -> Result<(), ExecuteError> {
    index.set_journal_state(
        batch,
        item.seq,
        JournalState::UndoSkipped,
        Some(KEPT_REASON),
    )?;
    Ok(())
}

/// Puts a file that stayed back at its old place although it changed or the place is taken.
/// Returns why it could not, as text, when it could not; a file that was replaced is back then.
pub fn put_back_stayed(
    index: &Index,
    batch: BatchId,
    item: &JournalItem,
    how: PutBack,
    trash: &dyn ncrs_fs::Trash,
) -> Result<Option<String>, ExecuteError> {
    if !is_undecided_stay(item) {
        return Ok(Some("not waiting".to_owned()));
    }
    let mut roots = Vec::new();
    if let Some(found) = index.batch_info(batch)? {
        for recorded_root in [found.source_root, found.target_root].into_iter().flatten() {
            refuse_swapped_root(&recorded_root)?;
            roots.push(recorded_root.given);
        }
    }
    if let Some(reason) = leaves_its_location(&roots, item) {
        return Ok(Some(reason.text()));
    }
    if fs::symlink_metadata(&item.to).is_err() {
        return Ok(Some(SkipReason::SourceMissing.text()));
    }
    let mut replaced = None;
    let place = match how {
        PutBack::NextTo => free_name_beside(&item.from),
        PutBack::ReplaceExisting => {
            if fs::symlink_metadata(&item.from).is_ok() {
                let Some(root) = roots.iter().find(|root| item.from.starts_with(root)) else {
                    return Ok(Some(SkipReason::OutsideLocation.text()));
                };
                let name = index
                    .batch_info(batch)?
                    .and_then(|found| found.name)
                    .unwrap_or_default();
                let trashed = trash_replaced(index, &name, root, &item.from, trash)?;
                if let Some(reason) = trashed.refused {
                    return Ok(Some(reason.text()));
                }
                replaced = Some(trashed.batch);
            }
            item.from.clone()
        }
    };
    let moved = match place.parent().map(fs::create_dir_all) {
        Some(Err(err)) => Err(err.to_string()),
        _ => transfer_to(&item.to, &place, &Move, &mut Counting, OnConflict::Fail)
            .map_err(|err| err.to_string()),
    };
    if let Err(detail) = moved {
        // The file that was replaced goes back, so a failed put-back loses nothing.
        if let Some(trashed) = replaced {
            undo_with_trash(index, trashed, &roots, Some(trash), None)?;
        }
        return Ok(Some(detail));
    }
    if let Some(trashed) = replaced {
        // The undo of the run then takes the replaced file back out of the trash.
        let run = index
            .batch_info(batch)?
            .and_then(|found| found.run)
            .unwrap_or(batch);
        index.join_run(trashed, run)?;
    }
    repoint(index, item.document_id, item.duplicate, &item.to, &place)?;
    ask_again_about_filed_document(index, item)?;
    index.set_journal_state(batch, item.seq, JournalState::Undone, None)?;
    mark_undone_when_none_waits(index, batch)?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_name_counts_up_until_one_is_free() {
        let dir = tempfile::TempDir::new().unwrap();
        let taken = dir.path().join("Vertrag.pdf");
        fs::write(&taken, b"a").unwrap();
        assert_eq!(free_name_beside(&taken), dir.path().join("Vertrag (2).pdf"));
        fs::write(dir.path().join("Vertrag (2).pdf"), b"b").unwrap();
        assert_eq!(free_name_beside(&taken), dir.path().join("Vertrag (3).pdf"));
    }

    #[test]
    fn the_journal_reasons_name_why_a_file_stayed() {
        assert_eq!(
            StayReason::of_journal(Some("target_exists")),
            StayReason::Occupied
        );
        assert_eq!(
            StayReason::of_journal(Some("source_changed")),
            StayReason::Changed
        );
        assert_eq!(StayReason::of_journal(None), StayReason::Other);
    }
}
