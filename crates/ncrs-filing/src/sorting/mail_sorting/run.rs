//! Carries out a mail plan. Each attachment is fetched from the server and
//! checked against the hash the plan saw before anything is written, so a mail
//! that changed begins nothing. The bytes pass a staging folder and reach the
//! targets as copies through the journal of the files, so an undo takes them
//! away again; moving the mail afterwards is recorded for the undo, too.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ncrs_fs::transfer::Progress;
use ncrs_index::{
    BatchId, BatchKind, DocumentId, Index, JournalItem, MailMove, MailPlace, NewMailMove, RuleId,
    RuleStage, TargetId, Transfer, UNCHANGED_OKS_FOR_AUTOMATIC,
};
use ncrs_intake::{canonical_path, hash_path};

use super::{
    MailOutcome, MailRunAttachment, MailRunEntry, MailRunReport, MailRunRequest, MailServer,
    MailServerError, MailUndoReport, NameAnswer,
};
use crate::chat_work::{undo_run, undo_run_matching};
use crate::execute::{
    free_name_beside, open_run_batch, run_one, trash_replaced, ExecutionItem, ItemOutcome,
    RunPlaces, SkipReason,
};
use crate::sorting::access::{text, SortingAccess};
use crate::sorting::ready::TargetState;
use crate::sorting::run::{is_usable, PlaceOutcome, RunError, RunPlace};

/// Runs `request`. Nothing is written while a target waits.
pub fn run_mail<P: Progress>(
    access: &SortingAccess,
    server: &dyn MailServer,
    request: &MailRunRequest,
    progress: &mut P,
) -> Result<MailRunReport, RunError> {
    let _work = access.index_work.begin();
    let waiting = access.waiting(&request.source.targets);
    if !waiting.is_empty() {
        return Err(RunError::Waiting(waiting));
    }
    let present = access
        .with_index(|index| present_mails(index, request))
        .map_err(RunError::Index)?;
    let staging = Staging::new().map_err(RunError::Index)?;
    let mut job = Job {
        access,
        server,
        request,
        staging,
        present,
        batches: Vec::new(),
    };
    let result = job.all(progress);
    let closed = job.close();
    let entries = result.map_err(RunError::Index)?;
    closed.map_err(RunError::Index)?;
    if let Some(first) = job.batches.first() {
        let rules = filed_rules(request, &entries);
        access
            .with_index(|index| index.record_mail_run_rules(first.id, &rules).map_err(text))
            .map_err(RunError::Index)?;
    }
    let ask_automatic = if request.automatic {
        Vec::new()
    } else {
        access
            .with_index(|index| count_oks(index, request, &entries))
            .map_err(RunError::Index)?
    };
    Ok(MailRunReport {
        run: job.batches.first().map(|batch| batch.id),
        entries,
        ask_automatic,
    })
}

/// Takes the files of the run back as `SortingAccess::undo` does, then moves
/// the mails the run moved to their folder again. A mail that cannot go back is
/// listed; the others still go. Only a failing undo of the files is an error,
/// and then no mail was touched.
pub fn undo_mail_run(
    access: &SortingAccess,
    server: &dyn MailServer,
    batch: BatchId,
) -> Result<MailUndoReport, String> {
    let _work = access.index_work.begin();
    let files = access.with_index(|index| undo_run(index, access.trash.as_ref(), batch))?;
    let moves = access.with_index(|index| {
        let run = index
            .batch_info(batch)
            .map_err(text)?
            .and_then(|info| info.run)
            .unwrap_or(batch);
        index.mail_moves_of(run).map_err(text)
    })?;
    let mut report = MailUndoReport {
        files,
        ..MailUndoReport::default()
    };
    for moved in moves.into_iter().rev().filter(|found| !found.is_undone) {
        match move_back(access, server, &moved)? {
            Ok(()) => report.mails_moved_back += 1,
            Err(reason) => report.mails_left.push((moved.mail, reason)),
        }
    }
    Ok(report)
}

