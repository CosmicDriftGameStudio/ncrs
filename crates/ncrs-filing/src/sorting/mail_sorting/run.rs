//! Carries out a mail plan. Each attachment is fetched from the server and
//! checked against the hash the plan saw before anything is written, so a mail
//! that changed begins nothing. The bytes pass a staging folder and reach the
//! targets as copies through the journal of the files, so an undo takes them
//! away again; moving the mail afterwards is recorded for the undo, too.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use ncrs_fs::transfer::Progress;
use ncrs_index::{
    BatchId, DocumentId, Index, JournalItem, MailMove, MailPlace, NewMailMove, RuleId, RuleStage,
    Transfer, UNCHANGED_OKS_FOR_AUTOMATIC,
};
use ncrs_intake::{canonical_path, hash_path, ChainReading};

use super::{
    MailOutcome, MailRunAttachment, MailRunEntry, MailRunReport, MailRunRequest, MailServer,
    MailServerError, MailUndoReport, NameAnswer,
};
use crate::chat_work::undo_run_matching;
use crate::execute::{free_name_beside, trash_replaced, ExecutionItem, SkipReason};
use crate::sorting::access::SortingAccess;
use crate::sorting::error::SortError;
use crate::sorting::run::{PlaceOutcome, RunPlace};
use crate::sorting::run_log::{RunLog, RunStart};

/// Runs `request`. Nothing is written while a target waits.
pub fn run_mail<P: Progress>(
    access: &SortingAccess,
    server: &dyn MailServer,
    request: &MailRunRequest,
    progress: &mut P,
) -> Result<MailRunReport, SortError> {
    let _work = access.index_work.begin();
    let (source, automatic) = (&request.source, request.automatic);
    let start = RunStart::Mail { automatic };
    let mut log = RunLog::new(access, &request.name, start, &source.targets)?;
    let mut listed =
        access.with_index(|index| Ok(index.mails_in(&source.account, &source.folder)?))?;
    // A mail the server no longer has is not there either.
    listed.retain(|mail| mail.header.gone_since.is_none());
    let present: HashSet<(DocumentId, MailPlace)> = listed
        .into_iter()
        .map(|mail| (mail.header.id, mail.place))
        .collect();
    let mut staging = Staging::new()?;
    let entries = log.each(
        request.entries.iter(),
        progress,
        |entry| {
            let cancelled = PlaceOutcome::Skipped(SkipReason::Cancelled);
            (entry.mail, MailOutcome::Incomplete(cancelled))
        },
        |run_log, entry| {
            let is_there = present.contains(&(entry.mail, entry.place.clone()));
            let outcome = if is_there {
                file_mail(run_log, server, &mut staging, entry)?
            } else {
                MailOutcome::MovedAway
            };
            Ok((entry.mail, outcome))
        },
    )?;
    let mut rules: Vec<RuleId> = Vec::new();
    for (entry, (_, outcome)) in request.entries.iter().zip(&entries) {
        let is_filed = matches!(
            outcome,
            MailOutcome::Filed { .. } | MailOutcome::MoveFailed(_)
        );
        rules.extend(entry.rule.filter(|rule| is_filed && !rules.contains(rule)));
    }
    let run = log.run();
    let ask_automatic = access.with_index(|index| {
        if let Some(run_id) = run {
            index.record_mail_run_rules(run_id, &rules)?;
        }
        if automatic {
            return Ok(Vec::new());
        }
        count_oks(index, request, rules)
    })?;
    Ok(MailRunReport {
        run,
        entries,
        ask_automatic,
    })
}

/// Once per rule that filed something: a change of any of its rows starts the
/// count over, else it grows. The rules that now wait for the question whether
/// they may run by themselves are returned.
fn count_oks(
    index: &Index,
    request: &MailRunRequest,
    filed_rules: Vec<RuleId>,
) -> Result<Vec<(RuleId, u32)>, SortError> {
    let mut ask = Vec::new();
    for rule in filed_rules {
        let mut entries = request.entries.iter();
        if entries.any(|entry| entry.rule == Some(rule) && entry.changed) {
            index.reset_unchanged_oks(rule)?;
            continue;
        }
        let oks = index.count_unchanged_ok(rule)?;
        let waits_for_ok = index.rule_mail(rule)?.stage == RuleStage::WithOk;
        if waits_for_ok && oks >= UNCHANGED_OKS_FOR_AUTOMATIC {
            ask.push((rule, oks));
        }
    }
    Ok(ask)
}

