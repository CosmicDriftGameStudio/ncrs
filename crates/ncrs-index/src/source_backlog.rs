use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{params, OptionalExtension as _};

use crate::error::IndexError;
use crate::index::Index;
use crate::journal::{BatchKind, Transfer};
use crate::model::FileStamp;

fn utf8(path: &Path) -> Result<&str, IndexError> {
    path.to_str()
        .ok_or_else(|| IndexError::NonUtf8Path(path.to_path_buf()))
}

impl Index {
    /// Replaces what `source` already held when it was switched to watching,
    /// and whether its folder was on a volume of its own then.
    pub fn set_source_backlog(
        &mut self,
        source: &Path,
        files: &[(PathBuf, FileStamp)],
        own_volume: Option<bool>,
    ) -> Result<(), IndexError> {
        let source_column = utf8(source)?;
        let tx = self.conn_mut().transaction()?;
        tx.execute(
            "DELETE FROM source_backlog WHERE source = ?1",
            [source_column],
        )?;
        let mut insert = tx.prepare(
            "INSERT OR REPLACE INTO source_backlog (source, path, file_size, file_mtime)
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (path, stamp) in files {
            insert.execute(params![
                source_column,
                utf8(path)?,
                stamp.size_column(),
                stamp.mtime_nanos()
            ])?;
        }
        drop(insert);
        tx.execute(
            "INSERT OR REPLACE INTO source_watch (source, own_volume) VALUES (?1, ?2)",
            params![source_column, own_volume],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Whether the files of `source` were taken stock of, even if there were none.
    pub fn has_source_backlog(&self, source: &Path) -> Result<bool, IndexError> {
        let found = self.connection().query_row(
            "SELECT EXISTS (SELECT 1 FROM source_watch WHERE source = ?1)",
            [utf8(source)?],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    /// Whether the folder of `source` was on a volume of its own when its
    /// files were taken stock of; `None` when that is not known.
    pub fn source_backlog_volume(&self, source: &Path) -> Result<Option<bool>, IndexError> {
        let found = self
            .connection()
            .query_row(
                "SELECT own_volume FROM source_watch WHERE source = ?1",
                [utf8(source)?],
                |row| row.get::<_, Option<bool>>(0),
            )
            .optional()?;
        Ok(found.flatten())
    }

    /// Whether the file counts as one `source` held before watching: touched
    /// at its path or renamed, with its size as it was. Another size is new.
    /// What was recorded from `came_after` to `until` came after the run the
    /// user confirmed, so it is new, also when the stock was taken before that
    /// was decided. Decided on the recorded time, because a file that is
    /// touched later keeps the time it had when it was taken stock of. A time
    /// in the future says nothing about the arrival, so the stock decides.
    /// The stock itself is left as it is: a later run can decide otherwise.
    pub fn is_backlog(
        &self,
        source: &Path,
        path: &Path,
        stamp: FileStamp,
        came_after: Option<(SystemTime, SystemTime)>,
    ) -> Result<bool, IndexError> {
        let nanos = |mtime| FileStamp { size: 0, mtime }.mtime_nanos();
        let (since, until) = match came_after {
            Some((since, until)) => (Some(nanos(since)), Some(nanos(until))),
            None => (None, None),
        };
        let found = self.connection().query_row(
            "SELECT EXISTS (SELECT 1 FROM source_backlog
                 WHERE source = ?1 AND file_size = ?3 AND (path = ?2 OR file_mtime = ?4)
                     AND NOT (?5 IS NOT NULL AND file_mtime >= ?5 AND file_mtime <= ?6))",
            params![
                utf8(source)?,
                utf8(path)?,
                stamp.size_column(),
                stamp.mtime_nanos(),
                since,
                until
            ],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    /// When the last run the user confirmed in a plan of this folder started
    /// (Unix seconds). One that was taken back counts: the user saw its files.
    /// A run opens a batch per target and transfer, each when its first file
    /// needs it, so a run starts with its earliest batch.
    /// The watcher's own runs do not: what they left may still be waiting to
    /// be read. An answer to a single question does not count either.
    pub fn last_confirmed_run_from(
        &self,
        source: &Path,
        resolved: &Path,
    ) -> Result<Option<i64>, IndexError> {
        let started_at = self.connection().query_row(
            "SELECT MAX(run_started_at) FROM (
                 SELECT MIN(started_at) AS run_started_at FROM execution_batch
                 WHERE kind = ?1 AND transfer <> ?2 AND answers_question = 0
                     AND (source_root = ?3 OR source_resolved = ?4)
                 GROUP BY COALESCE(run_id, id))",
            params![
                BatchKind::Hermes.as_str(),
                Transfer::Trash.as_str(),
                utf8(source)?,
                utf8(resolved)?
            ],
            |row| row.get(0),
        )?;
        Ok(started_at)
    }

    pub fn forget_backlog(&self, source: &Path) -> Result<(), IndexError> {
        let source_column = utf8(source)?;
        let tx = self.connection().unchecked_transaction()?;
        tx.execute(
            "DELETE FROM source_backlog WHERE source = ?1",
            [source_column],
        )?;
        tx.execute(
            "DELETE FROM source_watch WHERE source = ?1",
            [source_column],
        )?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::model::BatchId;
    use crate::test_support::encrypted_index;

    fn stamp(size: u64, seconds: u64) -> FileStamp {
        FileStamp {
            size,
            mtime: UNIX_EPOCH + Duration::from_secs(seconds),
        }
    }

    #[test]
    fn a_backlog_file_with_another_size_or_in_another_source_is_new() {
        let (_dir, mut index) = encrypted_index();
        let source = Path::new("inbox");
        let file = PathBuf::from("inbox/a.pdf");
        index
            .set_source_backlog(source, &[(file.clone(), stamp(10, 100))], None)
            .unwrap();

        assert!(index
            .is_backlog(source, &file, stamp(10, 100), None)
            .unwrap());
        assert!(!index
            .is_backlog(source, &file, stamp(11, 100), None)
            .unwrap());
        assert!(!index
            .is_backlog(Path::new("other"), &file, stamp(10, 100), None)
            .unwrap());
    }

    #[test]
    fn a_backlog_file_that_was_touched_or_renamed_is_still_backlog() {
        let (_dir, mut index) = encrypted_index();
        let source = Path::new("inbox");
        let file = PathBuf::from("inbox/a.pdf");
        index
            .set_source_backlog(source, &[(file.clone(), stamp(10, 100))], None)
            .unwrap();

        assert!(index
            .is_backlog(source, &file, stamp(10, 101), None)
            .unwrap());
        let in_a_renamed_folder = Path::new("inbox/old/b.pdf");
        assert!(index
            .is_backlog(source, in_a_renamed_folder, stamp(10, 100), None)
            .unwrap());
        assert!(!index
            .is_backlog(source, in_a_renamed_folder, stamp(10, 101), None)
            .unwrap());
        assert!(!index
            .is_backlog(source, in_a_renamed_folder, stamp(11, 100), None)
            .unwrap());
    }

    #[test]
    fn a_run_starts_with_its_first_batch_not_with_its_last() {
        let (_dir, index) = encrypted_index();
        let source = Path::new("inbox");
        let start_of = |batch: BatchId, seconds: i64| {
            index
                .connection()
                .execute(
                    "UPDATE execution_batch SET started_at = ?2, source_root = 'inbox' WHERE id = ?1",
                    [batch.get(), seconds],
                )
                .unwrap();
        };
        let new_batch = || {
            index
                .begin_named_batch(BatchKind::Hermes, "run", Transfer::Move)
                .unwrap()
        };
        let (first, second) = (new_batch(), new_batch());
        index.join_run(first, first).unwrap();
        index.join_run(second, first).unwrap();
        start_of(first, 100);
        start_of(second, 500);

        assert_eq!(
            index.last_confirmed_run_from(source, source).unwrap(),
            Some(100)
        );

        let next_run = new_batch();
        index.join_run(next_run, next_run).unwrap();
        start_of(next_run, 300);
        assert_eq!(
            index.last_confirmed_run_from(source, source).unwrap(),
            Some(300)
        );
    }

    #[test]
    fn an_answer_does_not_move_the_last_confirmed_run() {
        let (_dir, index) = encrypted_index();
        let source = Path::new("inbox");
        let run_at = |seconds: i64| {
            let batch = index
                .begin_named_batch(BatchKind::Hermes, "run", Transfer::Move)
                .unwrap();
            index.join_run(batch, batch).unwrap();
            index
                .connection()
                .execute(
                    "UPDATE execution_batch SET started_at = ?2, source_root = 'inbox' WHERE id = ?1",
                    [batch.get(), seconds],
                )
                .unwrap();
            batch
        };
        run_at(100);
        index.mark_as_answer(run_at(300)).unwrap();
        assert_eq!(
            index.last_confirmed_run_from(source, source).unwrap(),
            Some(100)
        );

        run_at(500);
        assert_eq!(
            index.last_confirmed_run_from(source, source).unwrap(),
            Some(500)
        );
    }

    #[test]
    fn files_recorded_from_the_last_run_on_are_new_and_the_stock_stays() {
        let (_dir, mut index) = encrypted_index();
        let source = Path::new("inbox");
        let [early, since, late, future] =
            ["a", "b", "c", "d"].map(|name| PathBuf::from(format!("inbox/{name}")));
        index
            .set_source_backlog(
                source,
                &[
                    (early.clone(), stamp(1, 99)),
                    (since.clone(), stamp(1, 100)),
                    (late.clone(), stamp(1, 150)),
                    (future.clone(), stamp(1, 900)),
                ],
                None,
            )
            .unwrap();
        let after = Some((
            UNIX_EPOCH + Duration::from_secs(100),
            UNIX_EPOCH + Duration::from_secs(200),
        ));

        assert!(index
            .is_backlog(source, &early, stamp(1, 99), after)
            .unwrap());
        assert!(!index
            .is_backlog(source, &since, stamp(1, 100), after)
            .unwrap());
        assert!(!index
            .is_backlog(source, &late, stamp(1, 150), after)
            .unwrap());
        assert!(index
            .is_backlog(source, &future, stamp(1, 900), after)
            .unwrap());

        // A later run that is after all of them leaves them in the stock.
        let later = Some((
            UNIX_EPOCH + Duration::from_secs(300),
            UNIX_EPOCH + Duration::from_secs(400),
        ));
        assert!(index
            .is_backlog(source, &late, stamp(1, 150), later)
            .unwrap());
        assert!(index
            .is_backlog(source, &late, stamp(1, 150), None)
            .unwrap());
    }

    #[test]
    fn setting_replaces_and_forgetting_removes_per_source() {
        let (_dir, mut index) = encrypted_index();
        let (inbox, other) = (Path::new("inbox"), Path::new("other"));
        let (a, b) = (PathBuf::from("inbox/a.pdf"), PathBuf::from("inbox/b.pdf"));
        index
            .set_source_backlog(
                inbox,
                &[(a.clone(), stamp(1, 1)), (b.clone(), stamp(2, 2))],
                Some(false),
            )
            .unwrap();
        index
            .set_source_backlog(other, &[(a.clone(), stamp(1, 1))], None)
            .unwrap();

        index
            .set_source_backlog(inbox, &[(a.clone(), stamp(1, 1))], Some(true))
            .unwrap();
        assert_eq!(index.source_backlog_volume(inbox).unwrap(), Some(true));
        assert_eq!(index.source_backlog_volume(other).unwrap(), None);
        assert!(!index.is_backlog(inbox, &b, stamp(2, 2), None).unwrap());
        assert!(index.is_backlog(inbox, &a, stamp(1, 1), None).unwrap());

        index.forget_backlog(inbox).unwrap();
        assert!(!index.is_backlog(inbox, &a, stamp(1, 1), None).unwrap());
        assert!(index.is_backlog(other, &a, stamp(1, 1), None).unwrap());
        assert!(!index.has_source_backlog(inbox).unwrap());
        assert!(index.has_source_backlog(other).unwrap());
    }

    #[test]
    fn an_empty_source_has_a_backlog_too() {
        let (_dir, mut index) = encrypted_index();
        let inbox = Path::new("inbox");
        assert!(!index.has_source_backlog(inbox).unwrap());

        index.set_source_backlog(inbox, &[], None).unwrap();

        assert!(index.has_source_backlog(inbox).unwrap());
    }
}
