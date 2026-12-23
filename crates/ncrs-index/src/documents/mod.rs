use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, Row};

use crate::error::IndexError;
use crate::index::Index;
use crate::model::{
    corrupt, currency_from_column, date_from_column, timestamp_from_column, Amount, ContentHash,
    Document, DocumentFields, DocumentId, DocumentStatus, Field, FieldOrigin, FieldOrigins,
    FileStamp, NewDocument,
};
use crate::names::{name_id, optional_kind_id, optional_name_id, NameTable};
use crate::rows::{first_column, path_column, Rows as _};

pub const DOCUMENT_COLUMNS: &str = "SELECT d.id, d.hash, d.path, d.source, d.received_at, d.status,
        s.name, k.name, d.document_date, d.document_number,
        d.amount_minor, d.currency, d.file_size, d.file_mtime, d.missing_since, d.recipient
    FROM (SELECT * FROM document WHERE origin_kind = 'file') d
    LEFT JOIN sender s ON s.id = d.sender_id
    LEFT JOIN document_kind k ON k.id = d.kind_id";

/// A row of `DOCUMENT_COLUMNS`. The manual tags are not part of it
/// (`fields.tags` is empty).
pub fn read_document(row: &Row<'_>) -> Result<Document, IndexError> {
    let amount = match (row.get(10)?, row.get::<_, Option<String>>(11)?) {
        (Some(minor_units), Some(currency)) => Some(Amount {
            minor_units,
            currency: currency_from_column(&currency)?,
        }),
        _ => None,
    };
    let date: Option<String> = row.get(8)?;
    Ok(Document {
        id: row.get(0)?,
        hash: row.get(1)?,
        path: path_column(row, "path")?,
        source: row.get(3)?,
        received_at: timestamp_from_column("document.received_at", row.get(4)?)?,
        status: row.get(5)?,
        fields: DocumentFields {
            sender: row.get(6)?,
            recipient: row.get(15)?,
            kind: row.get(7)?,
            date: date.as_deref().map(date_from_column).transpose()?,
            number: row.get(9)?,
            amount,
            tags: BTreeSet::new(),
        },
        stamp: FileStamp::from_columns(row.get(12)?, row.get(13)?)?,
        missing_since: row
            .get::<_, Option<i64>>(14)?
            .map(|seconds| timestamp_from_column("document.missing_since", seconds))
            .transpose()?,
    })
}

impl Index {
    /// The document starts as `New`. A hash that is already indexed is
    /// `DuplicateHash` carrying the existing id.
    pub fn insert_document(&self, document: &NewDocument) -> Result<DocumentId, IndexError> {
        let path = document
            .path
            .to_str()
            .ok_or_else(|| IndexError::NonUtf8Path(document.path.clone()))?;
        let inserted = self.connection().execute(
            "INSERT INTO document (hash, path, source, received_at, status, file_size, file_mtime)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT (hash, origin_kind) DO NOTHING",
            params![
                document.hash.0.as_slice(),
                path,
                document.source.as_str(),
                document.received_at.timestamp(),
                DocumentStatus::New.as_str(),
                document.stamp.map(FileStamp::size_column),
                document.stamp.map(FileStamp::mtime_nanos),
            ],
        )?;
        if inserted == 0 {
            let existing = self.connection().query_row(
                "SELECT id FROM document WHERE hash = ?1 AND origin_kind = 'file'",
                [document.hash.0.as_slice()],
                |row| row.get(0),
            )?;
            return Err(IndexError::DuplicateHash(DocumentId::new(existing)));
        }
        Ok(DocumentId::new(self.connection().last_insert_rowid()))
    }

    pub fn document_by_hash(&self, hash: &ContentHash) -> Result<Option<Document>, IndexError> {
        self.load_document(
            &format!("{DOCUMENT_COLUMNS} WHERE d.hash = ?1"),
            hash.0.as_slice(),
        )
    }

    /// `None` for a path that is only recorded as a copy (see
    /// `document_by_duplicate_path`) and for a missing document.
    pub fn document_by_path(&self, path: &Path) -> Result<Option<Document>, IndexError> {
        let path_text = path
            .to_str()
            .ok_or_else(|| IndexError::NonUtf8Path(path.to_path_buf()))?;
        self.load_document(
            &format!("{DOCUMENT_COLUMNS} WHERE d.path = ?1 AND d.origin_kind = 'file' AND d.missing_since IS NULL ORDER BY d.id LIMIT 1"),
            path_text,
        )
    }

