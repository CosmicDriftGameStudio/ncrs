//! What the accounts page says about each mail account: how much mail the index holds of it,
//! how much of that Hermes filed and when the sync last ended well.

use chrono::{DateTime, Utc};

use crate::error::IndexError;
use crate::index::Index;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailAccountStats {
    pub account: String,
    /// Mails the server still has.
    pub mails: u64,
    pub with_attachments: u64,
    /// The text of the mails plus the size of their attachments; the raw messages are not
    /// kept, so the text stands in for the size of a mail.
    pub bytes: u64,
    /// Rules that filed mail of the account.
    pub rules: usize,
    /// Files on the disk whose bytes came as an attachment of the account.
    pub filed_files: usize,
    pub last_sync: Option<DateTime<Utc>>,
    pub oldest: Option<DateTime<Utc>>,
}

fn count(index: &Index, sql: &str, account: &str) -> Result<i64, IndexError> {
    Ok(index
        .connection()
        .query_row(sql, [account], |row| row.get::<_, Option<i64>>(0))?
        .unwrap_or(0))
}

fn seconds(index: &Index, sql: &str, account: &str) -> Result<Option<DateTime<Utc>>, IndexError> {
    let found = index
        .connection()
        .query_row(sql, [account], |row| row.get::<_, Option<i64>>(0))?;
    Ok(found.and_then(|value| DateTime::from_timestamp(value, 0)))
}

fn non_negative(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

impl Index {
    /// One entry per account the index holds mail or a sync state of, by account name.
    pub fn mail_account_stats(&self) -> Result<Vec<MailAccountStats>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT account FROM mail_header UNION SELECT account FROM mail_sync_state
             ORDER BY account",
        )?;
        let accounts = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut stats = Vec::new();
        for account_id in accounts {
            let account = account_id.as_str();
            let mails = count(
                self,
                "SELECT COUNT(*) FROM mail_header WHERE account = ?1 AND gone_since IS NULL",
                account,
            )?;
            let with_attachments = count(
                self,
                "SELECT COUNT(DISTINCT m.mail_document_id) FROM mail_attachment m
                 JOIN mail_header h ON h.document_id = m.mail_document_id
                 WHERE h.account = ?1 AND h.gone_since IS NULL",
                account,
            )?;
            let text_bytes = count(
                self,
                "SELECT SUM(LENGTH(t.body)) FROM mail_header h
                 JOIN document_text t ON t.rowid = h.document_id
                 WHERE h.account = ?1 AND h.gone_since IS NULL",
                account,
            )?;
            let attachment_bytes = count(
                self,
                "SELECT SUM(d.file_size) FROM document d WHERE d.id IN (
                     SELECT m.attachment_document_id FROM mail_attachment m
                     JOIN mail_header h ON h.document_id = m.mail_document_id
                     WHERE h.account = ?1 AND h.gone_since IS NULL)",
                account,
            )?;
            let rules = count(
                self,
                "SELECT COUNT(DISTINCT r.rule_id) FROM mail_run_rule r
                 JOIN mail_move m ON m.batch_id = r.batch_id WHERE m.account = ?1",
                account,
            )?;
            let filed_files = count(
                self,
                "SELECT COUNT(DISTINCT f.id) FROM mail_header h
                 JOIN mail_attachment m ON m.mail_document_id = h.document_id
                 JOIN document a ON a.id = m.attachment_document_id
                 JOIN document f ON f.hash = a.hash AND f.origin_kind = 'file'
                 WHERE h.account = ?1",
                account,
            )?;
            stats.push(MailAccountStats {
                account: account.to_owned(),
                mails: non_negative(mails),
                with_attachments: non_negative(with_attachments),
                bytes: non_negative(text_bytes).saturating_add(non_negative(attachment_bytes)),
                rules: usize::try_from(rules).unwrap_or(0),
                filed_files: usize::try_from(filed_files).unwrap_or(0),
                last_sync: seconds(
                    self,
                    "SELECT MAX(synced_at) FROM mail_sync_state WHERE account = ?1",
                    account,
                )?,
                oldest: seconds(
                    self,
                    "SELECT MIN(sent_at) FROM mail_header WHERE account = ?1",
                    account,
                )?,
            });
        }
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;
    use crate::mail::NewMail;
    use crate::model::{ContentHash, MailPlace};
    use crate::test_support::plain_index;
    use crate::MailSyncState;

    fn mail(account: &str, seed: u8, uid: u32, sent_day: u32) -> NewMail {
        NewMail {
            hash: ContentHash([seed; 32]),
            place: MailPlace {
                account: account.to_owned(),
                folder: "INBOX".to_owned(),
                uidvalidity: 1,
                uid,
            },
            message_id: None,
            sender: "ada@example.org".to_owned(),
            recipients: "me@example.org".to_owned(),
            subject: "Invoice".to_owned(),
            sent_at: Some(Utc.with_ymd_and_hms(2026, 5, sent_day, 8, 0, 0).unwrap()),
            flags: String::new(),
            received_at: Utc.with_ymd_and_hms(2026, 5, sent_day, 8, 0, 0).unwrap(),
            text: "Pay".to_owned(),
        }
    }

    #[test]
    fn each_account_is_counted_by_itself() {
        let (_dir, mut index) = plain_index();
        let first = index.insert_mail(&mail("work", 1, 1, 20)).unwrap().id;
        index.insert_mail(&mail("work", 2, 2, 10)).unwrap();
        index.insert_mail(&mail("home", 3, 1, 15)).unwrap();
        index
            .link_attachment(first, "2", "a.pdf", &ContentHash([9; 32]), 500, "text")
            .unwrap();
        index
            .save_mail_sync_state(&MailSyncState {
                account: "work".to_owned(),
                folder: "INBOX".to_owned(),
                uidvalidity: 1,
                last_uid: 2,
                modseq: None,
            })
            .unwrap();

        let stats = index.mail_account_stats().unwrap();
        assert_eq!(
            stats
                .iter()
                .map(|found| found.account.as_str())
                .collect::<Vec<_>>(),
            ["home", "work"]
        );
        let home = &stats[0];
        let work = &stats[1];
        assert_eq!((home.mails, home.with_attachments), (1, 0));
        assert_eq!((work.mails, work.with_attachments), (2, 1));
        assert!(work.bytes >= 500);
        assert_eq!(
            work.oldest,
            Some(Utc.with_ymd_and_hms(2026, 5, 10, 8, 0, 0).unwrap())
        );
        assert!(work.last_sync.is_some());
        assert_eq!(home.last_sync, None);
        assert_eq!((work.rules, work.filed_files), (0, 0));
    }
}
