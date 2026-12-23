//! What rule suggestions from past mail read of the index: the mails of an
//! account with their folders and the hash of each attachment, and what the
//! user decided about the suggestions so far.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rusqlite::params;

use crate::error::IndexError;
use crate::index::Index;
use crate::model::{timestamp_from_column, ContentHash, DocumentId, RuleId};
use crate::rows::{first_column, Rows as _};

/// A mail as the suggestions group them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionMail {
    pub id: DocumentId,
    pub sender: String,
    pub subject: String,
    pub sent_at: Option<DateTime<Utc>>,
    /// Every folder the mail has a place in, in name order.
    pub folders: Vec<String>,
}

/// One attachment of a mail: its name and the hash of its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailAttachmentHash {
    pub mail: DocumentId,
    pub file_name: String,
    pub hash: ContentHash,
}

/// What a decision is about: the mails of one sender in one account.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MailSuggestionKey {
    pub account: String,
    /// The lower-cased address.
    pub sender: String,
}

stored_word! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MailSuggestionState in "mail_rule_suggestion.state" {
        /// A rule was made from the suggestion.
        Taken => "taken",
        /// Turned down; offered again only when the user asks.
        Dismissed => "dismissed",
        /// Turned down for good and not even listed.
        Never => "never",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSuggestionRecord {
    pub key: MailSuggestionKey,
    pub name: String,
    pub state: MailSuggestionState,
    /// The rule a taken suggestion made, while it exists.
    pub rule: Option<RuleId>,
    pub decided_at: DateTime<Utc>,
}

impl Index {
    /// Every mail of the account, with its folders; gone mails included, they
    /// were filed as well.
    pub fn suggestion_mails(&self, account: &str) -> Result<Vec<SuggestionMail>, IndexError> {
        let mut folders: HashMap<i64, Vec<String>> = HashMap::new();
        let mut places = self.connection().prepare(
            "SELECT document_id, folder FROM mail_location WHERE account = ?1
             ORDER BY folder",
        )?;
        for row in places.query_map([account], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })? {
            let (mail, folder) = row?;
            let list = folders.entry(mail).or_default();
            if !list.contains(&folder) {
                list.push(folder);
            }
        }
        self.connection().list(
            "SELECT document_id, sender, subject, sent_at FROM mail_header
             WHERE account = ?1 ORDER BY sent_at IS NULL, sent_at DESC, document_id DESC",
            [account],
            |row| {
                let id: DocumentId = row.get(0)?;
                Ok::<_, IndexError>(SuggestionMail {
                    id,
                    sender: row.get(1)?,
                    subject: row.get(2)?,
                    sent_at: row
                        .get::<_, Option<i64>>(3)?
                        .map(|seconds| timestamp_from_column("mail_header.sent_at", seconds))
                        .transpose()?,
                    folders: folders.remove(&id.get()).unwrap_or_default(),
                })
            },
        )
    }

    /// The hash of every attachment of the mails of the account.
    pub fn suggestion_attachments(
        &self,
        account: &str,
    ) -> Result<Vec<MailAttachmentHash>, IndexError> {
        self.connection().list(
            "SELECT a.mail_document_id, a.file_name, d.hash
             FROM mail_attachment a
             JOIN mail_header h ON h.document_id = a.mail_document_id
             JOIN document d ON d.id = a.attachment_document_id
             WHERE h.account = ?1 ORDER BY a.mail_document_id, a.part",
            [account],
            |row| {
                Ok::<_, rusqlite::Error>(MailAttachmentHash {
                    mail: row.get(0)?,
                    file_name: row.get(1)?,
                    hash: row.get(2)?,
                })
            },
        )
    }

    /// What the user decided about suggestions, newest first.
    pub fn mail_suggestion_records(&self) -> Result<Vec<MailSuggestionRecord>, IndexError> {
        self.connection().list(
            "SELECT account, sender, name, state, rule_id, decided_at
             FROM mail_rule_suggestion ORDER BY decided_at DESC, account, sender",
            [],
            |row| {
                Ok::<_, IndexError>(MailSuggestionRecord {
                    key: MailSuggestionKey {
                        account: row.get(0)?,
                        sender: row.get(1)?,
                    },
                    name: row.get(2)?,
                    state: row.get(3)?,
                    rule: row.get(4)?,
                    decided_at: timestamp_from_column(
                        "mail_rule_suggestion.decided_at",
                        row.get(5)?,
                    )?,
                })
            },
        )
    }

    /// Remembers the decision; an earlier one for the same sender is replaced.
    pub fn set_mail_suggestion_state(
        &self,
        key: &MailSuggestionKey,
        name: &str,
        state: MailSuggestionState,
        rule: Option<RuleId>,
    ) -> Result<(), IndexError> {
        self.connection().execute(
            "INSERT INTO mail_rule_suggestion (account, sender, name, state, rule_id, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (account, sender) DO UPDATE SET name = excluded.name,
                 state = excluded.state, rule_id = excluded.rule_id,
                 decided_at = excluded.decided_at",
            params![
                key.account,
                key.sender,
                name,
                state,
                rule,
                Utc::now().timestamp()
            ],
        )?;
        Ok(())
    }

    /// "Wieder vorschlagen": the sender is offered again. `false` when there
    /// was no decision.
    pub fn forget_mail_suggestion(&self, key: &MailSuggestionKey) -> Result<bool, IndexError> {
        let removed = self.connection().execute(
            "DELETE FROM mail_rule_suggestion WHERE account = ?1 AND sender = ?2",
            params![key.account, key.sender],
        )?;
        Ok(removed > 0)
    }

    /// The decision about one sender, if there is one.
    pub fn mail_suggestion_state(
        &self,
        key: &MailSuggestionKey,
    ) -> Result<Option<MailSuggestionState>, IndexError> {
        self.connection().first(
            "SELECT state FROM mail_rule_suggestion WHERE account = ?1 AND sender = ?2",
            params![key.account, key.sender],
            first_column,
        )
    }
}
