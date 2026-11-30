use std::path::PathBuf;

use rusqlite::params_from_iter;
use rusqlite::types::Value;

use super::types::{MailHit, MailQuery, MailRecognised};
use crate::documents::match_query;
use crate::error::IndexError;
use crate::index::Index;
use crate::model::{
    currency_from_column, date_from_column, timestamp_from_column, Amount, DocumentId,
};

struct HitRow {
    id: i64,
    account: String,
    folder: Option<String>,
    sender: String,
    subject: String,
    sent_at: Option<i64>,
    gone_since: Option<i64>,
    size: Option<i64>,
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
            size: row.get(7)?,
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
            size: self.size.and_then(|bytes| u64::try_from(bytes).ok()),
            tags: Vec::new(),
            attachment_names: Vec::new(),
            filed_to: None,
            recognised: None,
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
                    h.sent_at, h.gone_since,
                    COALESCE(d.file_size, (SELECT SUM(ad.file_size) FROM mail_attachment ma
                                           JOIN document ad ON ad.id = ma.attachment_document_id
                                           WHERE ma.mail_document_id = h.document_id))
             FROM mail_header h
             JOIN document d ON d.id = h.document_id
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
            self.read_attachments_into(hit)?;
            hit.tags = self.attachment_tags(hit.id)?;
        }
        Ok(hits)
    }

    /// The tags of the attachments, set by Hermes first, then by the user.
    fn attachment_tags(&self, mail: DocumentId) -> Result<Vec<String>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT t.name
             FROM mail_attachment a
             JOIN document_tag dt ON dt.document_id = a.attachment_document_id
             JOIN tag t ON t.id = dt.tag_id
             WHERE a.mail_document_id = ?1
             GROUP BY t.name
             ORDER BY MAX(dt.automatic) DESC, t.name",
        )?;
        let names = statement
            .query_map([mail.get()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(names)
    }

    /// Fills the attachment names, where they were filed to and what Hermes
    /// recognised on them.
    fn read_attachments_into(&self, hit: &mut MailHit) -> Result<(), IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT a.file_name, k.name, d.amount_minor, d.currency, d.document_date,
                    (SELECT i.to_path FROM execution_item i
                     WHERE i.document_id = a.attachment_document_id AND i.state = 'moved'
                     ORDER BY i.batch_id DESC LIMIT 1)
             FROM mail_attachment a
             JOIN document d ON d.id = a.attachment_document_id
             LEFT JOIN document_kind k ON k.id = d.kind_id
             WHERE a.mail_document_id = ?1
             ORDER BY a.part",
        )?;
        let rows = statement
            .query_map([hit.id.get()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (name, kind, minor_units, currency, date, filed_to) in rows {
            hit.attachment_names.push(name);
            if hit.filed_to.is_none() {
                hit.filed_to = filed_to.map(PathBuf::from);
            }
            if hit.recognised.is_some() {
                continue;
            }
            let amount = match (minor_units, currency) {
                (Some(minor), Some(code)) => Some(Amount {
                    minor_units: minor,
                    currency: currency_from_column(&code)?,
                }),
                _ => None,
            };
            let parsed_date = date.as_deref().map(date_from_column).transpose()?;
            if kind.is_some() || amount.is_some() || parsed_date.is_some() {
                hit.recognised = Some(MailRecognised {
                    kind,
                    amount,
                    date: parsed_date,
                });
            }
        }
        Ok(())
    }
}