fn file_mail(
    log: &mut RunLog<'_>,
    server: &dyn MailServer,
    staging: &mut Staging,
    entry: &MailRunEntry,
) -> Result<MailOutcome, SortError> {
    let mut staged: Vec<(&MailRunAttachment, PathBuf)> = Vec::new();
    let wanted = entry.attachments.iter();
    for attachment in wanted.filter(|found| !found.places.is_empty()) {
        let bytes = match server.fetch_attachment(&entry.place, &attachment.part) {
            Ok(bytes) => bytes,
            Err(MailServerError::Gone) => return Ok(MailOutcome::GoneOnServer),
            Err(err) => return Ok(MailOutcome::ServerFailed(err)),
        };
        let path = staging.put(&bytes)?;
        match hash_path(&path) {
            Ok(hash) if hash == attachment.hash => staged.push((attachment, path)),
            Ok(_) => return Ok(MailOutcome::AttachmentChanged),
            Err(err) => {
                let failed = MailServerError::Failed(err.to_string());
                return Ok(MailOutcome::ServerFailed(failed));
            }
        }
    }
    let mut placed: Vec<PathBuf> = Vec::new();
    for (attachment, from) in &staged {
        for place in &attachment.places {
            match file_attachment(log, staging, place, from, attachment)? {
                Ok(file) => placed.push(file),
                Err(problem) => return Ok(MailOutcome::Incomplete(problem)),
            }
        }
    }
    // The files are filed; a mail the server does not move stays.
    let named_folder = entry.move_to_folder.as_ref();
    let move_to = named_folder.filter(|folder| **folder != entry.place.folder);
    if let Some(folder) = move_to {
        let to = match server.move_mail(&entry.place, folder) {
            Ok(place) => place,
            Err(err) => return Ok(MailOutcome::MoveFailed(err.to_string())),
        };
        let batch = log.run_or_empty()?;
        log.access().with_index(|index| {
            mail_went(index, entry.mail, &entry.place, to.as_ref())?;
            Ok(index.record_mail_move(&NewMailMove {
                batch,
                mail: entry.mail,
                account: entry.place.account.clone(),
                from_folder: entry.place.folder.clone(),
                to_folder: folder.clone(),
                to,
            })?)
        })?;
    }
    Ok(MailOutcome::Filed {
        files: placed.len(),
        moved: move_to.is_some(),
        placed,
    })
}

/// Where the attachment lies now, or why it was not filed.
fn file_attachment(
    log: &mut RunLog<'_>,
    staging: &Staging,
    place: &RunPlace,
    from: &Path,
    attachment: &MailRunAttachment,
) -> Result<Result<PathBuf, PlaceOutcome>, SortError> {
    let target = match log.target_of(place) {
        Ok(target) => target,
        Err(problem) => return Ok(Err(problem)),
    };
    let mut to = target.path.join(&place.relative);
    let is_taken = fs::symlink_metadata(&to).is_ok();
    // What an earlier run or an earlier mail of this run wrote is there.
    if is_taken && hash_path(&to).is_ok_and(|there| there == attachment.hash) {
        return Ok(Ok(to));
    }
    let answer = attachment.on_taken.filter(|_| is_taken);
    let refused = match answer {
        None if is_taken => Some(SkipReason::TargetExists),
        Some(NameAnswer::Replace) => trash_old(log, &target.path, &to)?,
        None | Some(NameAnswer::Suffix) => None,
    };
    if let Some(reason) = refused {
        return Ok(Err(PlaceOutcome::Skipped(reason)));
    }
    if answer == Some(NameAnswer::Suffix) {
        to = free_name_beside(&to);
    }
    let item = ExecutionItem {
        from: from.to_path_buf(),
        to,
        expected_hash: attachment.hash,
        document_id: Some(attachment.document),
        // The staged file goes away: the index must not take it for the
        // place of the document, nor the undo ask for it.
        duplicate: true,
        rule: place.rule,
    };
    // The undo takes the batches back last to first: after a replacement the new file
    // has a batch of its own that is newer than the one that holds the old file's trash.
    let own_batch = answer == Some(NameAnswer::Replace);
    let outcome = log.file(&staging.root, &target, Transfer::Copy, &item, own_batch)?;
    Ok(match outcome {
        PlaceOutcome::Done => Ok(item.to),
        problem => Err(problem),
    })
}

