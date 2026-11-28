//! What the activity page asks of mail runs besides reading them: taking a
//! run back.

use ncrs_index::{BatchId, DocumentId, JournalState, RuleId, RuleStage};

use super::*;
use crate::sorting::{undo_mail_item, undo_mail_run, MailServer, SortingAccess};

/// What taking a run back came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityUndo {
    pub undone: usize,
    pub left: usize,
    pub mails_moved_back: usize,
    pub mails_left: Vec<(DocumentId, String)>,
    /// The files that stayed where they are.
    pub stayed: Vec<PathBuf>,
    /// The rules of a run that ran by itself that are still automatic: ask
    /// what becomes of them.
    pub ask_rules: Vec<(RuleId, String)>,
}

/// Takes the run back: with `mail_server` a run of mail (its mails go back to
/// their folder), without it a run of files.
pub fn undo_activity_run(
    access: &SortingAccess,
    mail_server: Option<&dyn MailServer>,
    run: BatchId,
) -> Result<ActivityUndo, String> {
    let ask_rules = if mail_server.is_some() {
        rules_still_automatic(access, run)?
    } else {
        Vec::new()
    };
    let (files, mails_moved_back, mails_left) = match mail_server {
        Some(server) => {
            let report = undo_mail_run(access, server, run)?;
            (report.files, report.mails_moved_back, report.mails_left)
        }
        None => (access.undo(run)?, 0, Vec::new()),
    };
    Ok(ActivityUndo {
        undone: files.undone,
        left: files.left,
        mails_moved_back,
        mails_left,
        stayed: stayed_files(access, run)?,
        ask_rules,
    })
}

fn rules_still_automatic(
    access: &SortingAccess,
    run: BatchId,
) -> Result<Vec<(RuleId, String)>, String> {
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let failed = |err: ncrs_index::IndexError| err.to_string();
    if index.mail_run_is_automatic(run).map_err(failed)? != Some(true) {
        return Ok(Vec::new());
    }
    let mut asked = Vec::new();
    for rule in index.mail_run_rules(run).map_err(failed)? {
        let is_automatic = index.rule_mail(rule).map_err(failed)?.stage == RuleStage::Automatic;
        if let (true, Some(found)) = (is_automatic, index.rule(rule).map_err(failed)?) {
            asked.push((rule, found.spec.name.unwrap_or(found.spec.filing_pattern)));
        }
    }
    Ok(asked)
}

fn stayed_files(access: &SortingAccess, run: BatchId) -> Result<Vec<PathBuf>, String> {
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let mut batches = index.batches_of_run(run).map_err(failed)?;
    if batches.is_empty() {
        batches.push(run);
    }
    let mut stayed = Vec::new();
    for batch in batches {
        stayed.extend(
            index
                .journal_items(batch)
                .map_err(failed)?
                .into_iter()
                .filter(|item| item.state == JournalState::UndoSkipped)
                .map(|item| item.to),
        );
    }
    Ok(stayed)
}

/// Takes one mail of a run back; the run stays open while other mails are
/// still filed. No question about the rules follows: the run is not taken back.
pub fn undo_activity_mail(
    access: &SortingAccess,
    server: &dyn MailServer,
    run: BatchId,
    mail: DocumentId,
) -> Result<ActivityUndo, String> {
    let report = undo_mail_item(access, server, run, mail)?;
    Ok(ActivityUndo {
        undone: report.files.undone,
        left: report.files.left,
        mails_moved_back: report.mails_moved_back,
        mails_left: report.mails_left,
        stayed: stayed_files(access, run)?,
        ask_rules: Vec::new(),
    })
}
