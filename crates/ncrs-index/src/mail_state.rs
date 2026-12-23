//! What the index knows about a mail beyond its header: the file its attachment became,
//! the run that filed it and the mails the same sender wrote before.

use rusqlite::params;

use crate::error::IndexError;
use crate::index::Index;
use crate::mail::MailHeader;
use crate::model::{Document, DocumentId, RuleId};
use crate::rows::{first_column, Rows as _};

/// The newest run that moved a mail, as far as the index recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFilingRun {
    /// Unix seconds the run began.
    pub started_at: i64,
    /// `None` for a run that did not record whether it ran by itself.
    pub automatic: Option<bool>,
    /// The first rule the run recorded; `None` when it filed without one or the rule is gone.
    pub rule: Option<RuleId>,
    /// The name the user gave that rule.
    pub rule_name: Option<String>,
    pub to_folder: String,
}

impl Index {
    /// The file of the disk that has the bytes of the attachment document, when one was filed.
    pub fn filed_copy_of_attachment(
        &self,
        attachment: DocumentId,
    ) -> Result<Option<Document>, IndexError> {
        let file = self.connection().first(
            "SELECT f.id FROM document f
                 JOIN document a ON a.hash = f.hash AND a.origin_kind = 'attachment'
                 WHERE a.id = ?1 AND f.origin_kind = 'file' AND f.missing_since IS NULL
                 ORDER BY f.id LIMIT 1",
            [attachment.get()],
            first_column::<DocumentId>,
        )?;
        match file {
            Some(id) => self.document(id),
            None => Ok(None),
        }
    }

    /// The newest run of the filing that moved `mail` to another folder and was not taken back.
    pub fn latest_filing_run_of_mail(
        &self,
        mail: DocumentId,
    ) -> Result<Option<MailFilingRun>, IndexError> {
        let found = self.connection().first(
            "SELECT batch_id, to_folder FROM mail_move
                 WHERE mail_document_id = ?1 AND moved_back_at IS NULL
                 ORDER BY id DESC LIMIT 1",
            [mail.get()],
            |row| Ok::<_, rusqlite::Error>((row.get(0)?, row.get(1)?)),
        )?;
        let Some((batch, to_folder)) = found else {
            return Ok(None);
        };
        let Some(info) = self.batch_info(batch)? else {
            return Ok(None);
        };
        let rule = self.mail_run_rules(batch)?.into_iter().next();
        let rule_name = match rule {
            Some(id) => self.rule(id)?.and_then(|stored| stored.spec.name),
            None => None,
        };
        Ok(Some(MailFilingRun {
            started_at: info.started_at,
            automatic: self.mail_run_is_automatic(batch)?,
            rule,
            rule_name,
            to_folder,
        }))
    }

    /// The newest mails `sender` wrote besides `except`, at most `limit`.
    pub fn earlier_mails_from(
        &self,
        sender: &str,
        except: DocumentId,
        limit: usize,
    ) -> Result<Vec<MailHeader>, IndexError> {
        let ids: Vec<DocumentId> = self.connection().list(
            "SELECT document_id FROM mail_header
             WHERE sender = ?1 AND document_id <> ?2
             ORDER BY sent_at IS NULL, sent_at DESC, document_id DESC LIMIT ?3",
            params![
                sender,
                except.get(),
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
            first_column,
        )?;
        let mut found = Vec::new();
        for id in ids {
            if let Some(header) = self.mail_header(id)? {
                found.push(header);
            }
        }
        Ok(found)
    }
}
