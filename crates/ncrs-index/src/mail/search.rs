use rusqlite::params_from_iter;
use rusqlite::types::Value;

use super::types::{MailHit, MailQuery};
use crate::documents::match_query;
use crate::error::IndexError;
use crate::index::Index;
use crate::model::{timestamp_from_column, DocumentId};

struct HitRow {
    id: i64,
    account: String,
    folder: Option<String>,
    sender: String,
    subject: String,
    sent_at: Option<i64>,
    gone_since: Option<i64>,
}

impl HitRow {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            account: row.get(1)?,
            folder: row.get(2)?,
            sender: row.get(3)?,
            subject: row.get(4)?,
            sent_at: row.get(5)?,
            gone_since: row.get(6)?,
        })
    }

    fn into_hit(self) -> Result<MailHit, IndexError> {
        Ok(MailHit {
            id: DocumentId::new(self.id),
            account: self.account,
            folder: self.folder.unwrap_or_default(),
            sender: self.sender,
            subject: self.subject,
            sent_at: self
                .sent_at
                .map(|seconds| timestamp_from_column("mail_header.sent_at", seconds))
                .transpose()?,
            gone_since: self
                .gone_since
                .map(|seconds| timestamp_from_column("mail_header.gone_since", seconds))
                .transpose()?,
            snippet: None,
        })
    }
}

impl Index {
    /// The mails whose subject, sender or text have all the words, newest
    /// first. Never a file: files are asked for by their own queries.
    pub fn search_mails(&self, query: &MailQuery) -> Result<Vec<MailHit>, IndexError> {
        let words = match_query(&query.text, true);
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let mut conditions = vec![
            "h.document_id IN (SELECT rowid FROM document_text WHERE document_text MATCH ?)"
                .to_owned(),
        ];
        let mut values = vec![Value::Text(words)];
        if let Some(account) = &query.account {
            conditions.push("h.account = ?".to_owned());
            values.push(Value::Text(account.clone()));
        }
        // The placeholders of the folder pick come first: it is in the select list.
        let mut folder_pick = "SELECT MIN(l.folder) FROM mail_location l
             WHERE l.document_id = h.document_id"
            .to_owned();
        let mut folder_values = Vec::new();
        if let Some(folder) = &query.folder {
            folder_pick.push_str(" AND l.folder = ?");
            folder_values.push(Value::Text(folder.clone()));
            conditions.push(
                "EXISTS (SELECT 1 FROM mail_location l
                         WHERE l.document_id = h.document_id AND l.folder = ?)"
                    .to_owned(),
            );
            values.push(Value::Text(folder.clone()));
        }
        folder_values.extend(values);
        folder_values.push(Value::Integer(
            i64::try_from(query.limit).unwrap_or(i64::MAX),
        ));
        let sql = format!(
            "SELECT h.document_id, h.account, ({folder_pick}), h.sender, h.subject,
                    h.sent_at, h.gone_since
             FROM mail_header h
             WHERE {}
             ORDER BY h.sent_at IS NULL, h.sent_at DESC, h.document_id DESC
             LIMIT ?",
            conditions.join(" AND ")
        );
        let mut statement = self.connection().prepare(&sql)?;
        let rows = statement
            .query_map(params_from_iter(folder_values), HitRow::read)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut hits = rows
            .into_iter()
            .map(HitRow::into_hit)
            .collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<DocumentId> = hits.iter().map(|hit| hit.id).collect();
        let mut snippets: std::collections::HashMap<DocumentId, String> =
            self.text_snippets(&ids, &query.text)?.into_iter().collect();
        for hit in &mut hits {
            hit.snippet = snippets.remove(&hit.id);
        }
        Ok(hits)
    }
}
