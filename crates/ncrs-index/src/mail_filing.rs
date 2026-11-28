//! What filing a mail leaves in the index besides the journal of the files:
//! the hash of an attachment, whether a run ran by itself, and the moves of
//! mails to another folder, which taking the run back reverses.

use chrono::Utc;
use rusqlite::{params, OptionalExtension as _};

use crate::error::IndexError;
use crate::index::Index;
use crate::model::{hash_from_column, BatchId, ContentHash, DocumentId, MailPlace, RuleId};

/// A move to record; the place after it is known when the server told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMailMove {
    /// The first batch of the run.
    pub batch: BatchId,
    pub mail: DocumentId,
    pub account: String,
    pub from_folder: String,
    pub to_folder: String,
    pub to: Option<MailPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailMove {
    pub id: i64,
    pub mail: DocumentId,
    pub account: String,
    pub from_folder: String,
    pub to_folder: String,
    pub to: Option<MailPlace>,
    /// The mail was moved back by an undo.
    pub is_undone: bool,
}

impl Index {
    /// The hash of an attachment document, which the readers of files do not
    /// return; `None` for an id that is no attachment.
    pub fn attachment_hash(
        &self,
        attachment: DocumentId,
    ) -> Result<Option<ContentHash>, IndexError> {
        let bytes: Option<Vec<u8>> = self
            .connection()
            .query_row(
                "SELECT hash FROM document WHERE id = ?1 AND origin_kind = 'attachment'",
                [attachment.get()],
                |row| row.get(0),
            )
            .optional()?;
        bytes.as_deref().map(hash_from_column).transpose()
    }

    /// Marks the batch as one of a mail run and whether that ran by itself.
    pub fn record_mail_run(&self, batch: BatchId, automatic: bool) -> Result<(), IndexError> {
        self.connection().execute(
            "INSERT INTO mail_run (batch_id, automatic) VALUES (?1, ?2)
             ON CONFLICT (batch_id) DO UPDATE SET automatic = excluded.automatic",
            params![batch.get(), automatic],
        )?;
        Ok(())
    }

