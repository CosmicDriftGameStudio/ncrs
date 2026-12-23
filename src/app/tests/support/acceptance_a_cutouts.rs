//! The index and the read failure behind the cut-outs of the board FirstSync: Index, Aktivität,
//! Lesefehler.

use chrono::{TimeZone as _, Utc};
use ncrs_index::{ContentHash, DocumentId, DocumentSource, Index, NewDocument};
use ncrs_settings::facts::MailAccountFacts;

/// Archive documents the index of the board holds besides the mails.
const FILES: u64 = 18_342;

/// An index with the board's files, written in one transaction; the temporary folder has to live
/// as long as the index.
pub(in crate::app) fn board_index() -> (tempfile::TempDir, Index) {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let mut index = Index::create_plain(&folder.path().join("index.db")).expect("an index");
    index
        .connection()
        .execute_batch("PRAGMA synchronous = OFF; PRAGMA journal_mode = MEMORY")
        .expect("a pragma");
    let transaction = index
        .connection()
        .unchecked_transaction()
        .expect("a transaction");
    let ids: Vec<DocumentId> = (0..FILES)
        .map(|number| {
            let mut hash = [0; 32];
            for (slot, shift) in hash.iter_mut().zip((0..8).map(|byte| byte * 8)) {
                *slot = u8::try_from((number >> shift) & 0xff).unwrap();
            }
            index
                .insert_document(&NewDocument {
                    hash: ContentHash(hash),
                    path: format!("/Users/marc/Documents/Archiv/{number}.pdf").into(),
                    source: DocumentSource::Archive,
                    received_at: Utc
                        .timestamp_opt(1_700_000_000 + number as i64, 0)
                        .single()
                        .expect("a time"),
                    stamp: None,
                })
                .expect("a document")
        })
        .collect();
    transaction.commit().expect("a commit");
    for id in ids {
        index
            .set_document_text(id, "Text der Datei")
            .expect("a text");
    }
    (folder, index)
}

/// The mailboxes of the board while Privat reads: 412 mails of it are in the index so far.
pub(in crate::app) fn mid_sync_accounts() -> Vec<MailAccountFacts> {
    let mut accounts = super::acceptance_a_first_sync::first_sync_accounts();
    for account in &mut accounts {
        account.mails = if account.id == super::acceptance_a::PRIVAT {
            412
        } else {
            0
        };
    }
    accounts
}

/// The attachment of Dr. Albers Praxis that cannot be read, four minutes ago.
pub(in crate::app) fn hermes_reading_mails_with_failure() -> ncrs_pipeline::Snapshot {
    let mut snapshot = super::acceptance_a_first_sync::hermes_reading_mails();
    snapshot.errors.push(ncrs_pipeline::ErrorEntry {
        file: std::path::PathBuf::from("Befund_2026-11-20.pdf"),
        task: ncrs_pipeline::Task::Step("read"),
        message: "Anhang verschlüsselt, nicht lesbar".to_owned(),
        at: super::acceptance_a::board_now() - std::time::Duration::from_secs(4 * 60),
        sequence: 1,
    });
    snapshot
}