/// The file that lies at `old` goes to the trash as a batch of the run; the reason when it
/// could not.
fn trash_old(
    log: &mut RunLog<'_>,
    root: &Path,
    old: &Path,
) -> Result<Option<SkipReason>, SortError> {
    log.run_or_empty()?;
    log.access().with_index(|index| {
        let trashed = trash_replaced(index, log.name(), root, old, log.access().trash.as_ref())?;
        log.join(index, trashed.batch)?;
        Ok(trashed.refused)
    })
}

fn mail_went(
    index: &Index,
    mail: DocumentId,
    from: &MailPlace,
    to: Option<&MailPlace>,
) -> Result<(), SortError> {
    index.remove_location(mail, from)?;
    if let Some(place) = to {
        index.add_location(mail, place)?;
    }
    Ok(())
}

/// Takes the files of the run back as `SortingAccess::undo` does, then moves
/// the mails the run moved to their folder again; with `only` those of one
/// mail, and the run counts as undone once nothing of it is left. A mail that
/// cannot go back is listed; the others still go. Only a failing undo of the
/// files is an error, and then no mail was touched.
pub fn undo_mail_run(
    access: &SortingAccess,
    server: &dyn MailServer,
    batch: BatchId,
    only: Option<DocumentId>,
) -> Result<MailUndoReport, String> {
    let _work = access.index_work.begin();
    let (files, moves) = access.with_index(|index| {
        let of_batch = index.batch_info(batch)?.and_then(|info| info.run);
        let run = of_batch.unwrap_or(batch);
        let written = match only {
            Some(mail) => files_of_mail(index, run, mail)?,
            None => Vec::new(),
        };
        let is_written = |item: &JournalItem| written.contains(&item.to);
        let items = only.map(|_| &is_written as &dyn Fn(&JournalItem) -> bool);
        let files = undo_run_matching(index, access.trash.as_ref(), batch, items)
            .map_err(SortError::Failed)?;
        Ok((files, index.mail_moves_of(run)?))
    })?;
    let mut report = MailUndoReport {
        files,
        ..MailUndoReport::default()
    };
    let is_wanted =
        |moved: &MailMove| !moved.is_undone && only.is_none_or(|mail| moved.mail == mail);
    for moved in moves.into_iter().rev().filter(is_wanted) {
        match move_back(access, server, &moved)? {
            None => report.mails_moved_back += 1,
            Some(reason) => report.mails_left.push((moved.mail, reason)),
        }
    }
    Ok(report)
}

/// Where the attachments of `mail` were written by the batches of the run.
fn files_of_mail(index: &Index, run: BatchId, mail: DocumentId) -> Result<Vec<PathBuf>, SortError> {
    let mut batches = index.batches_of_run(run)?;
    if batches.is_empty() {
        batches.push(run);
    }
    let mut written = Vec::new();
    let mut trashed = Vec::new();
    for batch in batches {
        let items = index.journal_items(batch)?;
        if index.batch_transfer(batch)? == Some(Transfer::Trash) {
            trashed.extend(
                items
                    .iter()
                    .map(|item| (item.from.clone(), item.to.clone())),
            );
        }
        for item in items {
            let Some(document) = item.document_id else {
                continue;
            };
            let headers = index.mails_with_attachment(document)?;
            if headers.iter().any(|header| header.id == mail) {
                written.push(item.to);
            }
        }
    }
    // A file the mail replaced went to the trash from the place its new file lies at.
    trashed.retain(|(from, _)| written.contains(from));
    written.extend(trashed.into_iter().map(|(_, to)| to));
    Ok(written)
}