/// Takes one mail of the run back: the files its attachments wrote go, then the
/// mail goes to its folder again. The other mails of the run stay as they are;
/// the run counts as undone once nothing of it is left.
pub fn undo_mail_item(
    access: &SortingAccess,
    server: &dyn MailServer,
    batch: BatchId,
    mail: DocumentId,
) -> Result<MailUndoReport, String> {
    let _work = access.index_work.begin();
    let (run, files) = access.with_index(|index| {
        let run = index
            .batch_info(batch)
            .map_err(text)?
            .and_then(|info| info.run)
            .unwrap_or(batch);
        let written = files_of_mail(index, run, batch, mail)?;
        let only = |item: &JournalItem| written.contains(&item.to);
        let files = undo_run_matching(index, access.trash.as_ref(), batch, Some(&only))?;
        Ok((run, files))
    })?;
    let moves = access.with_index(|index| index.mail_moves_of(run).map_err(text))?;
    let mut report = MailUndoReport {
        files,
        ..MailUndoReport::default()
    };
    for moved in moves
        .into_iter()
        .filter(|found| found.mail == mail && !found.is_undone)
    {
        match move_back(access, server, &moved)? {
            Ok(()) => report.mails_moved_back += 1,
            Err(reason) => report.mails_left.push((moved.mail, reason)),
        }
    }
    Ok(report)
}

/// Where the attachments of `mail` were written by the batches of the run.
fn files_of_mail(
    index: &Index,
    run: BatchId,
    batch: BatchId,
    mail: DocumentId,
) -> Result<Vec<PathBuf>, String> {
    let mut batches = index.batches_of_run(run).map_err(text)?;
    if batches.is_empty() {
        batches.push(batch);
    }
    let mut written = Vec::new();
    for part in &batches {
        for item in index.journal_items(*part).map_err(text)? {
            let Some(document) = item.document_id else {
                continue;
            };
            let belongs = index
                .mails_with_attachment(document)
                .map_err(text)?
                .iter()
                .any(|header| header.id == mail);
            if belongs {
                written.push(item.to);
            }
        }
    }
    // A file the mail replaced went to the trash from the place its new file lies at.
    let new_files = written.clone();
    for part in &batches {
        if index.batch_transfer(*part).map_err(text)? != Some(Transfer::Trash) {
            continue;
        }
        for item in index.journal_items(*part).map_err(text)? {
            if new_files.contains(&item.from) {
                written.push(item.to);
            }
        }
    }
    Ok(written)
}

/// The outer error is the index; the inner one is why this mail stays.
fn move_back(
    access: &SortingAccess,
    server: &dyn MailServer,
    moved: &MailMove,
) -> Result<Result<(), String>, String> {
    let known = match &moved.to {
        Some(place) => Some(place.clone()),
        None => access.with_index(|index| {
            Ok(index
                .mail_places(moved.mail)
                .map_err(text)?
                .into_iter()
                .find(|place| place.account == moved.account && place.folder == moved.to_folder))
        })?,
    };
    let Some(place) = known else {
        return Ok(Err(
            "the place of the mail after the move is not known".to_owned()
        ));
    };
    let back = match server.move_mail(&place, &moved.from_folder) {
        Ok(back) => back,
        Err(err) => return Ok(Err(err.to_string())),
    };
    access.with_index(|index| {
        index.remove_location(moved.mail, &place).map_err(text)?;
        if let Some(again) = &back {
            index.add_location(moved.mail, again).map_err(text)?;
        }
        index.mark_mail_move_undone(moved.id).map_err(text)
    })?;
    Ok(Ok(()))
}

/// The mails of the source folder that the server still has, by document.
fn present_mails(
    index: &Index,
    request: &MailRunRequest,
) -> Result<HashMap<DocumentId, Vec<MailPlace>>, String> {
    let mut present: HashMap<DocumentId, Vec<MailPlace>> = HashMap::new();
    let mails = index
        .mails_in(&request.source.account, &request.source.folder)
        .map_err(text)?;
    for mail in mails
        .into_iter()
        .filter(|found| found.header.gone_since.is_none())
    {
        present.entry(mail.header.id).or_default().push(mail.place);
    }
    Ok(present)
}

