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
    /// The part of `bytes` that is the text of the mails.
    pub text_bytes: u64,
    /// The part of `bytes` that is the size of the attachments.
    pub attachment_bytes: u64,
    /// The folders the server listed at the last sign-in, with the mails of each; empty until the
    /// first sync listed them.
    pub folders: Vec<MailFolderStat>,
    /// Rules that filed mail of the account.
    pub rules: usize,
    /// Files on the disk whose bytes came as an attachment of the account.
    pub filed_files: usize,
    pub last_sync: Option<DateTime<Utc>>,
    pub oldest: Option<DateTime<Utc>>,
}

/// One folder the server lists, and how many of its mails the index holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFolderStat {
    /// What the server calls the folder.
    pub name: String,
    /// What the user reads.
    pub label: String,
    pub mails: u64,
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
    /// Remembers the folders the server lists for `account`, replacing the earlier list.
    /// Each entry is the server's name and the name to show.
    pub fn save_mail_server_folders(
        &self,
        account: &str,
        folders: &[(String, String)],
    ) -> Result<(), IndexError> {
        let tx = self.connection().unchecked_transaction()?;
        tx.execute(
            "DELETE FROM mail_server_folder WHERE account = ?1",
            [account],
        )?;
        for (name, label) in folders {
            tx.execute(
                "INSERT OR REPLACE INTO mail_server_folder (account, name, label)
                 VALUES (?1, ?2, ?3)",
                (account, name, label),
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The folders last saved for `account`, each as the server's name and the name to show.
    pub fn mail_server_folders(&self, account: &str) -> Result<Vec<(String, String)>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT name, label FROM mail_server_folder WHERE account = ?1 ORDER BY name",
        )?;
        let folders = statement
            .query_map([account], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(folders)
    }

    fn mail_folder_stats(&self, account: &str) -> Result<Vec<MailFolderStat>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT f.name, f.label, (
                 SELECT COUNT(DISTINCT l.document_id) FROM mail_location l
                 JOIN mail_header h ON h.document_id = l.document_id
                 WHERE l.account = f.account AND l.folder = f.name AND h.gone_since IS NULL)
             FROM mail_server_folder f WHERE f.account = ?1 ORDER BY f.label COLLATE NOCASE",
        )?;
        let folders = statement
            .query_map([account], |row| {
                Ok(MailFolderStat {
                    name: row.get(0)?,
                    label: row.get(1)?,
                    mails: non_negative(row.get::<_, i64>(2)?),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(folders)
    }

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
                text_bytes: non_negative(text_bytes),
                attachment_bytes: non_negative(attachment_bytes),
                folders: self.mail_folder_stats(account)?,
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
            references: Vec::new(),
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
                since_months: None,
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

    #[test]
    fn the_server_folder_list_is_kept_with_the_mails_each_holds() {
        let (_dir, mut index) = plain_index();
        index.insert_mail(&mail("work", 1, 1, 20)).unwrap();
        let listed = [
            ("INBOX".to_owned(), "Posteingang".to_owned()),
            ("Archiv".to_owned(), "Archiv".to_owned()),
        ];
        index.save_mail_server_folders("work", &listed).unwrap();
        let found = index.mail_account_stats().unwrap();
        let folders = &found[0].folders;
        assert_eq!(folders.len(), 2);
        assert_eq!((folders[0].label.as_str(), folders[0].mails), ("Archiv", 0));
        assert_eq!(
            (folders[1].label.as_str(), folders[1].mails),
            ("Posteingang", 1)
        );
        index
            .save_mail_server_folders("work", &listed[..1])
            .unwrap();
        assert_eq!(index.mail_account_stats().unwrap()[0].folders.len(), 1);
    }
}
