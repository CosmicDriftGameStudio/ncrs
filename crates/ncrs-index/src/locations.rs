use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension as _};

use crate::documents::{require_document, DocumentRow, DOCUMENT_COLUMNS};
use crate::error::IndexError;
use crate::hermes_column::SubtreeRange;
use crate::index::Index;
use crate::model::{timestamp_from_column, ContentHash, Document, DocumentId, FileStamp};

fn utf8(path: &Path) -> Result<&str, IndexError> {
    path.to_str()
        .ok_or_else(|| IndexError::NonUtf8Path(path.to_path_buf()))
}

impl Index {
    /// Points the document at the file's new place after it was moved or
    /// renamed. A missing document is found again by this.
    pub fn set_document_path(
        &self,
        id: DocumentId,
        path: &Path,
        stamp: FileStamp,
    ) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE document SET path = ?2, file_size = ?3, file_mtime = ?4, missing_since = NULL
             WHERE id = ?1",
            params![
                id.get(),
                utf8(path)?,
                stamp.size_column(),
                stamp.mtime_nanos()
            ],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(id));
        }
        Ok(())
    }

    /// Makes a recorded copy the document's file: the copy row goes and the
    /// document points at the path, together or not at all.
    pub fn promote_copy_to_document_path(
        &self,
        id: DocumentId,
        path: &Path,
        stamp: FileStamp,
    ) -> Result<(), IndexError> {
        let tx = self.connection().unchecked_transaction()?;
        self.remove_duplicate_path(path)?;
        self.set_document_path(id, path, stamp)?;
        tx.commit()?;
        Ok(())
    }

    /// The file is gone, or no longer has the document's content. Remembers
    /// the first time it was noticed.
    pub fn mark_document_missing(&self, id: DocumentId) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE document SET missing_since = coalesce(missing_since, ?2) WHERE id = ?1",
            params![id.get(), Utc::now().timestamp()],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(id));
        }
        Ok(())
    }

    /// Removes the document with everything stored for it.
    pub fn delete_document(&self, id: DocumentId) -> Result<(), IndexError> {
        self.connection()
            .execute("DELETE FROM document WHERE id = ?1", [id.get()])?;
        Ok(())
    }

    /// Removes the documents below `directory` whose file has been missing
    /// since before `missing_before` (Unix seconds), with their text and
    /// everything else stored for them. Returns how many went.
    pub fn purge_missing_beneath(
        &self,
        directory: &Path,
        missing_before: i64,
    ) -> Result<usize, IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let candidates: Vec<(i64, String)> = {
            let mut statement = self.connection().prepare(
                "SELECT id, path FROM document
                 WHERE missing_since < ?1 AND path >= ?2 AND path < ?3",
            )?;
            let rows = statement.query_map(params![missing_before, from, until], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
            rows.collect::<Result<_, _>>()?
        };
        let mut purged = 0;
        for (id, path) in candidates {
            if Path::new(&path).starts_with(directory) {
                purged += self
                    .connection()
                    .execute("DELETE FROM document WHERE id = ?1", [id])?;
            }
        }
        Ok(purged)
    }

    /// Removes the documents of the file at `path` and of every file below it,
    /// missing or not, with their text and everything else stored for them.
    /// What is kept by content hash (tags, note links) stays. Returns how many
    /// went.
    pub fn forget_documents_at(&self, path: &Path) -> Result<usize, IndexError> {
        let text = path
            .to_str()
            .ok_or_else(|| IndexError::NonUtf8Path(path.to_path_buf()))?;
        let (from, until) = SubtreeRange::of(path)?.into_bounds();
        let candidates: Vec<(i64, String)> = {
            let mut statement = self.connection().prepare(
                "SELECT id, path FROM document WHERE path = ?1 OR (path >= ?2 AND path < ?3)",
            )?;
            let rows = statement.query_map(params![text, from, until], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
            rows.collect::<Result<_, _>>()?
        };
        let mut forgotten = 0;
        for (id, stored) in candidates {
            if Path::new(&stored).starts_with(path) {
                forgotten += self
                    .connection()
                    .execute("DELETE FROM document WHERE id = ?1", [id])?;
            }
        }
        Ok(forgotten)
    }

    /// Documents that are not missing and whose path lies in `directory`,
    /// compared by path components. Sorted by path.
    pub fn documents_under(
        &self,
        directory: &Path,
    ) -> Result<Vec<(DocumentId, PathBuf)>, IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let mut statement = self.connection().prepare(
            "SELECT id, path FROM document
             WHERE missing_since IS NULL AND path >= ?1 AND path < ?2",
        )?;
        let mut found = statement
            .query_map(params![from, until], |row| {
                Ok((
                    DocumentId::new(row.get(0)?),
                    PathBuf::from(row.get::<_, String>(1)?),
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        found.retain(|(_, path)| path.starts_with(directory));
        found.sort_by(|left, right| left.1.cmp(&right.1));
        Ok(found)
    }

    /// The paths of all documents in `directory`, those marked as missing
    /// included, compared by path components.
    pub fn known_paths_under(&self, directory: &Path) -> Result<Vec<PathBuf>, IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let mut statement = self
            .connection()
            .prepare("SELECT path FROM document WHERE path >= ?1 AND path < ?2")?;
        let mut found = statement
            .query_map(params![from, until], |row| {
                Ok(PathBuf::from(row.get::<_, String>(0)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        found.retain(|path| path.starts_with(directory));
        Ok(found)
    }

    /// Every document that is not missing and lies below `directory`, in one
    /// query. The manual tags are not loaded (`fields.tags` is empty).
    pub fn documents_beneath(&self, directory: &Path) -> Result<Vec<Document>, IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let mut statement = self.connection().prepare(&format!(
            "{DOCUMENT_COLUMNS} WHERE d.missing_since IS NULL AND d.path >= ?1 AND d.path < ?2"
        ))?;
        let rows = statement
            .query_map([from, until], DocumentRow::read)?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|row| row.into_document(BTreeSet::new()))
            .collect()
    }

    /// How many documents below `directory` have a text, and how many of them
    /// the AI understood: sender or kind set, or asked without result.
    pub fn ai_coverage_beneath(&self, directory: &Path) -> Result<(usize, usize), IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let (total, understood): (i64, Option<i64>) = self.connection().query_row(
            "SELECT COUNT(*), SUM(d.sender_id IS NOT NULL OR d.kind_id IS NOT NULL OR d.ai_asked > 0)
             FROM document d JOIN document_text t ON t.rowid = d.id
             WHERE d.missing_since IS NULL AND d.path >= ?1 AND d.path < ?2
               AND trim(t.body) <> ''",
            [from, until],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((
            usize::try_from(total).unwrap_or_default(),
            usize::try_from(understood.unwrap_or(0)).unwrap_or_default(),
        ))
    }

    /// The full texts of the documents below `directory` that have one, by
    /// their path, in one query.
    pub fn document_texts_beneath(
        &self,
        directory: &Path,
    ) -> Result<HashMap<PathBuf, String>, IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let mut statement = self.connection().prepare(
            "SELECT d.path, t.body FROM document d JOIN document_text t ON t.rowid = d.id
             WHERE d.missing_since IS NULL AND d.path >= ?1 AND d.path < ?2",
        )?;
        let texts = statement
            .query_map([from, until], |row| {
                Ok((PathBuf::from(row.get::<_, String>(0)?), row.get(1)?))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(texts)
    }

    /// The file at the document's path changed in place. The hash is replaced
    /// and the full text dropped, because it belongs to the old content; the
    /// fields stay. A hash that another document has is `DuplicateHash` with
    /// that document's id, and nothing changes.
    pub fn replace_document_content(
        &mut self,
        id: DocumentId,
        hash: &ContentHash,
        stamp: FileStamp,
    ) -> Result<(), IndexError> {
        let tx = self.conn_mut().transaction()?;
        require_document(&tx, id)?;
        let holder_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM document WHERE hash = ?1 AND id != ?2 AND origin_kind = 'file'",
                params![hash.0.as_slice(), id.get()],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(holder) = holder_id {
            return Err(IndexError::DuplicateHash(DocumentId::new(holder)));
        }
        tx.execute(
            "UPDATE document SET hash = ?2, file_size = ?3, file_mtime = ?4 WHERE id = ?1",
            params![
                id.get(),
                hash.0.as_slice(),
                stamp.size_column(),
                stamp.mtime_nanos()
            ],
        )?;
        tx.execute("DELETE FROM document_text WHERE rowid = ?1", [id.get()])?;
        tx.execute("UPDATE document SET has_text = 0 WHERE id = ?1", [id.get()])?;
        tx.commit()?;
        Ok(())
    }

    /// Records a second place with the same content. Recording the same path
    /// again only refreshes its stamp; a path that was a copy of another
    /// document moves to this one.
    pub fn record_duplicate_path(
        &self,
        id: DocumentId,
        path: &Path,
        stamp: FileStamp,
    ) -> Result<(), IndexError> {
        self.record_duplicate(id, path, stamp, None)
    }

    /// `record_duplicate_path` that also remembers whether the copy lies in an
    /// archive location, for the status a promoted copy gives its document.
    pub fn record_duplicate_path_in(
        &self,
        id: DocumentId,
        path: &Path,
        stamp: FileStamp,
        in_archive: bool,
    ) -> Result<(), IndexError> {
        self.record_duplicate(id, path, stamp, Some(in_archive))
    }

    fn record_duplicate(
        &self,
        id: DocumentId,
        path: &Path,
        stamp: FileStamp,
        in_archive: Option<bool>,
    ) -> Result<(), IndexError> {
        let path_text = utf8(path)?;
        require_document(self.connection(), id)?;
        self.connection().execute(
            "INSERT INTO duplicate_path (document_id, path, seen_at, file_size, file_mtime, in_archive)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (path) DO UPDATE SET
                 seen_at = CASE WHEN document_id = excluded.document_id
                     THEN seen_at ELSE excluded.seen_at END,
                 document_id = excluded.document_id,
                 file_size = excluded.file_size,
                 file_mtime = excluded.file_mtime,
                 in_archive = coalesce(excluded.in_archive, in_archive)",
            params![
                id.get(),
                path_text,
                Utc::now().timestamp(),
                stamp.size_column(),
                stamp.mtime_nanos(),
                in_archive
            ],
        )?;
        Ok(())
    }

    /// Whether the recorded copy lies in an archive location; `None` when the
    /// path is no recorded copy or its place was not recorded.
    pub fn duplicate_path_in_archive(&self, path: &Path) -> Result<Option<bool>, IndexError> {
        let flag: Option<Option<bool>> = self
            .connection()
            .query_row(
                "SELECT in_archive FROM duplicate_path WHERE path = ?1",
                [utf8(path)?],
                |row| row.get(0),
            )
            .optional()?;
        Ok(flag.flatten())
    }

    pub fn document_by_duplicate_path(
        &self,
        path: &Path,
    ) -> Result<Option<(DocumentId, Option<FileStamp>)>, IndexError> {
        let row: Option<(i64, Option<i64>, Option<i64>)> = self
            .connection()
            .query_row(
                "SELECT document_id, file_size, file_mtime FROM duplicate_path WHERE path = ?1",
                [utf8(path)?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        row.map(|(id, size, mtime)| {
            Ok((DocumentId::new(id), FileStamp::from_columns(size, mtime)?))
        })
        .transpose()
    }

    /// Sorted.
    pub fn duplicate_paths(&self, id: DocumentId) -> Result<Vec<PathBuf>, IndexError> {
        let mut statement = self
            .connection()
            .prepare("SELECT path FROM duplicate_path WHERE document_id = ?1")?;
        let mut paths = statement
            .query_map([id.get()], |row| row.get::<_, String>(0).map(PathBuf::from))?
            .collect::<Result<Vec<_>, _>>()?;
        paths.sort();
        Ok(paths)
    }

    /// The copies of the document with the time each was first seen. Sorted
    /// by path.
    pub fn duplicate_copies(
        &self,
        id: DocumentId,
    ) -> Result<Vec<(PathBuf, DateTime<Utc>)>, IndexError> {
        let mut statement = self
            .connection()
            .prepare("SELECT path, seen_at FROM duplicate_path WHERE document_id = ?1")?;
        let rows = statement
            .query_map([id.get()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut copies = rows
            .into_iter()
            .map(|(path, seen_at)| {
                Ok((
                    PathBuf::from(path),
                    timestamp_from_column("duplicate_path.seen_at", seen_at)?,
                ))
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        copies.sort();
        Ok(copies)
    }

    /// Copies whose path lies in `directory`, compared by path components:
    /// `/a/b` does not contain `/a/bc/x`. Sorted.
    pub fn duplicate_paths_under(&self, directory: &Path) -> Result<Vec<PathBuf>, IndexError> {
        let (from, until) = SubtreeRange::of(directory)?.into_bounds();
        let mut statement = self
            .connection()
            .prepare("SELECT path FROM duplicate_path WHERE path >= ?1 AND path < ?2")?;
        let mut paths = statement
            .query_map(params![from, until], |row| {
                row.get::<_, String>(0).map(PathBuf::from)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        paths.retain(|path| path.starts_with(directory));
        paths.sort();
        Ok(paths)
    }

    /// Whether the path was recorded.
    pub fn remove_duplicate_path(&self, path: &Path) -> Result<bool, IndexError> {
        let removed = self
            .connection()
            .execute("DELETE FROM duplicate_path WHERE path = ?1", [utf8(path)?])?;
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::model::{DocumentFields, DocumentSource, DocumentStatus, FieldOrigin};
    use crate::test_support::{encrypted_index, native, new_document};

    fn stamp(size: u64, seconds: u64) -> FileStamp {
        FileStamp {
            size,
            mtime: UNIX_EPOCH + Duration::new(seconds, 123_456_789),
        }
    }

    #[test]
    fn a_stamp_and_the_archive_source_round_trip() {
        let (_dir, index) = encrypted_index();
        let mut new = new_document(1);
        new.source = DocumentSource::Archive;
        new.stamp = Some(stamp(42, 1_700_000_000));
        let id = index.insert_document(&new).unwrap();

        let stored = index.document(id).unwrap().unwrap();

        assert_eq!(stored.stamp, new.stamp);
        assert_eq!(stored.source, DocumentSource::Archive);
        assert_eq!(index.document_by_hash(&new.hash).unwrap().unwrap().id, id);
    }

    #[test]
    fn a_stamp_before_the_epoch_round_trips() {
        let (_dir, index) = encrypted_index();
        let before = FileStamp {
            size: 0,
            mtime: UNIX_EPOCH - Duration::new(5, 1),
        };
        let id = index.insert_document(&new_document(1)).unwrap();
        index
            .set_document_path(id, Path::new("a/b.pdf"), before)
            .unwrap();

        assert_eq!(index.document(id).unwrap().unwrap().stamp, Some(before));
    }

    #[test]
    fn document_by_path_finds_only_that_exact_path() {
        let (_dir, index) = encrypted_index();
        let new = new_document(1);
        let id = index.insert_document(&new).unwrap();

        assert_eq!(index.document_by_path(&new.path).unwrap().unwrap().id, id);
        assert!(index
            .document_by_path(Path::new("inbox/scan-2.pdf"))
            .unwrap()
            .is_none());
        assert!(index
            .document_by_path(Path::new("INBOX/scan-1.pdf"))
            .unwrap()
            .is_none());
    }

    #[test]
    fn set_document_path_moves_the_document_and_refreshes_the_stamp() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();

        index
            .set_document_path(id, Path::new("archive/2026/a.pdf"), stamp(7, 10))
            .unwrap();

        let stored = index.document(id).unwrap().unwrap();
        assert_eq!(stored.path, Path::new("archive/2026/a.pdf"));
        assert_eq!(stored.stamp, Some(stamp(7, 10)));
        assert!(index
            .document_by_path(Path::new("inbox/scan-1.pdf"))
            .unwrap()
            .is_none());
    }

    #[test]
    fn set_document_path_reports_an_unknown_document() {
        let (_dir, index) = encrypted_index();
        let missing = DocumentId::new(99);

        let err = index
            .set_document_path(missing, Path::new("a.pdf"), stamp(1, 1))
            .unwrap_err();

        assert!(
            matches!(err, IndexError::DocumentNotFound(id) if id == missing),
            "{err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn paths_that_are_not_utf8_are_refused_everywhere() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt as _;

        let (_dir, mut index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        let bad = Path::new(OsStr::from_bytes(b"caf\xE9.pdf"));

        let results = [
            index.set_document_path(id, bad, stamp(1, 1)),
            index.record_duplicate_path(id, bad, stamp(1, 1)),
            index.document_by_path(bad).map(|_| ()),
            index.document_by_duplicate_path(bad).map(|_| ()),
            index.duplicate_paths_under(bad).map(|_| ()),
            index.remove_duplicate_path(bad).map(|_| ()),
        ];

        for result in results {
            assert!(
                matches!(result, Err(IndexError::NonUtf8Path(_))),
                "{result:?}"
            );
        }
        index
            .replace_document_content(id, &ContentHash([9; 32]), stamp(1, 1))
            .unwrap();
    }

    #[test]
    fn a_missing_document_is_not_found_by_path_until_it_is_moved_again() {
        let (_dir, index) = encrypted_index();
        let new = new_document(1);
        let id = index.insert_document(&new).unwrap();

        index.mark_document_missing(id).unwrap();

        assert!(index.document_by_path(&new.path).unwrap().is_none());
        assert!(index.document(id).unwrap().unwrap().missing_since.is_some());
        assert!(index
            .documents_under(Path::new("inbox"))
            .unwrap()
            .is_empty());
        assert_eq!(index.document_by_hash(&new.hash).unwrap().unwrap().id, id);

        index.set_document_path(id, &new.path, stamp(1, 1)).unwrap();

        assert!(index.document(id).unwrap().unwrap().missing_since.is_none());
        assert_eq!(index.document_by_path(&new.path).unwrap().unwrap().id, id);
        let err = index
            .mark_document_missing(DocumentId::new(99))
            .unwrap_err();
        assert!(matches!(err, IndexError::DocumentNotFound(_)), "{err}");
    }

    #[test]
    fn documents_missing_for_long_are_purged_with_their_text_and_ids_are_not_reused() {
        let (_dir, mut index) = encrypted_index();
        let in_inbox = |seed| crate::NewDocument {
            path: native(&format!("inbox/scan-{seed}.pdf")),
            ..new_document(seed)
        };
        let old = index.insert_document(&in_inbox(1)).unwrap();
        let recent = index.insert_document(&in_inbox(2)).unwrap();
        let present = index.insert_document(&in_inbox(3)).unwrap();
        for id in [old, recent, present] {
            index.set_document_text(id, "Kontoauszug").unwrap();
        }
        index.mark_document_missing(old).unwrap();
        index.mark_document_missing(recent).unwrap();
        index
            .connection()
            .execute(
                "UPDATE document SET missing_since = 100 WHERE id = ?1",
                [old.get()],
            )
            .unwrap();

        let purged = index
            .purge_missing_beneath(Path::new("inbox"), 1_000)
            .unwrap();

        assert_eq!(purged, 1);
        assert!(index.document(old).unwrap().is_none());
        assert!(index.document_text(old).unwrap().is_none());
        assert!(index.document(recent).unwrap().is_some());
        assert!(index.document(present).unwrap().is_some());
        let violations: i64 = index
            .connection()
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(violations, 0);
        let next = index.insert_document(&in_inbox(4)).unwrap();
        assert!(next.get() > present.get());
    }

    #[test]
    fn purging_leaves_documents_outside_the_folder() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        index.mark_document_missing(id).unwrap();
        index
            .connection()
            .execute("UPDATE document SET missing_since = 100", [])
            .unwrap();

        let purged = index
            .purge_missing_beneath(Path::new("elsewhere"), 1_000)
            .unwrap();

        assert_eq!(purged, 0);
        assert!(index.document(id).unwrap().is_some());
    }

    #[test]
    fn documents_under_compares_whole_path_components() {
        let (_dir, index) = encrypted_index();
        let mut ids = Vec::new();
        for (seed, path) in [
            (1, "/a/b/x.pdf"),
            (2, "/a/bc/x.pdf"),
            (3, "/a/b/deeper/y.pdf"),
        ] {
            let id = index.insert_document(&new_document(seed)).unwrap();
            index
                .set_document_path(id, &native(path), stamp(1, 1))
                .unwrap();
            ids.push(id);
        }

        let under = index.documents_under(&native("/a/b")).unwrap();

        assert_eq!(
            under,
            vec![
                (ids[2], native("/a/b/deeper/y.pdf")),
                (ids[0], native("/a/b/x.pdf"))
            ]
        );
    }

    #[test]
    fn replacing_content_sets_the_hash_and_drops_the_text_but_keeps_the_fields() {
        let (_dir, mut index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        index.set_document_text(id, "Invoice Company A").unwrap();
        let fields = DocumentFields {
            sender: Some("Company A".to_owned()),
            ..DocumentFields::default()
        };
        index
            .set_document_fields(id, &fields, |_| FieldOrigin::Unknown)
            .unwrap();
        let new_hash = ContentHash([8; 32]);

        index
            .replace_document_content(id, &new_hash, stamp(99, 5))
            .unwrap();

        let stored = index.document(id).unwrap().unwrap();
        assert_eq!(stored.hash, new_hash);
        assert_eq!(stored.stamp, Some(stamp(99, 5)));
        assert_eq!(stored.fields, fields);
        assert!(index.search_text("invoice", 10).unwrap().is_empty());
        assert_eq!(index.document_by_hash(&new_hash).unwrap().unwrap().id, id);
    }

    #[test]
    fn replacing_content_with_a_known_hash_changes_nothing() {
        let (_dir, mut index) = encrypted_index();
        let first = index.insert_document(&new_document(1)).unwrap();
        let second = index.insert_document(&new_document(2)).unwrap();
        index.set_document_text(second, "keep me").unwrap();

        let err = index
            .replace_document_content(second, &new_document(1).hash, stamp(1, 1))
            .unwrap_err();

        assert!(
            matches!(err, IndexError::DuplicateHash(id) if id == first),
            "{err}"
        );
        let stored = index.document(second).unwrap().unwrap();
        assert_eq!(stored.hash, new_document(2).hash);
        assert_eq!(stored.stamp, None);
        assert_eq!(index.search_text("keep", 10).unwrap(), vec![second]);
    }

    #[test]
    fn replacing_content_reports_an_unknown_document() {
        let (_dir, mut index) = encrypted_index();

        let err = index
            .replace_document_content(DocumentId::new(5), &ContentHash([1; 32]), stamp(1, 1))
            .unwrap_err();

        assert!(matches!(err, IndexError::DocumentNotFound(_)), "{err}");
    }

    #[test]
    fn recording_a_copy_twice_keeps_one_row_and_refreshes_the_stamp() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        let copy = Path::new("archive/copy.pdf");

        index.record_duplicate_path(id, copy, stamp(1, 1)).unwrap();
        index.record_duplicate_path(id, copy, stamp(2, 2)).unwrap();

        assert_eq!(index.duplicate_paths(id).unwrap(), vec![copy.to_path_buf()]);
        assert_eq!(
            index.document_by_duplicate_path(copy).unwrap(),
            Some((id, Some(stamp(2, 2))))
        );
    }

    #[test]
    fn promoting_a_copy_swaps_it_for_the_document_path() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        let copy = Path::new("archive/copy.pdf");
        index.record_duplicate_path(id, copy, stamp(1, 1)).unwrap();

        index
            .promote_copy_to_document_path(id, copy, stamp(3, 3))
            .unwrap();

        assert!(index.duplicate_paths(id).unwrap().is_empty());
        let document = index.document(id).unwrap().unwrap();
        assert_eq!(document.path, copy.to_path_buf());
        assert_eq!(document.stamp, Some(stamp(3, 3)));
    }

    #[test]
    fn a_failed_promotion_keeps_the_copy_recorded() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        let copy = Path::new("archive/copy.pdf");
        index.record_duplicate_path(id, copy, stamp(1, 1)).unwrap();

        let err = index
            .promote_copy_to_document_path(DocumentId::new(99), copy, stamp(3, 3))
            .unwrap_err();

        assert!(matches!(err, IndexError::DocumentNotFound(_)), "{err}");
        assert_eq!(index.duplicate_paths(id).unwrap(), vec![copy.to_path_buf()]);
    }

    #[test]
    fn a_copy_path_recorded_for_another_document_moves_to_it() {
        let (_dir, index) = encrypted_index();
        let first = index.insert_document(&new_document(1)).unwrap();
        let second = index.insert_document(&new_document(2)).unwrap();
        let copy = Path::new("archive/copy.pdf");
        index
            .record_duplicate_path(first, copy, stamp(1, 1))
            .unwrap();

        index
            .record_duplicate_path(second, copy, stamp(1, 1))
            .unwrap();

        assert!(index.duplicate_paths(first).unwrap().is_empty());
        assert_eq!(
            index.duplicate_paths(second).unwrap(),
            vec![copy.to_path_buf()]
        );
    }

    #[test]
    fn recording_a_copy_of_an_unknown_document_is_refused() {
        let (_dir, index) = encrypted_index();

        let err = index
            .record_duplicate_path(DocumentId::new(3), Path::new("a.pdf"), stamp(1, 1))
            .unwrap_err();

        assert!(matches!(err, IndexError::DocumentNotFound(_)), "{err}");
    }

    #[test]
    fn duplicate_paths_are_sorted_and_unknown_ones_are_absent() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        for name in ["b.pdf", "c.pdf", "a.pdf"] {
            index
                .record_duplicate_path(id, &Path::new("archive").join(name), stamp(1, 1))
                .unwrap();
        }

        assert_eq!(
            index.duplicate_paths(id).unwrap(),
            ["a.pdf", "b.pdf", "c.pdf"].map(|name| Path::new("archive").join(name))
        );
        assert_eq!(
            index
                .document_by_duplicate_path(Path::new("archive/zzz.pdf"))
                .unwrap(),
            None
        );
    }

    #[test]
    fn duplicate_paths_under_compares_whole_path_components() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        for path in [
            "/a/b/x.pdf",
            "/a/b/deeper/y.pdf",
            "/a/bc/x.pdf",
            "/z/b/x.pdf",
        ] {
            index
                .record_duplicate_path(id, &native(path), stamp(1, 1))
                .unwrap();
        }

        let under = index.duplicate_paths_under(&native("/a/b")).unwrap();

        assert_eq!(
            under,
            vec![native("/a/b/deeper/y.pdf"), native("/a/b/x.pdf")]
        );
    }

    #[test]
    fn removing_a_copy_reports_whether_it_existed() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        let copy = Path::new("archive/copy.pdf");
        index.record_duplicate_path(id, copy, stamp(1, 1)).unwrap();

        assert!(index.remove_duplicate_path(copy).unwrap());
        assert!(!index.remove_duplicate_path(copy).unwrap());
        assert!(index.duplicate_paths(id).unwrap().is_empty());
    }

    #[test]
    fn deleting_a_document_deletes_its_copies() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        index
            .record_duplicate_path(id, Path::new("archive/copy.pdf"), stamp(1, 1))
            .unwrap();

        index
            .connection()
            .execute("DELETE FROM document WHERE id = ?1", [id.get()])
            .unwrap();

        assert_eq!(
            index
                .document_by_duplicate_path(Path::new("archive/copy.pdf"))
                .unwrap(),
            None
        );
    }

    #[test]
    fn status_filed_survives_a_path_change() {
        let (_dir, index) = encrypted_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        index
            .set_document_status(id, DocumentStatus::Filed)
            .unwrap();

        index
            .set_document_path(id, Path::new("archive/a.pdf"), stamp(1, 1))
            .unwrap();

        assert_eq!(
            index.document(id).unwrap().unwrap().status,
            DocumentStatus::Filed
        );
    }
}