/// The rules of the entries that filed, each once; the undo asks about them.
fn filed_rules(request: &MailRunRequest, entries: &[(DocumentId, MailOutcome)]) -> Vec<RuleId> {
    let mut rules: Vec<RuleId> = Vec::new();
    for entry in &request.entries {
        let filed = entries
            .iter()
            .any(|(mail, outcome)| *mail == entry.mail && is_filed(outcome));
        if let (true, Some(rule)) = (filed, entry.rule) {
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
    }
    rules
}

fn is_filed(outcome: &MailOutcome) -> bool {
    matches!(
        outcome,
        MailOutcome::Filed { .. } | MailOutcome::MoveFailed(_)
    )
}

/// Once per rule that filed something: a change of any of its rows starts the
/// count over, else it grows. The rules that now wait for the question whether
/// they may run by themselves are returned.
fn count_oks(
    index: &Index,
    request: &MailRunRequest,
    outcomes: &[(DocumentId, MailOutcome)],
) -> Result<Vec<(RuleId, u32)>, String> {
    let mut filed_rules: Vec<RuleId> = Vec::new();
    for (entry, (_, outcome)) in request.entries.iter().zip(outcomes) {
        if let Some(rule) = entry.rule.filter(|_| is_filed(outcome)) {
            if !filed_rules.contains(&rule) {
                filed_rules.push(rule);
            }
        }
    }
    let mut ask = Vec::new();
    for rule in filed_rules {
        let changed = request
            .entries
            .iter()
            .any(|entry| entry.rule == Some(rule) && entry.changed);
        if changed {
            index.reset_unchanged_oks(rule).map_err(text)?;
            continue;
        }
        let oks = index.count_unchanged_ok(rule).map_err(text)?;
        let waiting_for_ok = index.rule_mail(rule).map_err(text)?.stage == RuleStage::WithOk;
        if waiting_for_ok && oks >= UNCHANGED_OKS_FOR_AUTOMATIC {
            ask.push((rule, oks));
        }
    }
    Ok(ask)
}

/// A folder of the system's temporary files that only the user can read, taken
/// away again when the run is over.
pub(in crate::sorting::mail_sorting) struct Staging {
    dir: PathBuf,
    staged: usize,
}

impl Staging {
    pub(in crate::sorting::mail_sorting) fn new() -> Result<Self, String> {
        // The clock ticks in microseconds on macOS, so two runs started at once had the same
        // folder, wrote over each other's files and took the folder from under each other.
        static STARTED: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let mut builder = fs::DirBuilder::new();
        // A folder that is there already is an error, so it is never taken over.
        builder.recursive(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700)
        };
        let wanted = loop {
            let run = STARTED.fetch_add(1, Ordering::Relaxed);
            let wanted = std::env::temp_dir()
                .join(format!("ncrs-mail-{}-{stamp}-{run}", std::process::id()));
            match builder.create(&wanted) {
                Ok(()) => break wanted,
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(text(err)),
            }
        };
        let dir = canonical_path(&wanted).map_err(text)?;
        Ok(Self { dir, staged: 0 })
    }

    pub(in crate::sorting::mail_sorting) fn put(
        &mut self,
        bytes: &[u8],
    ) -> Result<PathBuf, String> {
        self.staged += 1;
        let path = self.dir.join(self.staged.to_string());
        fs::write(&path, bytes).map_err(text)?;
        // The copy into the target carries this mark on (`origin_mark`).
        ncrs_fs::mark_downloaded(&path, "imap:").map_err(text)?;
        Ok(path)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _best_effort = fs::remove_dir_all(&self.dir);
    }
}

struct Batch {
    id: BatchId,
    /// `None` for the batch that only holds the moves of mails.
    target: Option<TargetId>,
}

struct Job<'a> {
    access: &'a SortingAccess,
    server: &'a dyn MailServer,
    request: &'a MailRunRequest,
    staging: Staging,
    present: HashMap<DocumentId, Vec<MailPlace>>,
    /// Opened when the first file or move needs one; the first is the id of the run.
    batches: Vec<Batch>,
}

