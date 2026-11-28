use std::path::PathBuf;

use rusqlite::{params, OptionalExtension as _};

use crate::error::IndexError;
use crate::hermes_column::{is_excluded_sql, EXCLUDED_FOLDERS_CTE};
use crate::index::Index;
use crate::model::{DocumentId, DocumentSource, DocumentStatus, HermesCounts, StatusCounts};

impl Index {
    /// Whether text was ever stored for the document, an empty one included.
    pub fn has_document_text_row(&self, id: DocumentId) -> Result<bool, IndexError> {
        let found = self.connection().query_row(
            "SELECT EXISTS (SELECT 1 FROM document_text WHERE rowid = ?1)",
            [id.get()],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    /// The paths of the documents that are present, not excluded and have no
    /// text stored (or only an empty one), in path order.
    pub fn documents_without_text(&self) -> Result<Vec<PathBuf>, IndexError> {
        let excluded = is_excluded_sql("d.path");
        let mut statement = self.connection().prepare(&format!(
            "{EXCLUDED_FOLDERS_CTE} SELECT d.path FROM document d
             WHERE d.has_text = 0 AND d.missing_since IS NULL AND d.origin_kind = 'file'
               AND NOT {excluded}
             ORDER BY d.path"
        ))?;
        let paths = statement
            .query_map([], |row| row.get::<_, String>(0).map(PathBuf::from))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(paths)
    }

    /// The version of the field detection that last read the document; 0 when
    /// none has.
    pub fn fields_read_version(&self, id: DocumentId) -> Result<u32, IndexError> {
        self.connection()
            .query_row(
                "SELECT fields_read_version FROM document WHERE id = ?1",
                [id.get()],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(IndexError::DocumentNotFound(id))
    }

    pub fn set_fields_read_version(
        &mut self,
        id: DocumentId,
        version: u32,
    ) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE document SET fields_read_version = ?2 WHERE id = ?1",
            params![id.get(), version],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(id));
        }
        Ok(())
    }

