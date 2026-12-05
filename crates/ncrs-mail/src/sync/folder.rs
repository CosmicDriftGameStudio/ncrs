//! One folder: what the server has that the index has not, and the other way round.
//!
//! Reads never mark a mail as read (`BODY.PEEK`) and use `EXAMINE`, so a sync cannot change the
//! mailbox. Gmail has every mail once in `All Mail` and the labels as places of that mail; for a
//! Gmail account `folder` is that `All Mail` folder.

use std::collections::{HashMap, HashSet};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use async_imap::types::{Fetch, Flag};
use chrono::{DateTime, Months, Utc};
use futures_util::StreamExt as _;
use ncrs_config::config::{MailAccount, MailKind, MailSince};
use ncrs_index::{DocumentId, Index, MailPlace, MailSyncState};
use ncrs_intake::TextChain;

use crate::connect::protocol_error;
use crate::error::MailError;

use super::session::ImapSession;
use super::store::{store_mail, Body, Listed, StoreContext};
use super::{index_error, is_stopped, Progress, RunOptions, StopSignal, SyncReport};

/// Mails fetched with one command: the bodies of a batch are in memory at once.
const BATCH: usize = 25;

/// How long a server may stay silent in the middle of a fetch before the run gives up. Without it
/// a server that stops answering holds the sync forever and the reconnect never starts. It counts
/// per answered message, not per batch, so a batch of big mails still passes.
pub const SILENCE: Duration = Duration::from_secs(120);

pub async fn sync_folder(
    session: &mut ImapSession,
    account: &MailAccount,
    folder: &str,
    index: &mut Index,
    text_chain: &Arc<TextChain>,
    stop: &StopSignal,
) -> Result<SyncReport, MailError> {
    let mut options = RunOptions {
        now: Utc::now(),
        silence: SILENCE,
        on_progress: &mut |_progress: Progress| {},
    };
    sync_folder_at(
        session,
        account,
        folder,
        index,
        text_chain,
        stop,
        &mut options,
    )
    .await
}

/// [`sync_folder`] with the time given and a call for every batch that was read.
pub async fn sync_folder_at(
    session: &mut ImapSession,
    account: &MailAccount,
    folder: &str,
    index: &mut Index,
    text_chain: &Arc<TextChain>,
    stop: &StopSignal,
    options: &mut RunOptions<'_>,
) -> Result<SyncReport, MailError> {
    let now = options.now;
    let mailbox = session.examine(folder).await.map_err(protocol_error)?;
    let validity = mailbox
        .uid_validity
        .ok_or_else(|| MailError::Protocol("the folder has no UIDVALIDITY".to_owned()))?;
    let state = index
        .mail_sync_state(&account.id, folder)
        .map_err(index_error)?;
    let renumbered = state
        .as_ref()
        .is_some_and(|saved| saved.uidvalidity != validity);
    let first_run = state.is_none() || renumbered;
    let resumed_from = state
        .as_ref()
        .filter(|saved| saved.uidvalidity == validity)
        .map_or(0, |saved| saved.last_uid);
    let gmail = account.kind == MailKind::Gmail;

    let listing = list_server(session, gmail, mailbox.exists, options.silence).await?;
    let server_uids: HashSet<u32> = listing.iter().map(|entry| entry.uid).collect();
    let since_uids = match account.since {
        MailSince::Months(months) if first_run => Some(search_since(session, now, months).await?),
        MailSince::Months(_) | MailSince::All => None,
    };
    let mut report = SyncReport {
        uidvalidity_changed: renumbered,
        ..SyncReport::default()
    };

    let known = index.mails_in(&account.id, folder).map_err(index_error)?;
    let known_by_uid: HashMap<u32, &ncrs_index::MailInFolder> = known
        .iter()
        .filter(|entry| entry.place.uidvalidity == validity)
        .map(|entry| (entry.place.uid, entry))
        .collect();
    for entry in &listing {
        let Some(found) = known_by_uid.get(&entry.uid) else {
            continue;
        };
        let id = found.header.id;
        if found.header.flags != entry.flags {
            index.update_flags(id, &entry.flags).map_err(index_error)?;
        }
        if found.header.gone_since.is_some() {
            index.clear_gone(id).map_err(index_error)?;
            report.revived += 1;
        }
        if gmail {
            refresh_labels(index, account, folder, validity, id, entry)?;
        }
    }

    // Newest first, so the inbox fills from the top. The state is saved only after a complete run:
    // an interrupted run leaves the older mails unfetched and the next run takes the unknown ones.
    let pending: Vec<&Listed> = listing
        .iter()
        .rev()
        .filter(|entry| {
            entry.uid > resumed_from
                && !known_by_uid.contains_key(&entry.uid)
                && since_uids
                    .as_ref()
                    .is_none_or(|wanted| wanted.contains(&entry.uid))
        })
        .collect();
    let context = StoreContext {
        account,
        folder,
        validity,
        gmail,
        now,
        text_chain,
    };
    let total = pending.len();
    let mut done = 0;
    for batch in pending.chunks(BATCH) {
        if is_stopped(stop) {
            report.interrupted = true;
            break;
        }
        let uids = batch
            .iter()
            .map(|entry| entry.uid.to_string())
            .collect::<Vec<_>>()
            .join(",");
        for body in fetch_bodies(session, &uids, options.silence).await? {
            if let Some(entry) = batch.iter().find(|entry| entry.uid == body.uid) {
                store_mail(index, &context, entry, &body, &mut report).await?;
            }
        }
        done += batch.len();
        (options.on_progress)(Progress {
            folder: folder.to_owned(),
            done,
            total,
        });
    }
    if report.interrupted {
        return Ok(report);
    }

    let newest = listing.last().map_or(0, |entry| entry.uid);
    save_state(index, account, folder, validity, newest)?;
    settle_places(index, &context, &server_uids, &mut report)?;
    Ok(report)
}