impl Job<'_> {
    fn all<P: Progress>(
        &mut self,
        progress: &mut P,
    ) -> Result<Vec<(DocumentId, MailOutcome)>, String> {
        let request = self.request;
        let total = request.entries.len();
        let mut outcomes = Vec::with_capacity(total);
        let mut stopped = false;
        for (done, entry) in request.entries.iter().enumerate() {
            let outcome = if stopped {
                MailOutcome::Incomplete(PlaceOutcome::Skipped(SkipReason::Cancelled))
            } else {
                self.entry(entry)?
            };
            outcomes.push((entry.mail, outcome));
            stopped = stopped || progress.advanced(done + 1, total).is_err();
        }
        Ok(outcomes)
    }

    fn entry(&mut self, entry: &MailRunEntry) -> Result<MailOutcome, String> {
        let is_there = self
            .present
            .get(&entry.mail)
            .is_some_and(|places| places.contains(&entry.place));
        if !is_there {
            return Ok(MailOutcome::MovedAway);
        }
        let mut staged: Vec<(&MailRunAttachment, PathBuf)> = Vec::new();
        for attachment in entry
            .attachments
            .iter()
            .filter(|found| !found.places.is_empty())
        {
            let bytes = match self.server.fetch_attachment(&entry.place, &attachment.part) {
                Ok(bytes) => bytes,
                Err(MailServerError::Gone) => return Ok(MailOutcome::GoneOnServer),
                Err(err) => return Ok(MailOutcome::ServerFailed(err)),
            };
            let path = self.staging.put(&bytes)?;
            match hash_path(&path) {
                Ok(hash) if hash == attachment.hash => staged.push((attachment, path)),
                Ok(_) => return Ok(MailOutcome::AttachmentChanged),
                Err(err) => {
                    return Ok(MailOutcome::ServerFailed(MailServerError::Failed(
                        err.to_string(),
                    )))
                }
            }
        }
        let mut files = 0;
        let mut placed: Vec<PathBuf> = Vec::new();
        for (attachment, from) in &staged {
            for place in &attachment.places {
                match self.place(place, from, attachment)? {
                    (PlaceOutcome::Done, at) => {
                        files += 1;
                        placed.extend(at);
                    }
                    (problem, _) => return Ok(MailOutcome::Incomplete(problem)),
                }
            }
        }
        match &entry.move_to_folder {
            Some(folder) if *folder != entry.place.folder => {
                self.move_after(entry, folder, files, placed)
            }
            _ => Ok(MailOutcome::Filed {
                files,
                moved: false,
                placed,
            }),
        }
    }

    fn place(
        &mut self,
        place: &RunPlace,
        from: &Path,
        attachment: &MailRunAttachment,
    ) -> Result<(PlaceOutcome, Option<PathBuf>), String> {
        let (id, relative) = (&place.target, place.relative.as_path());
        let is_allowed = self.request.source.targets.contains(id) && is_usable(relative);
        let (Some(target), true) = (self.access.target(id), is_allowed) else {
            return Ok((PlaceOutcome::BadPlace, None));
        };
        if let TargetState::Waiting(reason) = self.access.target_state(id) {
            return Ok((PlaceOutcome::Waiting(reason), None));
        }
        let mut to = target.path.join(relative);
        let mut replaces = false;
        if fs::symlink_metadata(&to).is_ok() {
            // What an earlier run or an earlier mail of this run wrote is there.
            if hash_path(&to).is_ok_and(|there| there == attachment.hash) {
                return Ok((PlaceOutcome::Done, Some(to)));
            }
            match attachment.on_taken {
                None => return Ok((PlaceOutcome::Skipped(SkipReason::TargetExists), None)),
                Some(NameAnswer::Suffix) => to = free_name_beside(&to),
                Some(NameAnswer::Replace) => {
                    if let Some(reason) = self.trash_old(&target.path, &to)? {
                        return Ok((PlaceOutcome::Skipped(reason), None));
                    }
                    replaces = true;
                }
            }
        }
        let places = RunPlaces {
            source: &self.staging.dir,
            target: &target.path,
            inside_target: false,
        };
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
        let open = self
            .batches
            .iter()
            .find(|batch| batch.target.as_ref() == Some(id))
            .map(|batch| batch.id)
            .filter(|_| !replaces);
        let run = self.batches.first().map(|batch| batch.id);
        let (batch, outcome) = self.access.with_index(|index| {
            let batch = match open {
                Some(batch) => batch,
                None => {
                    let name = &self.request.name;
                    let batch =
                        open_run_batch(index, BatchKind::Hermes, name, Transfer::Copy, &places)
                            .map_err(text)?;
                    index.join_run(batch, run.unwrap_or(batch)).map_err(text)?;
                    index
                        .record_mail_run(batch, self.request.automatic)
                        .map_err(text)?;
                    batch
                }
            };
            Ok((batch, run_one(index, batch, Transfer::Copy, &places, &item)))
        })?;
        if open.is_none() {
            self.batches.push(Batch {
                id: batch,
                target: Some(id.clone()),
            });
        }
        // An error leaves the journal entry `pending` for `reconcile`.
        match outcome.map_err(text)? {
            ItemOutcome::Moved => Ok((PlaceOutcome::Done, Some(item.to))),
            ItemOutcome::Skipped(reason) => Ok((PlaceOutcome::Skipped(reason), None)),
        }
    }

    /// The file that lies at `old` goes to the trash as a batch of the run; the reason when it
    /// could not.
    fn trash_old(&mut self, root: &Path, old: &Path) -> Result<Option<SkipReason>, String> {
        if self.batches.is_empty() {
            self.run_batch()?;
        }
        let run = self.batches.first().map(|batch| batch.id);
        let name = &self.request.name;
        let automatic = self.request.automatic;
        let trash = self.access.trash.as_ref();
        self.access.with_index(|index| {
            let trashed = trash_replaced(index, name, root, old, trash).map_err(text)?;
            index
                .join_run(trashed.batch, run.unwrap_or(trashed.batch))
                .map_err(text)?;
            index
                .record_mail_run(trashed.batch, automatic)
                .map_err(text)?;
            Ok(trashed.refused)
        })
    }

    /// The files are filed; a mail the server does not move stays.
    fn move_after(
        &mut self,
        entry: &MailRunEntry,
        folder: &str,
        files: usize,
        placed: Vec<PathBuf>,
    ) -> Result<MailOutcome, String> {
        let moved_to = match self.server.move_mail(&entry.place, folder) {
            Ok(place) => place,
            Err(err) => return Ok(MailOutcome::MoveFailed(err.to_string())),
        };
        let run = self.run_batch()?;
        self.access.with_index(|index| {
            index
                .remove_location(entry.mail, &entry.place)
                .map_err(text)?;
            if let Some(place) = &moved_to {
                index.add_location(entry.mail, place).map_err(text)?;
            }
            index
                .record_mail_move(&NewMailMove {
                    batch: run,
                    mail: entry.mail,
                    account: entry.place.account.clone(),
                    from_folder: entry.place.folder.clone(),
                    to_folder: folder.to_owned(),
                    to: moved_to.clone(),
                })
                .map_err(text)
        })?;
        Ok(MailOutcome::Filed {
            files,
            moved: true,
            placed,
        })
    }

    /// The first batch of the run; one that holds no files when a mail is only
    /// moved.
    fn run_batch(&mut self) -> Result<BatchId, String> {
        if let Some(first) = self.batches.first() {
            return Ok(first.id);
        }
        let batch = self.access.with_index(|index| {
            let batch = index
                .begin_named_batch(BatchKind::Hermes, &self.request.name, Transfer::Copy)
                .map_err(text)?;
            index.join_run(batch, batch).map_err(text)?;
            index
                .record_mail_run(batch, self.request.automatic)
                .map_err(text)?;
            Ok(batch)
        })?;
        self.batches.push(Batch {
            id: batch,
            target: None,
        });
        Ok(batch)
    }

    fn close(&self) -> Result<(), String> {
        for batch in &self.batches {
            self.access
                .with_index(|index| index.finish_batch(batch.id).map_err(text))?;
        }
        Ok(())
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
        let mut folders: Vec<_> = stagings.iter().map(|staging| staging.dir.clone()).collect();
        folders.sort();
        folders.dedup();
        assert_eq!(folders.len(), stagings.len());
    }
}