    /// The version of the AI reading that last asked for the fields of the
    /// document; 0 when it never was asked. Stored in the `ai_asked` column,
    /// where 1 is the state from before versions.
    pub fn ai_read_version(&self, id: DocumentId) -> Result<u32, IndexError> {
        self.connection()
            .query_row(
                "SELECT ai_asked FROM document WHERE id = ?1",
                [id.get()],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(IndexError::DocumentNotFound(id))
    }

    pub fn set_ai_read_version(&mut self, id: DocumentId, version: u32) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE document SET ai_asked = ?2 WHERE id = ?1",
            params![id.get(), version],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(id));
        }
        Ok(())
    }

    /// Counts for the display of the automatic filing. Documents that are
    /// missing are left out.
    pub fn hermes_counts(&self) -> Result<HermesCounts, IndexError> {
        let excluded = is_excluded_sql("d.path");
        let open_reviews_without_text = self.count(
            &format!(
                "{EXCLUDED_FOLDERS_CTE} SELECT COUNT(*) FROM review_entry r
                 JOIN document d ON d.id = r.document_id
                 WHERE r.resolved_at IS NULL AND d.missing_since IS NULL
                   AND d.origin_kind = 'file' AND d.has_text = 0 AND NOT {excluded}"
            ),
            [],
        )?;
        let excluded_copy = is_excluded_sql("f.path");
        // ponytail: the page "Liegt schon in der Ablage" also checks that the
        // inbox file is still there and unchanged; this count does not touch the
        // disk, so it stays too high for files that are gone or edited until the
        // page reloads (the intake and the page then drop the row).
        let already_filed = self.count(
            &format!(
                "{EXCLUDED_FOLDERS_CTE} SELECT COUNT(*) FROM filed_inbox_path f
                 JOIN document d ON d.id = f.document_id
                 WHERE d.missing_since IS NULL AND d.origin_kind = 'file' AND d.status = '{}'
                   AND NOT {excluded_copy}",
                DocumentStatus::Filed.as_str()
            ),
            [],
        )?;
        let open_reviews = self.count(
            &format!(
                "{EXCLUDED_FOLDERS_CTE} SELECT COUNT(*) FROM review_entry r
                 JOIN document d ON d.id = r.document_id
                 WHERE r.resolved_at IS NULL AND d.missing_since IS NULL
                   AND d.origin_kind = 'file' AND NOT {excluded}"
            ),
            [],
        )?;
        Ok(HermesCounts {
            inbox: self.status_counts(DocumentSource::Inbox)?,
            archive: self.status_counts(DocumentSource::Archive)?,
            open_reviews: open_reviews + already_filed,
            open_reviews_without_text,
            confirmed_rules: self.count("SELECT COUNT(*) FROM rule WHERE confirmed = 1", [])?,
            archive_documents: self.count(
                "SELECT COUNT(*) FROM document
                 WHERE source = 'archive' AND origin_kind = 'file' AND missing_since IS NULL",
                [],
            )?,
            archive_documents_with_text: self.count(
                "SELECT COUNT(*) FROM document
                 WHERE source = 'archive' AND origin_kind = 'file' AND missing_since IS NULL
                   AND has_text = 1",
                [],
            )?,
        })
    }

    fn status_counts(&self, source: DocumentSource) -> Result<StatusCounts, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT status, COUNT(*) FROM document
             WHERE source = ?1 AND origin_kind = 'file' AND missing_since IS NULL GROUP BY status",
        )?;
        let rows = statement.query_map(params![source.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut counts = StatusCounts::default();
        for row in rows {
            let (status, signed_count) = row?;
            let count = signed_count.unsigned_abs();
            if status == DocumentStatus::New.as_str() {
                counts.new = count;
            } else if status == DocumentStatus::Planned.as_str() {
                counts.planned = count;
            } else if status == DocumentStatus::InReview.as_str() {
                counts.in_review = count;
            } else if status == DocumentStatus::Filed.as_str() {
                counts.filed = count;
            }
        }
        Ok(counts)
    }

    fn count(&self, sql: &str, parameters: impl rusqlite::Params) -> Result<u64, IndexError> {
        Ok(self
            .connection()
            .query_row(sql, parameters, |row| row.get::<_, i64>(0))?
            .unsigned_abs())
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::model::ReviewReason;
    use crate::test_support::{native, new_document, plain_index, rule_spec};
    use crate::NewDocument;

    fn archive_document(seed: u8) -> NewDocument {
        NewDocument {
            path: native(&format!("archive/doc-{seed}.pdf")),
            source: DocumentSource::Archive,
            ..new_document(seed)
        }
    }

    #[test]
    fn a_text_row_counts_even_when_the_text_is_empty() {
        let (_dir, mut index) = plain_index();
        let none = index.insert_document(&new_document(1)).unwrap();
        let empty = index.insert_document(&new_document(2)).unwrap();
        index.set_document_text(empty, "").unwrap();
        assert!(!index.has_document_text_row(none).unwrap());
        assert!(index.has_document_text_row(empty).unwrap());
    }

    #[test]
    fn the_ai_read_version_starts_at_zero_and_is_stored() {
        let (_dir, mut index) = plain_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        assert_eq!(index.ai_read_version(id).unwrap(), 0);
        index.set_ai_read_version(id, 2).unwrap();
        assert_eq!(index.ai_read_version(id).unwrap(), 2);
        let missing = DocumentId::new(id.get() + 100);
        assert!(matches!(
            index.set_ai_read_version(missing, 1),
            Err(IndexError::DocumentNotFound(_))
        ));
    }

    #[test]
    fn ai_coverage_counts_documents_with_a_text_and_those_the_ai_was_asked_about() {
        let (_dir, mut index) = plain_index();
        let mut ids = Vec::new();
        for seed in 1..=3 {
            let document = NewDocument {
                path: native(&format!("/arch/doc-{seed}.pdf")),
                ..new_document(seed)
            };
            ids.push(index.insert_document(&document).unwrap());
        }
        index.set_document_text(ids[0], "Rechnung").unwrap();
        index.set_document_text(ids[1], "Brief").unwrap();
        index.set_document_text(ids[2], "  ").unwrap();
        index.set_ai_read_version(ids[0], 2).unwrap();
        let folder = native("/arch");
        assert_eq!(index.ai_coverage_beneath(&folder).unwrap(), (2, 1));
        index.set_ai_read_version(ids[1], 2).unwrap();
        assert_eq!(index.ai_coverage_beneath(&folder).unwrap(), (2, 2));
    }

    #[test]
    fn archive_documents_with_text_leave_out_empty_texts_and_inbox_documents() {
        let (_dir, mut index) = plain_index();
        let asked = index.insert_document(&archive_document(1)).unwrap();
        index.set_document_text(asked, "Rent").unwrap();
        index.set_ai_read_version(asked, 2).unwrap();
        let only_read = index.insert_document(&archive_document(2)).unwrap();
        index.set_document_text(only_read, "Letter").unwrap();
        let asked_without_text = index.insert_document(&archive_document(3)).unwrap();
        index.set_ai_read_version(asked_without_text, 2).unwrap();
        let inbox = index.insert_document(&new_document(4)).unwrap();
        index.set_document_text(inbox, "Bill").unwrap();
        index.set_ai_read_version(inbox, 2).unwrap();
        assert_eq!(
            index.hermes_counts().unwrap().archive_documents_with_text,
            2
        );
    }

    #[test]
    fn the_fields_read_version_starts_at_zero_and_is_stored() {
        let (_dir, mut index) = plain_index();
        let id = index.insert_document(&new_document(1)).unwrap();
        assert_eq!(index.fields_read_version(id).unwrap(), 0);
        index.set_fields_read_version(id, 3).unwrap();
        assert_eq!(index.fields_read_version(id).unwrap(), 3);
        let missing = DocumentId::new(id.get() + 100);
        assert!(matches!(
            index.fields_read_version(missing),
            Err(IndexError::DocumentNotFound(_))
        ));
    }

    #[test]
    fn the_text_counts_follow_every_write_of_the_text() {
        let (_dir, mut index) = plain_index();
        let id = index.insert_document(&archive_document(1)).unwrap();
        index.add_review(id, ReviewReason::NoMatchingRule).unwrap();
        let counts = |current: &Index| {
            let counts = current.hermes_counts().unwrap();
            (
                counts.archive_documents_with_text,
                counts.open_reviews_without_text,
            )
        };
        assert_eq!(counts(&index), (0, 1));
        index.set_document_text(id, "Rent").unwrap();
        assert_eq!(counts(&index), (1, 0));
        index.set_document_text(id, "  ").unwrap();
        assert_eq!(counts(&index), (0, 1));
        index.set_document_text(id, "Rent again").unwrap();
        assert_eq!(counts(&index), (1, 0));
        index
            .replace_document_content(
                id,
                &crate::ContentHash([9; 32]),
                crate::FileStamp::from_columns(Some(5), Some(6))
                    .unwrap()
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(counts(&index), (0, 1));
        index.set_document_text(id, "New text").unwrap();
        assert_eq!(counts(&index), (1, 0));
    }

    #[test]
    fn the_documents_without_text_are_the_present_and_not_excluded_ones_with_no_or_empty_text() {
        let (_dir, mut index) = plain_index();
        let read = index.insert_document(&archive_document(1)).unwrap();
        index.set_document_text(read, "Rent").unwrap();
        index.insert_document(&archive_document(2)).unwrap();
        let empty = index.insert_document(&archive_document(3)).unwrap();
        index.set_document_text(empty, " ").unwrap();
        let gone = index.insert_document(&archive_document(4)).unwrap();
        index.mark_document_missing(gone).unwrap();
        let excluded = archive_document(5);
        index.insert_document(&excluded).unwrap();
        index.exclude_path(&excluded.path).unwrap();
        index.insert_document(&new_document(6)).unwrap();

        let mut expected = vec![
            archive_document(2).path,
            archive_document(3).path,
            new_document(6).path,
        ];
        expected.sort();
        assert_eq!(index.documents_without_text().unwrap(), expected);
    }

    #[test]
    fn inbox_files_repeating_a_filed_document_count_as_open_reviews() {
        let (_dir, index) = plain_index();
        let keeper = index.insert_document(&archive_document(1)).unwrap();
        let stamp = crate::FileStamp::from_columns(Some(5), Some(6))
            .unwrap()
            .unwrap();
        index
            .record_filed_inbox_path(keeper, &native("inbox/a.pdf"), stamp)
            .unwrap();
        assert_eq!(index.hermes_counts().unwrap().open_reviews, 0);
        index
            .set_document_status(keeper, DocumentStatus::Filed)
            .unwrap();
        assert_eq!(index.hermes_counts().unwrap().open_reviews, 1);
        index.exclude_path(&native("inbox/a.pdf")).unwrap();
        assert_eq!(index.hermes_counts().unwrap().open_reviews, 0);
    }

    #[test]
    fn an_empty_index_counts_nothing() {
        let (_dir, index) = plain_index();
        assert_eq!(index.hermes_counts().unwrap(), HermesCounts::default());
    }

    #[test]
    fn reviews_of_missing_documents_are_not_counted() {
        let (_dir, mut index) = plain_index();
        let gone = index.insert_document(&new_document(1)).unwrap();
        let here = index.insert_document(&new_document(2)).unwrap();
        index
            .add_review(gone, ReviewReason::NoMatchingRule)
            .unwrap();
        index
            .add_review(here, ReviewReason::NoMatchingRule)
            .unwrap();
        index.mark_document_missing(gone).unwrap();
        let counts = index.hermes_counts().unwrap();
        assert_eq!(counts.open_reviews, 1);
        assert_eq!(counts.open_reviews_without_text, 1);
    }

    #[test]
    fn the_counts_separate_inbox_and_archive_and_text_states() {
        let (_dir, mut index) = plain_index();
        let waiting = index.insert_document(&new_document(1)).unwrap();
        let textless = index.insert_document(&new_document(2)).unwrap();
        let read = index.insert_document(&new_document(3)).unwrap();
        index.set_document_text(read, "Invoice").unwrap();
        index
            .add_review(waiting, ReviewReason::NoMatchingRule)
            .unwrap();
        index
            .add_review(textless, ReviewReason::NoMatchingRule)
            .unwrap();
        index.set_document_text(textless, "").unwrap();
        let filed = index.insert_document(&new_document(4)).unwrap();
        index
            .set_document_status(filed, DocumentStatus::Filed)
            .unwrap();
        index
            .add_review(read, ReviewReason::NoMatchingRule)
            .unwrap();

        let archived_text = index.insert_document(&archive_document(5)).unwrap();
        index.set_document_text(archived_text, "Rent").unwrap();
        let archived_empty = index.insert_document(&archive_document(6)).unwrap();
        index.set_document_text(archived_empty, "").unwrap();
        index.insert_document(&archive_document(7)).unwrap();
        let gone = index.insert_document(&archive_document(8)).unwrap();
        index.mark_document_missing(gone).unwrap();

        index
            .create_rule(&crate::RuleSpec {
                confirmed: true,
                ..rule_spec()
            })
            .unwrap();
        index.create_rule(&rule_spec()).unwrap();

        let counts = index.hermes_counts().unwrap();
        assert_eq!(
            counts.inbox,
            StatusCounts {
                new: 0,
                planned: 0,
                in_review: 3,
                filed: 1
            }
        );
        assert_eq!(
            counts.archive,
            StatusCounts {
                new: 3,
                ..StatusCounts::default()
            }
        );
        assert_eq!(counts.open_reviews, 3);
        assert_eq!(counts.open_reviews_without_text, 2);
        assert_eq!(counts.confirmed_rules, 1);
        assert_eq!(counts.archive_documents, 3);
        assert_eq!(counts.archive_documents_with_text, 1);
    }
}
