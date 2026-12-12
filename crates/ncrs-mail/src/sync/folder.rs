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
use crate::folder_name::FolderName;

use super::references::backfill_references;
use super::session::ImapSession;
use super::special::{list_selectable, SpecialFolder};
use super::store::{store_mail, Body, Listed, StoreContext};
use super::{command, index_error, is_stopped, Progress, RunOptions, StopSignal, SyncReport};

/// Mails fetched with one command: the bodies of a batch are in memory at once.
const BATCH: usize = 25;

/// What the mails of one batch may take together; a mail bigger than that is fetched alone.
const BATCH_BYTES: u64 = 32 * 1024 * 1024;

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
        system_labels: None,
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
    let mailbox = command(options.silence, session.examine(folder)).await?;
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
    let since_months = match account.since {
        MailSince::Months(months) => Some(months),
        MailSince::All => None,
    };
    let widened = state
        .as_ref()
        .filter(|saved| saved.uidvalidity == validity)
        .is_some_and(|saved| reaches_further(since_months, saved.since_months));
    let resumed_from = state
        .as_ref()
        .filter(|saved| saved.uidvalidity == validity && !widened)
        .map_or(0, |saved| saved.last_uid);
    let gmail = account.kind == MailKind::Gmail;

    let read_labels;
    let system_labels: &[(SpecialFolder, String)] = match options.system_labels {
        Some(known) => known,
        None if gmail => {
            read_labels = system_label_folders(session).await?;
            &read_labels
        }
        None => &[],
    };
    let listing = list_server(
        session,
        gmail,
        mailbox.exists,
        options.silence,
        system_labels,
    )
    .await?;
    let server_uids: HashSet<u32> = listing.iter().map(|entry| entry.uid).collect();
    let since_uids = match since_months {
        Some(months) if first_run || widened => {
            Some(search_since(session, now, months, options.silence).await?)
        }
        Some(_) | None => None,
    };
    let mut report = SyncReport {
        uidvalidity_changed: renumbered,
        uid_next: mailbox.uid_next,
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
    for batch in batches(&pending) {
        if is_stopped(stop) {
            report.interrupted = true;
            break;
        }
        let uids = batch
            .iter()
            .map(|entry| entry.uid.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let fetches = fetch_bodies(session, &uids, options.silence).await?;
        for body in fetches.iter().filter_map(body_of) {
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
    save_state(index, account, folder, validity, newest, since_months)?;
    settle_places(index, &context, &server_uids, &mut report)?;
    // After the state is saved: a failing header fetch must not cost this run its state. The chain
    // stays NULL until read, so an interrupted or failed backfill resumes with the next sync. The
    // error is not returned: a server that rejects the header fetch for good would otherwise fail
    // every sync of the folder although the mails are in. A broken session fails the next command.
    if backfill_references(
        session,
        index,
        &listing,
        &known_by_uid,
        stop,
        options.silence,
        &mut report,
    )
    .await
    .is_err()
    {
        report.references_failed = true;
    }
    Ok(report)
}

fn save_state(
    index: &Index,
    account: &MailAccount,
    folder: &str,
    validity: u32,
    last_uid: u32,
    since_months: Option<u32>,
) -> Result<(), MailError> {
    index
        .save_mail_sync_state(&MailSyncState {
            account: account.id.clone(),
            folder: folder.to_owned(),
            uidvalidity: validity,
            last_uid,
            modseq: None,
            since_months,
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
    let mut verdicts: HashMap<DocumentId, bool> = HashMap::new();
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
        let lost = match verdicts.get(&id) {
            Some(&lost) => lost,
            None => {
                let places = index.mail_places(id).map_err(index_error)?;
                let lost = places
                    .iter()
                    .all(|place| (gmail || place.folder == folder) && !alive_here(place));
                verdicts.insert(id, lost);
                if lost && entry.header.gone_since.is_none() {
                    index.mark_gone(id, now).map_err(index_error)?;
                    report.gone += 1;
                }
                lost
            }
        };
        // Another client moved the mail: it lives in another folder now, so the dead place here
        // would only send actions to a UID that no longer exists.
        if !lost && !alive_here(&entry.place) {
            index
                .remove_location(id, &entry.place)
                .map_err(index_error)?;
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

/// Whether `wanted` reaches back further than `applied` did (`None`: everything).
fn reaches_further(wanted: Option<u32>, applied: Option<u32>) -> bool {
    match (wanted, applied) {
        (None, Some(_)) => true,
        (Some(wanted_months), Some(applied_months)) => wanted_months > applied_months,
        (Some(_) | None, None) => false,
    }
}

/// The unread mails in groups that stay within `BATCH` mails and `BATCH_BYTES`, so a few big mails
/// are not all in memory at once.
fn batches<'a, 'b>(pending: &'b [&'a Listed]) -> Vec<&'b [&'a Listed]> {
    let mut groups = Vec::new();
    let mut rest = pending;
    while !rest.is_empty() {
        let mut bytes: u64 = 0;
        let take = rest
            .iter()
            .take(BATCH)
            .take_while(|entry| {
                let next = bytes.saturating_add(entry.size);
                let fits = bytes == 0 || next <= BATCH_BYTES;
                if fits {
                    bytes = next;
                }
                fits
            })
            .count()
            .max(1);
        let Some((group, tail)) = rest.split_at_checked(take) else {
            break;
        };
        groups.push(group);
        rest = tail;
    }
    groups
}

async fn list_server(
    session: &mut ImapSession,
    gmail: bool,
    exists: u32,
    silence: Duration,
    system_labels: &[(SpecialFolder, String)],
) -> Result<Vec<Listed>, MailError> {
    if exists == 0 {
        return Ok(Vec::new());
    }
    let query = if gmail {
        "(UID FLAGS RFC822.SIZE X-GM-LABELS)"
    } else {
        "(UID FLAGS RFC822.SIZE)"
    };
    let fetches = fetch_within(session, "1:*", query, silence).await?;
    let mut listing: Vec<Listed> = fetches
        .iter()
        .filter_map(|fetch| {
            Some(Listed {
                uid: fetch.uid?,
                flags: flag_text(fetch.flags()),
                size: u64::from(fetch.size.unwrap_or(0)),
                labels: fetch
                    .gmail_labels()
                    .map(|labels| {
                        labels
                            .iter()
                            .map(|label| label_folder(label, system_labels))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect();
    listing.sort_by_key(|entry| entry.uid);
    Ok(listing)
}

/// `UID FETCH` where the command and every answered message must come within `silence`.
pub(in crate::sync) async fn fetch_within(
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
) -> Result<Vec<Fetch>, MailError> {
    fetch_within(session, uids, "(UID INTERNALDATE BODY.PEEK[])", silence).await
}

fn body_of(fetch: &Fetch) -> Option<Body<'_>> {
    Some(Body {
        uid: fetch.uid?,
        received: fetch.internal_date().map(|date| date.with_timezone(&Utc)),
        raw: fetch.body()?,
    })
}

async fn search_since(
    session: &mut ImapSession,
    now: DateTime<Utc>,
    months: u32,
    silence: Duration,
) -> Result<HashSet<u32>, MailError> {
    let cut = now.checked_sub_months(Months::new(months)).unwrap_or(now);
    command(
        silence,
        session.uid_search(format!("SINCE {}", cut.format("%d-%b-%Y"))),
    )
    .await
}

/// The folders the server marks for the Gmail system labels. They carry the user's language
/// (`[Gmail]/Gesendet`, `[Google Mail]/...`), so the names come from the listing.
async fn system_label_folders(
    session: &mut ImapSession,
) -> Result<Vec<(SpecialFolder, String)>, MailError> {
    Ok(system_labels_of(&list_selectable(session).await?))
}

/// The special-purpose folders of a listing, as the server names them.
pub(in crate::sync) fn system_labels_of(
    listed: &[(FolderName, Vec<SpecialFolder>)],
) -> Vec<(SpecialFolder, String)> {
    let mut named = Vec::new();
    for (name, purposes) in listed {
        for purpose in purposes {
            named.push((*purpose, name.raw.clone()));
        }
    }
    named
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

/// The folder a Gmail label stands for: the system labels carry a backslash. `system_labels` is
/// what the server marked; the English names are only the fallback when it marked nothing.
fn label_folder(raw: &str, system_labels: &[(SpecialFolder, String)]) -> String {
    let label = unescaped(raw);
    let marked = |purpose: SpecialFolder, fallback: &str| {
        system_labels
            .iter()
            .find(|(candidate, _name)| *candidate == purpose)
            .map_or_else(|| fallback.to_owned(), |(_purpose, name)| name.clone())
    };
    match label.as_str() {
        "\\Inbox" => "INBOX".to_owned(),
        "\\Sent" => marked(SpecialFolder::Sent, "[Gmail]/Sent Mail"),
        "\\Draft" => marked(SpecialFolder::Drafts, "[Gmail]/Drafts"),
        "\\Important" => marked(SpecialFolder::Important, "[Gmail]/Important"),
        "\\Starred" => marked(SpecialFolder::Starred, "[Gmail]/Starred"),
        _ => label,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        batches, label_folder, reaches_further, Listed, SpecialFolder, BATCH, BATCH_BYTES,
    };

    #[test]
    fn labels_come_out_as_the_folder_they_stand_for() {
        assert_eq!(label_folder(r"\\Inbox", &[]), "INBOX");
        assert_eq!(label_folder(r"\Inbox", &[]), "INBOX");
        assert_eq!(label_folder(r"\\Sent", &[]), "[Gmail]/Sent Mail");
        assert_eq!(
            label_folder(r#"Muy \"Importante\""#, &[]),
            r#"Muy "Importante""#
        );
    }

    #[test]
    fn system_labels_follow_the_names_the_server_marked() {
        let german = [
            (SpecialFolder::Sent, "[Google Mail]/Gesendet".to_owned()),
            (
                SpecialFolder::Drafts,
                "[Google Mail]/Entw\u{fc}rfe".to_owned(),
            ),
        ];
        assert_eq!(label_folder(r"\\Sent", &german), "[Google Mail]/Gesendet");
        assert_eq!(
            label_folder(r"\\Draft", &german),
            "[Google Mail]/Entw\u{fc}rfe"
        );
        assert_eq!(label_folder(r"\\Starred", &german), "[Gmail]/Starred");
    }

    #[test]
    fn a_wider_since_reads_back_and_a_narrower_one_does_not() {
        assert!(reaches_further(None, Some(3)));
        assert!(reaches_further(Some(6), Some(3)));
        assert!(!reaches_further(Some(3), Some(6)));
        assert!(!reaches_further(Some(3), Some(3)));
        assert!(!reaches_further(Some(3), None));
        assert!(!reaches_further(None, None));
    }

    fn listed(uid: u32, size: u64) -> Listed {
        Listed {
            uid,
            flags: String::new(),
            size,
            labels: Vec::new(),
        }
    }

    #[test]
    fn batches_are_cut_by_count_and_by_bytes_and_a_huge_mail_is_alone() {
        let small: Vec<Listed> = (1..=u32::try_from(BATCH).unwrap() + 1)
            .map(|uid| listed(uid, 1))
            .collect();
        let pending: Vec<&Listed> = small.iter().collect();
        let sizes: Vec<usize> = batches(&pending).iter().map(|group| group.len()).collect();
        assert_eq!(sizes, [BATCH, 1]);

        let mails = [
            listed(1, BATCH_BYTES.saturating_div(2)),
            listed(2, BATCH_BYTES.saturating_div(2) + 1),
            listed(3, BATCH_BYTES * 3),
            listed(4, 10),
        ];
        let big: Vec<&Listed> = mails.iter().collect();
        let uids: Vec<Vec<u32>> = batches(&big)
            .iter()
            .map(|group| group.iter().map(|entry| entry.uid).collect())
            .collect();
        assert_eq!(uids, [vec![1], vec![2], vec![3], vec![4]]);
    }
}