    pub fn document(&self, id: DocumentId) -> Result<Option<Document>, IndexError> {
        self.load_document(&format!("{DOCUMENT_COLUMNS} WHERE d.id = ?1"), id.get())
    }

    /// Replaces the full text that `search_text` finds the document by.
    pub fn set_document_text(&mut self, id: DocumentId, text: &str) -> Result<(), IndexError> {
        let tx = self.conn_mut().transaction()?;
        require_document(&tx, id)?;
        write_document_text(&tx, id, text)?;
        tx.commit()?;
        Ok(())
    }

    /// Replaces every field and the whole tag set. A field whose stored value
    /// changes gets `origin_of(field)`, a cleared one loses its origin, an
    /// unchanged one keeps the origin it has.
    pub fn set_document_fields(
        &mut self,
        id: DocumentId,
        fields: &DocumentFields,
        origin_of: impl Fn(Field) -> FieldOrigin,
    ) -> Result<(), IndexError> {
        let kinds = Arc::clone(self.kinds());
        let tx = self.conn_mut().transaction()?;
        let stored = tx
            .first(
                "SELECT sender_id, kind_id, document_date, document_number,
                     amount_minor, currency, recipient
                 FROM document WHERE id = ?1",
                [id.get()],
                StoredFields::read,
            )?
            .ok_or(IndexError::DocumentNotFound(id))?;
        let sender_id = optional_name_id(&tx, NameTable::Sender, fields.sender.as_deref())?;
        let kind_id = optional_kind_id(&tx, &kinds, fields.kind.as_deref())?;
        let date = fields.date.map(|date| date.to_string());
        let amount_minor = fields.amount.as_ref().map(|amount| amount.minor_units);
        let currency = fields
            .amount
            .as_ref()
            .map(|amount| amount.currency.as_str());
        let changes = [
            (
                Field::Sender,
                stored.sender_id != sender_id,
                sender_id.is_some(),
            ),
            (
                Field::Recipient,
                stored.recipient != fields.recipient,
                fields.recipient.is_some(),
            ),
            (Field::Kind, stored.kind_id != kind_id, kind_id.is_some()),
            (Field::Date, stored.date != date, date.is_some()),
            (
                Field::Number,
                stored.number != fields.number,
                fields.number.is_some(),
            ),
            (
                Field::Amount,
                stored.amount_minor != amount_minor || stored.currency.as_deref() != currency,
                amount_minor.is_some(),
            ),
        ];
        tx.execute(
            "UPDATE document SET sender_id = ?2, kind_id = ?3,
                 document_date = ?4, document_number = ?5, amount_minor = ?6, currency = ?7,
                 recipient = ?8
             WHERE id = ?1",
            params![
                id.get(),
                sender_id,
                kind_id,
                date,
                fields.number,
                amount_minor,
                currency,
                fields.recipient,
            ],
        )?;
        for (field, changed, has_value) in changes {
            if changed {
                store_field_origin(&tx, id, field, has_value.then(|| origin_of(field)))?;
            }
        }
        tx.execute(
            "DELETE FROM document_tag WHERE document_id = ?1",
            [id.get()],
        )?;
        for (tags, automatic) in [(fields.own_tags(), 0), (fields.automatic_tags(&kinds), 1)] {
            for tag in &tags {
                let tag_id = name_id(&tx, NameTable::Tag, tag)?;
                tx.execute(
                    "INSERT OR IGNORE INTO document_tag (document_id, tag_id, automatic)
                     VALUES (?1, ?2, ?3)",
                    [id.get(), tag_id, automatic],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Fields without a stored origin read as `FieldOrigin::Unknown`.
    pub fn field_origins(&self, id: DocumentId) -> Result<FieldOrigins, IndexError> {
        let stored = self.connection().list(
            "SELECT field, origin, rule_id, confidence
             FROM document_field_origin
             WHERE document_id = ?1",
            [id.get()],
            |row| {
                let field_name: String = row.get(0)?;
                let field = Field::ALL
                    .into_iter()
                    .find(|candidate| candidate.as_str() == field_name)
                    .ok_or_else(|| corrupt("document_field_origin.field", &field_name))?;
                let kind: String = row.get(1)?;
                let origin = FieldOrigin::from_columns(&kind, row.get(2)?, row.get(3)?)?;
                Ok::<_, IndexError>((field, origin))
            },
        )?;
        Ok(FieldOrigins::new(stored))
    }

    /// `Filed` also resolves the open review of the document (`mark_document_filed`), so no
    /// caller that files a document can leave a review behind.
    pub fn set_document_status(
        &self,
        id: DocumentId,
        status: DocumentStatus,
    ) -> Result<(), IndexError> {
        if status == DocumentStatus::Filed {
            return self.mark_document_filed(id);
        }
        let changed = self.connection().execute(
            "UPDATE document SET status = ?2 WHERE id = ?1",
            params![id.get(), status.as_str()],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(id));
        }
        Ok(())
    }

    /// The documents with `status` that are not missing, oldest first.
    pub fn documents_with_status(
        &self,
        status: DocumentStatus,
    ) -> Result<Vec<DocumentId>, IndexError> {
        self.connection().list(
            "SELECT id FROM document WHERE status = ?1 AND origin_kind = 'file' AND missing_since IS NULL
             ORDER BY id",
            [status],
            first_column::<DocumentId>,
        )
    }

    /// Best match first, documents whose file is gone left out. The input is
    /// the user's words, not FTS5 syntax: every word is quoted, so all of them
    /// must match and operators are plain text.
    pub fn search_text(&self, words: &str, limit: usize) -> Result<Vec<DocumentId>, IndexError> {
        self.run_text_query(&match_query(words, false), limit)
    }

    /// Like [`Self::search_text`], but the last word only has to begin a word of
    /// the text, so a result is there while the user is still typing.
    pub fn search_text_prefix(
        &self,
        words: &str,
        limit: usize,
    ) -> Result<Vec<DocumentId>, IndexError> {
        self.run_text_query(&match_query(words, true), limit)
    }

    fn run_text_query(&self, query: &str, limit: usize) -> Result<Vec<DocumentId>, IndexError> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let limit_rows = i64::try_from(limit).unwrap_or(i64::MAX);
        self.connection().list(
            "SELECT document_text.rowid FROM document_text
             JOIN document d ON d.id = document_text.rowid
             WHERE document_text MATCH ?1 AND d.missing_since IS NULL AND d.origin_kind = 'file'
             ORDER BY rank LIMIT ?2",
            params![query, limit_rows],
            first_column::<DocumentId>,
        )
    }

    /// A short piece of the text of each document around where `words` match,
    /// the matched words between [`SNIPPET_MARK_START`] and
    /// [`SNIPPET_MARK_END`]. The match is the one of [`Self::search_text_prefix`],
    /// so the marks follow the tokenizer. A document the words do not match has
    /// no entry.
    pub fn text_snippets(
        &self,
        ids: &[DocumentId],
        words: &str,
    ) -> Result<Vec<(DocumentId, String)>, IndexError> {
        let query = match_query(words, true);
        if query.is_empty() || ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut snippets_by_rowid = HashMap::new();
        for chunk in ids.chunks(SNIPPET_IDS_PER_STATEMENT) {
            let marks = vec!["?"; chunk.len()].join(", ");
            let mut statement = self.connection().prepare(&format!(
                "SELECT rowid, snippet(document_text, 0, ?, ?, '…', ?) FROM document_text
                 WHERE document_text MATCH ? AND rowid IN ({marks})"
            ))?;
            let mut values = vec![
                Value::Text(SNIPPET_MARK_START.to_owned()),
                Value::Text(SNIPPET_MARK_END.to_owned()),
                Value::Integer(SNIPPET_WORDS),
                Value::Text(query.clone()),
            ];
            values.extend(chunk.iter().map(|id| Value::Integer(id.get())));
            let rows = statement.query_map(params_from_iter(values), |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (rowid, snippet) = row?;
                snippets_by_rowid.insert(rowid, snippet);
            }
        }
        Ok(ids
            .iter()
            .filter_map(|id| Some((*id, snippets_by_rowid.remove(&id.get())?)))
            .collect())
    }

    /// The full text `set_document_text` stored; `None` when there is none.
    pub fn document_text(&self, id: DocumentId) -> Result<Option<String>, IndexError> {
        self.connection().first(
            "SELECT body FROM document_text WHERE rowid = ?1",
            [id.get()],
            first_column::<String>,
        )
    }

    fn load_document(
        &self,
        sql: &str,
        key: impl rusqlite::ToSql,
    ) -> Result<Option<Document>, IndexError> {
        let Some(mut document) = self.connection().first(sql, [key], read_document)? else {
            return Ok(None);
        };
        document.fields.tags = self.document_tags(document.id.get())?;
        Ok(Some(document))
    }

    pub fn document_tags(&self, id: i64) -> Result<BTreeSet<String>, IndexError> {
        self.connection().list(
            "SELECT t.name FROM document_tag dt JOIN tag t ON t.id = dt.tag_id
             WHERE dt.document_id = ?1 AND dt.automatic = 0",
            [id],
            first_column::<String>,
        )
    }
}

struct StoredFields {
    sender_id: Option<i64>,
    kind_id: Option<i64>,
    date: Option<String>,
    number: Option<String>,
    amount_minor: Option<i64>,
    currency: Option<String>,
    recipient: Option<String>,
}

impl StoredFields {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            sender_id: row.get(0)?,
            kind_id: row.get(1)?,
            date: row.get(2)?,
            number: row.get(3)?,
            amount_minor: row.get(4)?,
            currency: row.get(5)?,
            recipient: row.get(6)?,
        })
    }
}