    /// `None` for a batch that is no part of a mail run.
    pub fn mail_run_is_automatic(&self, batch: BatchId) -> Result<Option<bool>, IndexError> {
        Ok(self
            .connection()
            .query_row(
                "SELECT automatic FROM mail_run WHERE batch_id = ?1",
                [batch.get()],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// The rules whose rows the run that began with `batch` filed.
    pub fn record_mail_run_rules(
        &self,
        batch: BatchId,
        rules: &[RuleId],
    ) -> Result<(), IndexError> {
        for rule in rules {
            self.connection().execute(
                "INSERT OR IGNORE INTO mail_run_rule (batch_id, rule_id) VALUES (?1, ?2)",
                params![batch.get(), rule.get()],
            )?;
        }
        Ok(())
    }

    /// The rules recorded for the run that began with `batch`; a rule removed
    /// since is not among them.
    pub fn mail_run_rules(&self, batch: BatchId) -> Result<Vec<RuleId>, IndexError> {
        let mut statement = self
            .connection()
            .prepare("SELECT rule_id FROM mail_run_rule WHERE batch_id = ?1 ORDER BY rule_id")?;
        let rules = statement
            .query_map([batch.get()], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rules.into_iter().map(RuleId::new).collect())
    }

    pub fn record_mail_move(&self, moved: &NewMailMove) -> Result<i64, IndexError> {
        let (uidvalidity, uid) = moved.to.as_ref().map_or((None, None), |place| {
            (Some(place.uidvalidity), Some(place.uid))
        });
        self.connection().execute(
            "INSERT INTO mail_move (batch_id, mail_document_id, account, from_folder, to_folder,
                                    to_uidvalidity, to_uid)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                moved.batch.get(),
                moved.mail.get(),
                moved.account,
                moved.from_folder,
                moved.to_folder,
                uidvalidity,
                uid
            ],
        )?;
        Ok(self.connection().last_insert_rowid())
    }

    /// The moves of the run that began with `batch`, in the order they were made.
    pub fn mail_moves_of(&self, batch: BatchId) -> Result<Vec<MailMove>, IndexError> {
        let mut statement = self.connection().prepare(
            "SELECT id, mail_document_id, account, from_folder, to_folder,
                    to_uidvalidity, to_uid, moved_back_at
             FROM mail_move WHERE batch_id = ?1 ORDER BY id",
        )?;
        let moves = statement
            .query_map([batch.get()], |row| {
                let account: String = row.get(2)?;
                let to_folder: String = row.get(4)?;
                let uidvalidity: Option<u32> = row.get(5)?;
                let uid: Option<u32> = row.get(6)?;
                let to = uidvalidity.zip(uid).map(|(validity, number)| MailPlace {
                    account: account.clone(),
                    folder: to_folder.clone(),
                    uidvalidity: validity,
                    uid: number,
                });
                Ok(MailMove {
                    id: row.get(0)?,
                    mail: DocumentId::new(row.get(1)?),
                    account,
                    from_folder: row.get(3)?,
                    to_folder,
                    to,
                    is_undone: row.get::<_, Option<i64>>(7)?.is_some(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(moves)
    }

    pub fn mark_mail_move_undone(&self, id: i64) -> Result<(), IndexError> {
        self.connection().execute(
            "UPDATE mail_move SET moved_back_at = ?2 WHERE id = ?1",
            params![id, Utc::now().timestamp()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone as _, Utc};

    use super::*;
    use crate::journal::{BatchKind, Transfer};
    use crate::mail::NewMail;
    use crate::test_support::plain_index;

    fn place(folder: &str, uid: u32) -> MailPlace {
        MailPlace {
            account: "work".to_owned(),
            folder: folder.to_owned(),
            uidvalidity: 7,
            uid,
        }
    }

    fn a_mail(index: &mut Index) -> DocumentId {
        let mail = NewMail {
            hash: ContentHash([5; 32]),
            place: place("INBOX", 1),
            message_id: None,
            sender: "ada@example.org".to_owned(),
            recipients: "me@example.org".to_owned(),
            subject: "Invoice".to_owned(),
            sent_at: None,
            flags: String::new(),
            received_at: Utc.with_ymd_and_hms(2026, 5, 20, 8, 0, 0).unwrap(),
            text: "Pay".to_owned(),
        };
        index.insert_mail(&mail).unwrap().id
    }

    #[test]
    fn an_attachment_has_a_hash_and_a_mail_has_none() {
        let (_dir, mut index) = plain_index();
        let mail = a_mail(&mut index);
        let hash = ContentHash([9; 32]);
        let attachment = index
            .link_attachment(mail, "2", "a.pdf", &hash, 3, "text")
            .unwrap();
        assert_eq!(index.attachment_hash(attachment).unwrap(), Some(hash));
        assert_eq!(index.attachment_hash(mail).unwrap(), None);
    }

    #[test]
    fn a_run_is_marked_and_its_moves_are_listed_until_they_are_undone() {
        let (_dir, mut index) = plain_index();
        let mail = a_mail(&mut index);
        let batch = index
            .begin_named_batch(BatchKind::Hermes, "mail", Transfer::Copy)
            .unwrap();
        let other = index.begin_batch(BatchKind::Filing).unwrap();
        assert_eq!(index.mail_run_is_automatic(batch).unwrap(), None);
        index.record_mail_run(batch, true).unwrap();
        assert_eq!(index.mail_run_is_automatic(batch).unwrap(), Some(true));

        let moved = NewMailMove {
            batch,
            mail,
            account: "work".to_owned(),
            from_folder: "INBOX".to_owned(),
            to_folder: "Filed".to_owned(),
            to: Some(place("Filed", 4)),
        };
        let id = index.record_mail_move(&moved).unwrap();
        index
            .record_mail_move(&NewMailMove { to: None, ..moved })
            .unwrap();

        let listed = index.mail_moves_of(batch).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].to, Some(place("Filed", 4)));
        assert_eq!(listed[1].to, None);
        assert!(listed.iter().all(|found| !found.is_undone));
        assert!(index.mail_moves_of(other).unwrap().is_empty());

        index.mark_mail_move_undone(id).unwrap();
        let after = index.mail_moves_of(batch).unwrap();
        assert!(after[0].is_undone && !after[1].is_undone);
    }

    #[test]
    fn the_rules_of_a_run_are_kept_once_each() {
        let (_dir, mut index) = plain_index();
        let batch = index
            .begin_named_batch(BatchKind::Hermes, "mail", Transfer::Copy)
            .unwrap();
        let rule = index
            .create_rule(&crate::test_support::rule_spec())
            .unwrap();
        assert!(index.mail_run_rules(batch).unwrap().is_empty());
        index.record_mail_run_rules(batch, &[rule, rule]).unwrap();
        assert_eq!(index.mail_run_rules(batch).unwrap(), vec![rule]);
    }
}
