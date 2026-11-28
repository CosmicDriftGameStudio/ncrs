//! What rule suggestions from past mail read of the index: the mails of an
//! account with their folders and the hash of each attachment, and what the
//! user decided about the suggestions so far.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension as _};

use crate::error::IndexError;
use crate::index::Index;
use crate::model::{
    corrupt, hash_from_column, timestamp_from_column, ContentHash, DocumentId, RuleId,
};

const STATE_TAKEN: &str = "taken";
const STATE_DISMISSED: &str = "dismissed";
const STATE_NEVER: &str = "never";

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSuggestionState {
    /// A rule was made from the suggestion.
    Taken,
    /// Turned down; offered again only when the user asks.
    Dismissed,
    /// Turned down for good and not even listed.
    Never,
}

impl MailSuggestionState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Taken => STATE_TAKEN,
            Self::Dismissed => STATE_DISMISSED,
            Self::Never => STATE_NEVER,
        }
    }

    fn parse(text: &str) -> Result<Self, IndexError> {
        match text {
            STATE_TAKEN => Ok(Self::Taken),
            STATE_DISMISSED => Ok(Self::Dismissed),
            STATE_NEVER => Ok(Self::Never),
            other => Err(corrupt("mail_rule_suggestion.state", other)),
        }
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
        let mut statement = self.connection().prepare(
            "SELECT document_id, sender, subject, sent_at FROM mail_header
             WHERE account = ?1 ORDER BY sent_at IS NULL, sent_at DESC, document_id DESC",
        )?;
        let rows = statement
            .query_map([account], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, sender, subject, sent_at)| {
                Ok(SuggestionMail {
                    id: DocumentId::new(id),
                    sender,
                    subject,
                    sent_at: sent_at
                        .map(|seconds| timestamp_from_column("mail_header.sent_at", seconds))
                        .transpose()?,
                    folders: folders.remove(&id).unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The hash of every attachment of the mails of the account.
    pub fn suggestion_attachments(
        &self,
        account: &str,
    ) -> Result<Vec<MailAttachmentHash>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT a.mail_document_id, a.file_name, d.hash
             FROM mail_attachment a
             JOIN mail_header h ON h.document_id = a.mail_document_id
             JOIN document d ON d.id = a.attachment_document_id
             WHERE h.account = ?1 ORDER BY a.mail_document_id, a.part",
        )?;
        let rows = statement
            .query_map([account], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(mail, file_name, hash)| {
                Ok(MailAttachmentHash {
                    mail: DocumentId::new(mail),
                    file_name,
                    hash: hash_from_column(&hash)?,
                })
            })
            .collect()
    }

    /// What the user decided about suggestions, newest first.
    pub fn mail_suggestion_records(&self) -> Result<Vec<MailSuggestionRecord>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT account, sender, name, state, rule_id, decided_at
             FROM mail_rule_suggestion ORDER BY decided_at DESC, account, sender",
        )?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(account, sender, name, state, rule, decided_at)| {
                Ok(MailSuggestionRecord {
                    key: MailSuggestionKey { account, sender },
                    name,
                    state: MailSuggestionState::parse(&state)?,
                    rule: rule.map(RuleId::new),
                    decided_at: timestamp_from_column(
                        "mail_rule_suggestion.decided_at",
                        decided_at,
                    )?,
                })
            })
            .collect()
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
                state.as_str(),
                rule.map(RuleId::get),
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
        let state: Option<String> = self
            .connection()
            .query_row(
                "SELECT state FROM mail_rule_suggestion WHERE account = ?1 AND sender = ?2",
                params![key.account, key.sender],
                |row| row.get(0),
            )
            .optional()?;
        state.as_deref().map(MailSuggestionState::parse).transpose()
    }
}
