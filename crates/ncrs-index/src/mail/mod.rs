//! Mails and the text of their attachments as documents of their own origin.
//! They never show up in the readers of files: those filter on
//! `origin_kind = 'file'`.

use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, Row};

use crate::documents::write_document_text;
use crate::error::IndexError;
use crate::index::Index;
use crate::model::{
    corrupt, timestamp_from_column, ContentHash, DocumentId, MailPlace, MailSyncState,
};
use crate::query_hit::MailOrigin;
use crate::rows::{first_column, Rows as _};

mod search;
mod types;
pub use types::{
    InsertedMail, MailAttachmentInfo, MailHeader, MailHit, MailInFolder, MailQuery, MailRecognised,
    NewMail,
};

#[cfg(test)]
mod tests;

/// Paths asked in one query, well below the limit of variables of SQLite.
const LOOKUP_CHUNK: usize = 500;

const HEADER_COLUMNS: &str = "h.document_id, h.account, h.message_id, h.sender, h.recipients,
    h.subject, h.sent_at, h.flags, h.gone_since, h.thread_references";

/// `None` stays NULL (not read yet); an empty chain is '' so it is not read again.
fn encode_references(references: &[String]) -> String {
    references.join(" ")
}

fn decode_references(column: Option<String>) -> Option<Vec<String>> {
    column.map(|ids| ids.split_whitespace().map(str::to_owned).collect())
}

fn read_header(row: &Row<'_>) -> Result<MailHeader, IndexError> {
    let time = |index: usize, column: &'static str| -> Result<_, IndexError> {
        row.get::<_, Option<i64>>(index)?
            .map(|seconds| timestamp_from_column(column, seconds))
            .transpose()
    };
    Ok(MailHeader {
        id: row.get(0)?,
        account: row.get(1)?,
        message_id: row.get(2)?,
        references: decode_references(row.get(9)?),
        sender: row.get(3)?,
        recipients: row.get(4)?,
        subject: row.get(5)?,
        sent_at: time(6, "mail_header.sent_at")?,
        flags: row.get(7)?,
        gone_since: time(8, "mail_header.gone_since")?,
    })
}

fn headers(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<MailHeader>, IndexError> {
    conn.list(sql, params, read_header)
}

fn searchable_text(mail: &NewMail) -> String {
    format!("{}\n{}\n\n{}", mail.subject, mail.sender, mail.text)
}

fn require_mail(conn: &Connection, id: DocumentId) -> Result<(), IndexError> {
    let found = conn.first(
        "SELECT 1 FROM mail_header WHERE document_id = ?1",
        [id.get()],
        |_| Ok::<_, rusqlite::Error>(()),
    )?;
    found.ok_or(IndexError::DocumentNotFound(id))
}

/// A place the mail was just given means a server has it there, so it is no longer lost.
fn insert_location(conn: &Connection, id: DocumentId, place: &MailPlace) -> Result<(), IndexError> {
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO mail_location (document_id, account, folder, uidvalidity, uid)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            id.get(),
            place.account,
            place.folder,
            place.uidvalidity,
            place.uid
        ],
    )?;
    if inserted > 0 {
        clear_gone_mark(conn, id)?;
    }
    Ok(())
}

fn clear_gone_mark(conn: &Connection, id: DocumentId) -> Result<(), IndexError> {
    conn.execute(
        "UPDATE mail_header SET gone_since = NULL WHERE document_id = ?1",
        [id.get()],
    )?;
    Ok(())
}

/// Only a chain that was never read is set: what is there stays.
fn fill_references(
    conn: &Connection,
    id: DocumentId,
    references: &[String],
) -> Result<(), IndexError> {
    conn.execute(
        "UPDATE mail_header SET thread_references = ?2
         WHERE document_id = ?1 AND thread_references IS NULL",
        params![id.get(), encode_references(references)],
    )?;
    Ok(())
}

