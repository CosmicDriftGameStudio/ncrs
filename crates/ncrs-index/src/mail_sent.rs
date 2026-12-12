//! What went out by mail: the files with their recipient, and the addresses the
//! user already got mail from, offered while writing the "An" field.

use std::collections::HashMap;
use std::path::PathBuf;

use rusqlite::params;

use crate::error::IndexError;
use crate::index::Index;
use crate::model::DocumentId;

/// One address the form offers, summed over the senders of the indexed mails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressSuggestion {
    pub name: Option<String>,
    pub address: String,
    pub mails: u64,
}

/// `Name <a@b>`, `"Name" <a@b>` or a bare address, as the sync stored the sender.
fn split_sender(sender: &str) -> Option<(Option<String>, String)> {
    let trimmed = sender.trim();
    if let (Some(open), Some(close)) = (trimmed.rfind('<'), trimmed.rfind('>')) {
        if open < close {
            let address = trimmed.get(open + 1..close)?.trim().to_owned();
            let name = trimmed
                .get(..open)?
                .trim()
                .trim_matches('"')
                .trim()
                .to_owned();
            return Some((Some(name).filter(|shown| !shown.is_empty()), address))
                .filter(|(_name, found)| found.contains('@'));
        }
    }
    trimmed.contains('@').then(|| (None, trimmed.to_owned()))
}

impl Index {
    /// Remembers, per file that is indexed, who got it, when and with which mail account
    /// (`MailAccount.id`). A path the index does not know is skipped; the entry of an earlier
    /// send is replaced.
    pub fn record_sent_files(
        &self,
        account: &str,
        sent: &[(PathBuf, String, i64)],
    ) -> Result<(), IndexError> {
        for (path, recipient, at) in sent {
            let Some(document) = self.document_by_path(path)? else {
                continue;
            };
            self.connection().execute(
                "INSERT INTO sent_by_mail (document_id, recipient, sent_at, account) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (document_id) DO UPDATE SET
                     recipient = excluded.recipient, sent_at = excluded.sent_at,
                     account = excluded.account",
                params![document.id.get(), recipient, at, account],
            )?;
        }
        Ok(())
    }

    pub fn sent_by_mail(
        &self,
        document: DocumentId,
    ) -> Result<Option<(String, i64, Option<String>)>, IndexError> {
        let found = self.connection().query_row(
            "SELECT recipient, sent_at, account FROM sent_by_mail WHERE document_id = ?1",
            [document.get()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        );
        match found {
            Ok(entry) => Ok(Some(entry)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The senders of indexed mails whose name or address contains `prefix`
    /// (case-insensitive), the one with most mails first. A blank prefix finds nothing.
    pub fn address_suggestions(
        &self,
        prefix: &str,
        limit: usize,
    ) -> Result<Vec<AddressSuggestion>, IndexError> {
        let wanted = prefix.trim().to_lowercase();
        if wanted.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let mut statement = self
            .connection()
            .prepare("SELECT sender, count(*) FROM mail_header GROUP BY sender")?;
        let senders = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut by_address: HashMap<String, AddressSuggestion> = HashMap::new();
        for (sender, count) in senders {
            let Some((name, address)) = split_sender(&sender) else {
                continue;
            };
            let shown_name = name.as_deref().unwrap_or_default().to_lowercase();
            if !address.to_lowercase().contains(&wanted) && !shown_name.contains(&wanted) {
                continue;
            }
            let mails = u64::try_from(count).unwrap_or(0);
            let lowered = address.to_lowercase();
            let entry = by_address
                .entry(lowered.clone())
                .or_insert_with(|| AddressSuggestion {
                    name: name.clone(),
                    address: lowered,
                    mails: 0,
                });
            entry.mails += mails;
            if entry.name.is_none() {
                entry.name = name;
            }
        }
        let mut suggestions: Vec<AddressSuggestion> = by_address.into_values().collect();
        suggestions.sort_by(|left, right| {
            right
                .mails
                .cmp(&left.mails)
                .then_with(|| left.address.cmp(&right.address))
        });
        suggestions.truncate(limit);
        Ok(suggestions)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone as _, Utc};

    use super::*;
    use crate::mail::NewMail;
    use crate::model::{ContentHash, MailPlace};
    use crate::test_support::{new_document, plain_index};

    fn mail_from(seed: u8, sender: &str) -> NewMail {
        NewMail {
            hash: ContentHash([seed; 32]),
            place: MailPlace {
                account: "work".to_owned(),
                folder: "INBOX".to_owned(),
                uidvalidity: 1,
                uid: u32::from(seed),
            },
            message_id: None,
            references: Vec::new(),
            sender: sender.to_owned(),
            recipients: "me@example.org".to_owned(),
            subject: "Hello".to_owned(),
            sent_at: None,
            flags: String::new(),
            received_at: Utc.with_ymd_and_hms(2026, 5, 20, 8, 0, 0).unwrap(),
            text: "text".to_owned(),
        }
    }

    #[test]
    fn suggestions_come_most_mails_first_and_one_address_counts_once() {
        let (_dir, mut index) = plain_index();
        let senders = [
            "Lange Steuerbüro <lange@example.org>",
            "lange@example.org",
            "\"Lange Steuerbüro\" <LANGE@example.org>",
            "Lena Lang <lena@example.org>",
            "Bob <bob@example.org>",
        ];
        for (seed, sender) in (1..).zip(senders) {
            index.insert_mail(&mail_from(seed, sender)).unwrap();
        }

        let found = index.address_suggestions("lang", 10).unwrap();

        let shown: Vec<(Option<&str>, &str, u64)> = found
            .iter()
            .map(|entry| (entry.name.as_deref(), entry.address.as_str(), entry.mails))
            .collect();
        assert_eq!(
            shown,
            [
                (Some("Lange Steuerbüro"), "lange@example.org", 3),
                (Some("Lena Lang"), "lena@example.org", 1),
            ]
        );
        assert_eq!(index.address_suggestions("lang", 1).unwrap().len(), 1);
        assert!(index.address_suggestions("  ", 10).unwrap().is_empty());
    }

    #[test]
    fn sent_files_are_remembered_per_indexed_file_and_the_last_send_wins() {
        let (_dir, index) = plain_index();
        let document = new_document(3);
        let path = document.path.clone();
        let id = index.insert_document(&document).unwrap();

        index
            .record_sent_files(
                "privat@outlook.de",
                &[
                    (path.clone(), "Lange <lange@example.org>".to_owned(), 100),
                    (PathBuf::from("not/indexed.pdf"), "x".to_owned(), 100),
                ],
            )
            .unwrap();
        assert_eq!(
            index.sent_by_mail(id).unwrap(),
            Some((
                "Lange <lange@example.org>".to_owned(),
                100,
                Some("privat@outlook.de".to_owned())
            ))
        );

        index
            .record_sent_files("name.privat@gmail.com", &[(path, "Bob".to_owned(), 200)])
            .unwrap();
        assert_eq!(
            index.sent_by_mail(id).unwrap(),
            Some((
                "Bob".to_owned(),
                200,
                Some("name.privat@gmail.com".to_owned())
            ))
        );
        assert_eq!(index.sent_by_mail(DocumentId::new(999)).unwrap(), None);
    }
}
