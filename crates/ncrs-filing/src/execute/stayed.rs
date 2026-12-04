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
/// Returns why it could not, as text, when it could not; nothing is replaced then.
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
    let place = match how {
        PutBack::NextTo => free_name_beside(&item.from),
        PutBack::ReplaceExisting => {
            if fs::symlink_metadata(&item.from).is_ok() {
                if let Err(detail) = trash.trash(&item.from) {
                    return Ok(Some(detail));
                }
            }
            item.from.clone()
        }
    };
    if let Some(parent) = place.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            return Ok(Some(err.to_string()));
        }
    }
    if let Err(err) = transfer_to(&item.to, &place, &Move, &mut Counting, OnConflict::Fail) {
        return Ok(Some(err.to_string()));
    }
    repoint(index, item.document_id, item.duplicate, &item.to, &place)?;
    ask_again_about_filed_document(index, item)?;
    index.set_journal_state(batch, item.seq, JournalState::Undone, None)?;
    let none_waits = index
        .journal_items(batch)?
        .iter()
        .all(|listed| !matches!(listed.state, JournalState::Moved) && !is_undecided_stay(listed));
    if none_waits {
        index.mark_batch_undone(batch)?;
    }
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