fn save_state(
    index: &Index,
    account: &MailAccount,
    folder: &str,
    validity: u32,
    last_uid: u32,
) -> Result<(), MailError> {
    index
        .save_mail_sync_state(&MailSyncState {
            account: account.id.clone(),
            folder: folder.to_owned(),
            uidvalidity: validity,
            last_uid,
            modseq: None,
        })
        .map_err(index_error)
}

/// After the reading: mails the server no longer lists are marked gone (header and text stay), and
/// the places of an older `UIDVALIDITY` are taken off the mails that were found again.
fn settle_places(
    index: &Index,
    context: &StoreContext<'_>,
    server_uids: &HashSet<u32>,
    report: &mut SyncReport,
) -> Result<(), MailError> {
    let StoreContext {
        account,
        folder,
        validity,
        gmail,
        now,
        ..
    } = *context;
    let entries = index.mails_in(&account.id, folder).map_err(index_error)?;
    let alive_here =
        |place: &MailPlace| place.uidvalidity == validity && server_uids.contains(&place.uid);
    let alive: HashSet<DocumentId> = entries
        .iter()
        .filter(|entry| alive_here(&entry.place))
        .map(|entry| entry.header.id)
        .collect();
    let mut checked = HashSet::new();
    for entry in &entries {
        let id = entry.header.id;
        if alive.contains(&id) {
            if !alive_here(&entry.place) {
                index
                    .remove_location(id, &entry.place)
                    .map_err(index_error)?;
            }
            continue;
        }
        if !checked.insert(id) || entry.header.gone_since.is_some() {
            continue;
        }
        let places = index.mail_places(id).map_err(index_error)?;
        let lost = places
            .iter()
            .all(|place| (gmail || place.folder == folder) && !alive_here(place));
        if lost {
            index.mark_gone(id, now).map_err(index_error)?;
            report.gone += 1;
        }
    }
    Ok(())
}

/// Gmail: the labels of a mail the index has, brought to what the server says now.
fn refresh_labels(
    index: &Index,
    account: &MailAccount,
    folder: &str,
    validity: u32,
    id: DocumentId,
    entry: &Listed,
) -> Result<(), MailError> {
    let wanted: Vec<MailPlace> = entry
        .labels
        .iter()
        .map(|label| MailPlace {
            account: account.id.clone(),
            folder: label.clone(),
            uidvalidity: validity,
            uid: entry.uid,
        })
        .collect();
    for place in &wanted {
        index.add_location(id, place).map_err(index_error)?;
    }
    for existing in index.mail_places(id).map_err(index_error)? {
        let is_label_of_this_mail = existing.folder != folder
            && existing.uidvalidity == validity
            && existing.uid == entry.uid;
        if is_label_of_this_mail && !wanted.contains(&existing) {
            index.remove_location(id, &existing).map_err(index_error)?;
        }
    }
    Ok(())
}

