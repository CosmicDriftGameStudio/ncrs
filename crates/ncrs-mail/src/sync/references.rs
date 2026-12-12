//! The References chain (or, failing that, the single In-Reply-To id) of mails the index had before it kept the chain.

use std::collections::HashMap;
use std::time::Duration;

use ncrs_index::{Index, MailInFolder};

use crate::error::MailError;

use super::folder::fetch_within;
use super::read_mail::references_in_header;
use super::session::ImapSession;
use super::store::Listed;
use super::{index_error, is_stopped, StopSignal, SyncReport};

/// UIDs asked in one command; the answers are header lines only, so a chunk stays small.
const REFERENCES_BATCH: usize = 500;

/// Reads the References and In-Reply-To headers, and only those, of the mails the index holds without a chain. Old
/// mails get the chain with the next sync instead of a full resync of their bodies, so a reply to
/// them stays in the thread. A UID the server does not answer keeps no chain and is asked again.
pub(in crate::sync) async fn backfill_references(
    session: &mut ImapSession,
    index: &mut Index,
    listing: &[Listed],
    known_by_uid: &HashMap<u32, &MailInFolder>,
    stop: &StopSignal,
    silence: Duration,
    report: &mut SyncReport,
) -> Result<(), MailError> {
    let missing: Vec<(u32, &MailInFolder)> = listing
        .iter()
        .filter_map(|entry| {
            let found = *known_by_uid.get(&entry.uid)?;
            found
                .header
                .references
                .is_none()
                .then_some((entry.uid, found))
        })
        .collect();
    for chunk in missing.chunks(REFERENCES_BATCH) {
        if is_stopped(stop) {
            report.interrupted = true;
            return Ok(());
        }
        let uids = chunk
            .iter()
            .map(|(uid, _found)| uid.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let fetches = fetch_within(
            session,
            &uids,
            "(UID BODY.PEEK[HEADER.FIELDS (REFERENCES IN-REPLY-TO)])",
            silence,
        )
        .await?;
        let mut answered = 0;
        for fetch in &fetches {
            let (Some(uid), Some(header)) = (fetch.uid, fetch.header()) else {
                continue;
            };
            let Some((_uid, found)) = chunk.iter().find(|(wanted, _found)| *wanted == uid) else {
                continue;
            };
            index
                .set_mail_references(found.header.id, &references_in_header(header))
                .map_err(index_error)?;
            answered += 1;
        }
        // async-imap ends a fetch stream at a tagged NO/BAD without an error, so a refusal shows
        // only as missing answers.
        if answered < chunk.len() {
            report.references_failed = true;
        }
    }
    Ok(())
}