/// Why the mail stays where it is; `None` when it went back.
fn move_back(
    access: &SortingAccess,
    server: &dyn MailServer,
    moved: &MailMove,
) -> Result<Option<String>, SortError> {
    let known = match &moved.to {
        Some(place) => Some(place.clone()),
        None => access
            .with_index(|index| Ok(index.mail_places(moved.mail)?))?
            .into_iter()
            .find(|place| place.account == moved.account && place.folder == moved.to_folder),
    };
    let Some(place) = known else {
        let unknown = "the place of the mail after the move is not known";
        return Ok(Some(unknown.to_owned()));
    };
    let back = match server.move_mail(&place, &moved.from_folder) {
        Ok(back) => back,
        Err(err) => return Ok(Some(err.to_string())),
    };
    access.with_index(|index| {
        mail_went(index, moved.mail, &place, back.as_ref())?;
        Ok(index.mark_mail_move_undone(moved.id)?)
    })?;
    Ok(None)
}

/// Fetches every attachment of `mail` at `place` and writes hash and text into the index again:
/// the index then holds what the server holds now, and a new plan replaces the old one for the
/// mail. Returns how many attachments were read. Nothing is filed.
pub fn reread_mail(
    access: &SortingAccess,
    server: &dyn MailServer,
    place: &MailPlace,
    mail: DocumentId,
) -> Result<usize, SortError> {
    let _work = access.index_work.begin();
    let attachments = access.with_index(|index| Ok(index.attachments_of(mail)?))?;
    let mut staging = Staging::new()?;
    for attachment in &attachments {
        let (part, file_name) = (&attachment.part, &attachment.file_name);
        let bytes = server.fetch_attachment(place, part)?;
        let hash = hash_path(&staging.put(&bytes)?)?;
        let digits: String = hash.0.iter().map(|byte| format!("{byte:02x}")).collect();
        let is_plain =
            |ext: &str| !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric());
        let name = match file_name.rsplit_once('.') {
            Some((_, extension)) if is_plain(extension) => format!("{digits}.{extension}"),
            _ => digits,
        };
        let content = match access.text_chain.read_bytes(&name, &bytes) {
            Ok(ChainReading::Text(found)) => found,
            Ok(ChainReading::NoText { .. }) | Err(_) => String::new(),
        };
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        access.with_index(|index| {
            index.link_attachment(mail, part, file_name, &hash, size, &content)?;
            Ok(())
        })?;
    }
    Ok(attachments.len())
}

/// A folder of the system's temporary files that only the user can read, taken
/// away again when the run is over.
struct Staging {
    root: PathBuf,
    staged: usize,
    _dir: tempfile::TempDir,
}

impl Staging {
    fn new() -> Result<Self, SortError> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("ncrs-mail-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            builder.permissions(fs::Permissions::from_mode(0o700))
        };
        let dir = builder.tempdir()?;
        Ok(Self {
            root: canonical_path(dir.path())?,
            staged: 0,
            _dir: dir,
        })
    }

    fn put(&mut self, bytes: &[u8]) -> Result<PathBuf, SortError> {
        self.staged += 1;
        let path = self.root.join(self.staged.to_string());
        fs::write(&path, bytes)?;
        // The copy into the target carries this mark on (`origin_mark`).
        ncrs_fs::mark_downloaded(&path, "imap:")?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::Staging;

    #[test]
    fn two_runs_started_at_once_never_share_a_staging_folder() {
        let stagings: Vec<Staging> = std::iter::repeat_with(|| Staging::new().unwrap())
            .take(64)
            .collect();
        let mut folders: Vec<_> = stagings
            .iter()
            .map(|staging| staging.root.clone())
            .collect();
        folders.sort();
        folders.dedup();
        assert_eq!(folders.len(), stagings.len());
    }
}