/// `None` and `Unknown` both leave the field without a row.
fn store_field_origin(
    conn: &Connection,
    id: DocumentId,
    field: Field,
    origin: Option<FieldOrigin>,
) -> Result<(), IndexError> {
    let Some(kind) = origin.as_ref().and_then(FieldOrigin::kind_column) else {
        conn.execute(
            "DELETE FROM document_field_origin WHERE document_id = ?1 AND field = ?2",
            params![id.get(), field.as_str()],
        )?;
        return Ok(());
    };
    let rule_id = origin.as_ref().and_then(FieldOrigin::rule_column);
    let confidence = origin.as_ref().and_then(FieldOrigin::confidence_column);
    conn.execute(
        "INSERT INTO document_field_origin
             (document_id, field, origin, rule_id, confidence)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (document_id, field) DO UPDATE SET
             origin = excluded.origin, rule_id = excluded.rule_id,
             confidence = excluded.confidence",
        params![id.get(), field.as_str(), kind, rule_id, confidence],
    )?;
    Ok(())
}

/// Stores the text and keeps `has_text` in step; the FTS table cannot carry a
/// trigger for it.
pub fn write_document_text(
    conn: &Connection,
    id: DocumentId,
    text: &str,
) -> Result<(), IndexError> {
    conn.execute("DELETE FROM document_text WHERE rowid = ?1", [id.get()])?;
    conn.execute(
        "INSERT INTO document_text (rowid, body) VALUES (?1, ?2)",
        params![id.get(), text],
    )?;
    conn.execute(
        "UPDATE document SET has_text = (trim(?2) <> '') WHERE id = ?1",
        params![id.get(), text],
    )?;
    Ok(())
}

pub fn require_document(conn: &Connection, id: DocumentId) -> Result<(), IndexError> {
    conn.first("SELECT 1 FROM document WHERE id = ?1", [id.get()], |_| {
        Ok::<_, rusqlite::Error>(())
    })?
    .ok_or(IndexError::DocumentNotFound(id))
}

/// Control characters as marks: extracted text practically never holds them,
/// and a stray one only shifts a highlight.
pub const SNIPPET_MARK_START: &str = "\u{2}";
pub const SNIPPET_MARK_END: &str = "\u{3}";

/// Words around the match in a snippet.
const SNIPPET_WORDS: i64 = 12;
/// Well below SQLite's limit of bound values per statement.
const SNIPPET_IDS_PER_STATEMENT: usize = 500;

/// The words as an FTS5 query, each one quoted; with `prefix_last` the last one
/// carries the prefix star. Empty when there is no word.
pub fn match_query(words: &str, prefix_last: bool) -> String {
    let quoted: Vec<String> = words
        .split_whitespace()
        .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
        .collect();
    let last = quoted.len().saturating_sub(1);
    quoted
        .into_iter()
        .enumerate()
        .map(|(at, word)| {
            if prefix_last && at == last {
                format!("{word}*")
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