async fn list_server(
    session: &mut ImapSession,
    gmail: bool,
    exists: u32,
    silence: Duration,
) -> Result<Vec<Listed>, MailError> {
    if exists == 0 {
        return Ok(Vec::new());
    }
    let query = if gmail {
        "(UID FLAGS X-GM-LABELS)"
    } else {
        "(UID FLAGS)"
    };
    let fetches = fetch_within(session, "1:*", query, silence).await?;
    let mut listing: Vec<Listed> = fetches
        .iter()
        .filter_map(|fetch| {
            Some(Listed {
                uid: fetch.uid?,
                flags: flag_text(fetch.flags()),
                labels: fetch
                    .gmail_labels()
                    .map(|labels| labels.iter().map(|label| label_folder(label)).collect())
                    .unwrap_or_default(),
            })
        })
        .collect();
    listing.sort_by_key(|entry| entry.uid);
    Ok(listing)
}

/// `UID FETCH` where the command and every answered message must come within `silence`.
async fn fetch_within(
    session: &mut ImapSession,
    uids: &str,
    query: &str,
    silence: Duration,
) -> Result<Vec<Fetch>, MailError> {
    let started = tokio::time::timeout(silence, session.uid_fetch(uids, query))
        .await
        .map_err(|_elapsed| MailError::TimedOut)?
        .map_err(protocol_error)?;
    let mut stream = pin!(started);
    let mut fetches = Vec::new();
    while let Some(next) = tokio::time::timeout(silence, stream.next())
        .await
        .map_err(|_elapsed| MailError::TimedOut)?
    {
        fetches.push(next.map_err(protocol_error)?);
    }
    Ok(fetches)
}

async fn fetch_bodies(
    session: &mut ImapSession,
    uids: &str,
    silence: Duration,
) -> Result<Vec<Body>, MailError> {
    let fetches = fetch_within(session, uids, "(UID INTERNALDATE BODY.PEEK[])", silence).await?;
    Ok(fetches
        .iter()
        .filter_map(|fetch| {
            Some(Body {
                uid: fetch.uid?,
                received: fetch.internal_date().map(|date| date.with_timezone(&Utc)),
                raw: fetch.body()?.to_vec(),
            })
        })
        .collect())
}

async fn search_since(
    session: &mut ImapSession,
    now: DateTime<Utc>,
    months: u32,
) -> Result<HashSet<u32>, MailError> {
    let cut = now.checked_sub_months(Months::new(months)).unwrap_or(now);
    session
        .uid_search(format!("SINCE {}", cut.format("%d-%b-%Y")))
        .await
        .map_err(protocol_error)
}

fn flag_text<'a>(flags: impl Iterator<Item = Flag<'a>>) -> String {
    flags
        .filter_map(|flag| match flag {
            Flag::Seen => Some("\\Seen"),
            Flag::Answered => Some("\\Answered"),
            Flag::Flagged => Some("\\Flagged"),
            Flag::Draft => Some("\\Draft"),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// imap-proto hands a quoted string over with its escapes still in it (`\\Inbox`, `\"`).
fn unescaped(label: &str) -> String {
    let mut text = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(character) = chars.next() {
        match chars.peek() {
            Some(&next) if character == '\\' && (next == '\\' || next == '"') => {
                text.push(next);
                chars.next();
            }
            _ => text.push(character),
        }
    }
    text
}

/// The folder a Gmail label stands for: the system labels carry a backslash.
fn label_folder(raw: &str) -> String {
    let label = unescaped(raw);
    match label.as_str() {
        "\\Inbox" => "INBOX".to_owned(),
        "\\Sent" => "[Gmail]/Sent Mail".to_owned(),
        "\\Draft" => "[Gmail]/Drafts".to_owned(),
        "\\Important" => "[Gmail]/Important".to_owned(),
        "\\Starred" => "[Gmail]/Starred".to_owned(),
        _ => label,
    }
}

#[cfg(test)]
mod tests {
    use super::label_folder;

    #[test]
    fn labels_come_out_as_the_folder_they_stand_for() {
        assert_eq!(label_folder(r"\\Inbox"), "INBOX");
        assert_eq!(label_folder(r"\Inbox"), "INBOX");
        assert_eq!(label_folder(r"\\Sent"), "[Gmail]/Sent Mail");
        assert_eq!(label_folder(r#"Muy \"Importante\""#), r#"Muy "Importante""#);
    }
}