impl Index {
    /// A hash that is already indexed gets only the new place, so a mail under
    /// two labels stays one document.
    pub fn insert_mail(&mut self, mail: &NewMail) -> Result<InsertedMail, IndexError> {
        let tx = self.conn_mut().transaction()?;
        let existing = tx.first(
            "SELECT id FROM document WHERE hash = ?1 AND origin_kind = 'mail'",
            [mail.hash.0.as_slice()],
            first_column::<DocumentId>,
        )?;
        if let Some(id) = existing {
            insert_location(&tx, id, &mail.place)?;
            clear_gone_mark(&tx, id)?;
            fill_references(&tx, id, &mail.references)?;
            tx.commit()?;
            return Ok(InsertedMail { id, is_new: false });
        }
        tx.execute(
            "INSERT INTO document (hash, path, source, received_at, status, origin_kind)
             VALUES (?1, NULL, 'mail', ?2, 'new', 'mail')",
            params![mail.hash.0.as_slice(), mail.received_at.timestamp()],
        )?;
        let id = DocumentId::new(tx.last_insert_rowid());
        tx.execute(
            "INSERT INTO mail_header
                 (document_id, account, message_id, sender, recipients, subject, sent_at, flags,
                  thread_references)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id.get(),
                mail.place.account,
                mail.message_id,
                mail.sender,
                mail.recipients,
                mail.subject,
                mail.sent_at.map(|sent| sent.timestamp()),
                mail.flags,
                encode_references(&mail.references),
            ],
        )?;
        insert_location(&tx, id, &mail.place)?;
        write_document_text(&tx, id, &searchable_text(mail))?;
        tx.commit()?;
        Ok(InsertedMail { id, is_new: true })
    }

    /// Stores the References chain of a mail indexed before the chain was kept. A chain that is
    /// already stored stays; an empty one is stored as "none", so the mail is not read again.
    pub fn set_mail_references(
        &self,
        mail: DocumentId,
        references: &[String],
    ) -> Result<(), IndexError> {
        fill_references(self.connection(), mail, references)
    }

    /// Puts every mail back to "chain not read yet", as an index from before the chain was kept
    /// has it. For tests of the backfill; nothing in the app calls it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn forget_mail_references(&self) -> Result<(), IndexError> {
        self.connection()
            .execute("UPDATE mail_header SET thread_references = NULL", [])?;
        Ok(())
    }

    pub fn add_location(&self, mail: DocumentId, place: &MailPlace) -> Result<(), IndexError> {
        require_mail(self.connection(), mail)?;
        insert_location(self.connection(), mail, place)
    }

    /// Hangs the attachment on the mail. The attachment document is found by
    /// its hash, so the same bytes in another mail reuse it; its text is
    /// replaced by `text`. Only text and hash are kept, not the file.
    pub fn link_attachment(
        &mut self,
        mail: DocumentId,
        part: &str,
        file_name: &str,
        hash: &ContentHash,
        size: u64,
        text: &str,
    ) -> Result<DocumentId, IndexError> {
        let tx = self.conn_mut().transaction()?;
        require_mail(&tx, mail)?;
        let existing = tx.first(
            "SELECT id FROM document WHERE hash = ?1 AND origin_kind = 'attachment'",
            [hash.0.as_slice()],
            first_column::<DocumentId>,
        )?;
        let attachment = match existing {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO document (hash, path, source, received_at, status, origin_kind, file_size)
                     SELECT ?1, NULL, 'mail', received_at, 'new', 'attachment', ?3
                     FROM document WHERE id = ?2",
                    params![
                        hash.0.as_slice(),
                        mail.get(),
                        i64::try_from(size).unwrap_or(i64::MAX)
                    ],
                )?;
                DocumentId::new(tx.last_insert_rowid())
            }
        };
        write_document_text(&tx, attachment, text)?;
        tx.execute(
            "INSERT INTO mail_attachment (mail_document_id, part, attachment_document_id, file_name)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (mail_document_id, part) DO UPDATE SET
                 attachment_document_id = excluded.attachment_document_id,
                 file_name = excluded.file_name",
            params![mail.get(), part, attachment.get(), file_name],
        )?;
        tx.commit()?;
        Ok(attachment)
    }

    /// The flags the server shows for the mail now, as the sync wrote them.
    pub fn update_flags(&self, mail: DocumentId, flags: &str) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE mail_header SET flags = ?2 WHERE document_id = ?1",
            params![mail.get(), flags],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(mail));
        }
        Ok(())
    }

    /// Takes one place off the mail, for example a label the server removed.
    /// The mail and its text stay.
    pub fn remove_location(&self, mail: DocumentId, place: &MailPlace) -> Result<(), IndexError> {
        self.connection().execute(
            "DELETE FROM mail_location
             WHERE document_id = ?1 AND account = ?2 AND folder = ?3
               AND uidvalidity = ?4 AND uid = ?5",
            params![
                mail.get(),
                place.account,
                place.folder,
                place.uidvalidity,
                place.uid
            ],
        )?;
        Ok(())
    }

    /// Takes the mails of a folder out of the index, as the user left the folder out of what the
    /// account reads. A mail that lies in another folder as well stays, with its other places; the
    /// attachments stay, their files are the user's. Returns how many mails were removed.
    pub fn remove_folder_mails(&self, account: &str, folder: &str) -> Result<usize, IndexError> {
        let connection = self.connection();
        connection.execute_batch("SAVEPOINT remove_folder_mails")?;
        let removed = (|| {
            connection.execute(
                "CREATE TEMP TABLE IF NOT EXISTS left_out (document_id INTEGER PRIMARY KEY)",
                [],
            )?;
            connection.execute("DELETE FROM left_out", [])?;
            connection.execute(
                "INSERT OR IGNORE INTO left_out
                 SELECT document_id FROM mail_location WHERE account = ?1 AND folder = ?2",
                params![account, folder],
            )?;
            connection.execute(
                "DELETE FROM mail_location WHERE account = ?1 AND folder = ?2",
                params![account, folder],
            )?;
            connection.execute(
                "DELETE FROM document
                 WHERE origin_kind = 'mail'
                   AND id IN (SELECT document_id FROM left_out)
                   AND NOT EXISTS (SELECT 1 FROM mail_location l WHERE l.document_id = document.id)",
                [],
            )
        })();
        match removed {
            Ok(count) => {
                connection.execute_batch("RELEASE remove_folder_mails")?;
                Ok(count)
            }
            Err(error) => {
                connection.execute_batch(
                    "ROLLBACK TO remove_folder_mails; RELEASE remove_folder_mails",
                )?;
                Err(error.into())
            }
        }
    }

    /// Removes a mail the server lost, with its header, text and places. A
    /// mail the server still has stays; returns whether one was removed. The
    /// attachments stay: their files are the user's.
    pub fn remove_gone_mail(&self, mail: DocumentId) -> Result<bool, IndexError> {
        let removed = self.connection().execute(
            "DELETE FROM document
             WHERE id = ?1 AND origin_kind = 'mail'
               AND EXISTS (SELECT 1 FROM mail_header h
                           WHERE h.document_id = document.id AND h.gone_since IS NOT NULL)",
            [mail.get()],
        )?;
        Ok(removed > 0)
    }

    /// Remembers the first time the server was found to have lost the mail.
    pub fn mark_gone(&self, mail: DocumentId, at: DateTime<Utc>) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE mail_header SET gone_since = coalesce(gone_since, ?2) WHERE document_id = ?1",
            params![mail.get(), at.timestamp()],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(mail));
        }
        Ok(())
    }

    pub fn clear_gone(&self, mail: DocumentId) -> Result<(), IndexError> {
        let changed = self.connection().execute(
            "UPDATE mail_header SET gone_since = NULL WHERE document_id = ?1",
            [mail.get()],
        )?;
        if changed == 0 {
            return Err(IndexError::DocumentNotFound(mail));
        }
        Ok(())
    }

    /// Every mail with a place in the folder, gone ones included, in uid order.
    pub fn mails_in(&self, account: &str, folder: &str) -> Result<Vec<MailInFolder>, IndexError> {
        self.connection().list(
            &format!(
                "SELECT {HEADER_COLUMNS}, l.uidvalidity, l.uid
             FROM mail_header h JOIN mail_location l ON l.document_id = h.document_id
             WHERE l.account = ?1 AND l.folder = ?2
             ORDER BY l.uidvalidity, l.uid"
            ),
            [account, folder],
            |row| {
                Ok::<_, IndexError>(MailInFolder {
                    header: read_header(row)?,
                    place: MailPlace {
                        account: account.to_owned(),
                        folder: folder.to_owned(),
                        uidvalidity: row.get(10)?,
                        uid: row.get(11)?,
                    },
                })
            },
        )
    }

    /// `(total, unread)` of the mails the server still has in the folder, counted by the database.
    pub fn mail_counts(&self, account: &str, folder: &str) -> Result<(usize, usize), IndexError> {
        let (total, unread): (i64, i64) = self.connection().query_row(
            "SELECT COUNT(*), COALESCE(SUM(instr(' ' || h.flags || ' ', ' \\Seen ') = 0), 0)
             FROM mail_header h JOIN mail_location l ON l.document_id = h.document_id
             WHERE l.account = ?1 AND l.folder = ?2 AND h.gone_since IS NULL",
            [account, folder],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((
            usize::try_from(total).unwrap_or_default(),
            usize::try_from(unread).unwrap_or_default(),
        ))
    }

    /// A mail gone from the server is found as well.
    pub fn mail_by_message_id(
        &self,
        account: &str,
        message_id: &str,
    ) -> Result<Option<MailHeader>, IndexError> {
        let found = headers(
            self.connection(),
            &format!(
                "SELECT {HEADER_COLUMNS} FROM mail_header h
                 WHERE h.account = ?1 AND h.message_id = ?2
                 ORDER BY h.document_id LIMIT 1"
            ),
            [account, message_id],
        )?;
        Ok(found.into_iter().next())
    }

    pub fn mail_places(&self, mail: DocumentId) -> Result<Vec<MailPlace>, IndexError> {
        self.connection().list(
            "SELECT account, folder, uidvalidity, uid FROM mail_location
             WHERE document_id = ?1 ORDER BY account, folder, uidvalidity, uid",
            [mail.get()],
            |row| {
                Ok::<_, rusqlite::Error>(MailPlace {
                    account: row.get(0)?,
                    folder: row.get(1)?,
                    uidvalidity: row.get(2)?,
                    uid: row.get(3)?,
                })
            },
        )
    }

    /// How many attachments each mail of the folder carries, counted by the database in one
    /// query; a mail without attachments is not in the map.
    pub fn attachment_counts_in(
        &self,
        account: &str,
        folder: &str,
    ) -> Result<HashMap<DocumentId, usize>, IndexError> {
        self.connection().list(
            "SELECT a.mail_document_id, COUNT(*)
             FROM mail_attachment a
             WHERE a.mail_document_id IN (
                 SELECT document_id FROM mail_location WHERE account = ?1 AND folder = ?2)
             GROUP BY a.mail_document_id",
            [account, folder],
            |row| {
                let count = usize::try_from(row.get::<_, i64>(1)?).unwrap_or(usize::MAX);
                Ok::<_, rusqlite::Error>((row.get(0)?, count))
            },
        )
    }

    pub fn attachments_of(&self, mail: DocumentId) -> Result<Vec<MailAttachmentInfo>, IndexError> {
        self.connection().list(
            "SELECT a.part, a.file_name, a.attachment_document_id, d.file_size
             FROM mail_attachment a JOIN document d ON d.id = a.attachment_document_id
             WHERE a.mail_document_id = ?1 ORDER BY a.part",
            [mail.get()],
            |row| {
                Ok::<_, rusqlite::Error>(MailAttachmentInfo {
                    part: row.get(0)?,
                    file_name: row.get(1)?,
                    document: row.get(2)?,
                    size: row
                        .get::<_, Option<i64>>(3)?
                        .map_or(0, |bytes| u64::try_from(bytes).unwrap_or(0)),
                })
            },
        )
    }

    /// The mails that carried the bytes of the file, found by hash, so a moved
    /// file keeps its mails. Oldest first.
    pub fn mails_for_file(&self, file: DocumentId) -> Result<Vec<MailHeader>, IndexError> {
        headers(
            self.connection(),
            &format!(
                "SELECT DISTINCT {HEADER_COLUMNS}
                 FROM document f
                 JOIN document a ON a.hash = f.hash AND a.origin_kind = 'attachment'
                 JOIN mail_attachment m ON m.attachment_document_id = a.id
                 JOIN mail_header h ON h.document_id = m.mail_document_id
                 WHERE f.id = ?1 AND f.origin_kind = 'file'
                 ORDER BY h.sent_at IS NULL, h.sent_at, h.document_id"
            ),
            [file.get()],
        )
    }

    /// The newest mail the file was an attachment of, if any.
    pub fn mail_origin_of_file(&self, file: DocumentId) -> Result<Option<MailOrigin>, IndexError> {
        Ok(self
            .mails_for_file(file)?
            .into_iter()
            .next_back()
            .map(|header| MailOrigin {
                sender: header.sender,
                sent_at: header.sent_at,
            }))
    }

    /// The newest mail each file was an attachment of, for all of `paths` in
    /// one go; a file without a mail, or not in the index, is not in the
    /// answer. Same pick as [`Index::mail_origin_of_file`].
    pub fn mail_origins_of_paths(
        &self,
        paths: &[PathBuf],
    ) -> Result<HashMap<PathBuf, MailOrigin>, IndexError> {
        let mut found = HashMap::new();
        for chunk in paths.chunks(LOOKUP_CHUNK) {
            let texts: Vec<&str> = chunk.iter().filter_map(|path| path.to_str()).collect();
            if texts.is_empty() {
                continue;
            }
            let marks = vec!["?"; texts.len()].join(",");
            let origins: Vec<(String, MailOrigin)> = self.connection().list(
                &format!(
                    "SELECT f.path, h.sender, h.sent_at
                 FROM document f
                 JOIN document a ON a.hash = f.hash AND a.origin_kind = 'attachment'
                 JOIN mail_attachment m ON m.attachment_document_id = a.id
                 JOIN mail_header h ON h.document_id = m.mail_document_id
                 WHERE f.path IN ({marks}) AND f.origin_kind = 'file'
                   AND f.missing_since IS NULL
                 ORDER BY h.sent_at IS NULL, h.sent_at, h.document_id"
                ),
                rusqlite::params_from_iter(texts),
                |row| {
                    let sent_at = row
                        .get::<_, Option<i64>>(2)?
                        .map(|seconds| timestamp_from_column("mail_header.sent_at", seconds))
                        .transpose()?;
                    let sender = row.get(1)?;
                    Ok::<_, IndexError>((row.get(0)?, MailOrigin { sender, sent_at }))
                },
            )?;
            // Oldest first: a later row is a newer mail and wins.
            found.extend(
                origins
                    .into_iter()
                    .map(|(path, origin)| (PathBuf::from(path), origin)),
            );
        }
        Ok(found)
    }

    pub fn mail_header(&self, mail: DocumentId) -> Result<Option<MailHeader>, IndexError> {
        Ok(headers(
            self.connection(),
            &format!("SELECT {HEADER_COLUMNS} FROM mail_header h WHERE h.document_id = ?1"),
            [mail.get()],
        )?
        .into_iter()
        .next())
    }

    /// The mails that carry this attachment document, oldest first.
    pub fn mails_with_attachment(
        &self,
        attachment: DocumentId,
    ) -> Result<Vec<MailHeader>, IndexError> {
        headers(
            self.connection(),
            &format!(
                "SELECT DISTINCT {HEADER_COLUMNS}
                 FROM mail_attachment m
                 JOIN mail_header h ON h.document_id = m.mail_document_id
                 WHERE m.attachment_document_id = ?1
                 ORDER BY h.sent_at IS NULL, h.sent_at, h.document_id"
            ),
            [attachment.get()],
        )
    }

    pub fn mail_sync_state(
        &self,
        account: &str,
        folder: &str,
    ) -> Result<Option<MailSyncState>, IndexError> {
        self.connection().first(
            "SELECT uidvalidity, last_uid, modseq, since_months FROM mail_sync_state
                 WHERE account = ?1 AND folder = ?2",
            [account, folder],
            |row| {
                let modseq = row
                    .get::<_, Option<i64>>(2)?
                    .map(|raw| {
                        u64::try_from(raw).map_err(|_negative| {
                            corrupt("mail_sync_state.modseq", &raw.to_string())
                        })
                    })
                    .transpose()?;
                Ok::<_, IndexError>(MailSyncState {
                    account: account.to_owned(),
                    folder: folder.to_owned(),
                    uidvalidity: row.get(0)?,
                    last_uid: row.get(1)?,
                    modseq,
                    since_months: row.get(3)?,
                })
            },
        )
    }

    pub fn save_mail_sync_state(&self, state: &MailSyncState) -> Result<(), IndexError> {
        let modseq = state
            .modseq
            .map(|value| {
                i64::try_from(value)
                    .map_err(|_too_large| corrupt("mail_sync_state.modseq", &value.to_string()))
            })
            .transpose()?;
        self.connection().execute(
            "INSERT INTO mail_sync_state (account, folder, uidvalidity, last_uid, modseq, synced_at, since_months)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (account, folder) DO UPDATE SET
                 uidvalidity = excluded.uidvalidity, last_uid = excluded.last_uid,
                 modseq = excluded.modseq, synced_at = excluded.synced_at,
                 since_months = excluded.since_months",
            params![
                state.account,
                state.folder,
                state.uidvalidity,
                state.last_uid,
                modseq,
                chrono::Utc::now().timestamp(),
                state.since_months
            ],
        )?;
        Ok(())
    }
}
