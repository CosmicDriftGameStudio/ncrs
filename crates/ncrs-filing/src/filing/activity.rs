//! The runs of the activity page: what each moved, and for a run of mail the
//! mails, the folder they went to and the rules.

use std::path::PathBuf;

use ncrs_index::{
    BatchId, BatchInfo, BatchKind, DocumentId, Index, JournalItem, JournalState, RuleId, RuleMail,
    RuleStage,
};

/// One run that moved files: what started it, when it ended and what it
/// moved, from where to where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityBatch {
    pub kind: BatchKind,
    /// The first batch of the run: what an undo is asked for.
    pub run: BatchId,
    /// Unix seconds; the start when the run did not end.
    pub at: i64,
    pub undone: bool,
    /// Unix seconds of the undo, when the whole run is taken back.
    pub undone_at: Option<i64>,
    /// The files, taken back or not.
    pub moves: Vec<(PathBuf, PathBuf)>,
    /// Files an undo left where they are.
    pub stayed: Vec<PathBuf>,
    /// Set for a run of mail.
    pub mail: Option<MailRun>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRun {
    /// The run did not wait for the user's OK.
    pub automatic: bool,
    pub mails: Vec<ActivityMail>,
    /// The rules whose rows the run filed, as far as the run recorded them.
    pub rules: Vec<(RuleId, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityMail {
    pub mail: DocumentId,
    pub sender: String,
    pub subject: String,
    /// The id of the mail account.
    pub account: String,
    /// The attachments the run wrote.
    pub files: Vec<PathBuf>,
    pub moved: Option<ActivityMailMove>,
    /// Its files are taken back and it is back in its folder: nothing of it
    /// is left to take back.
    pub is_undone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityMailMove {
    pub from_folder: String,
    pub to_folder: String,
    /// The mail is back in its folder.
    pub is_back: bool,
}

/// A run while its batches are collected.
pub(in crate::filing) struct GroupedRun {
    pub activity: ActivityBatch,
    pub documents: Vec<(DocumentId, PathBuf)>,
    pub undone_files: Vec<PathBuf>,
    /// Items still `Moved`: nothing of the run was taken back for them.
    pub still_moved: usize,
    /// An undo went over the run: some item is `Undone` or `UndoSkipped`.
    pub undo_ran: bool,
}

pub(in crate::filing) fn grouped_by_run(
    recent: Vec<(BatchId, BatchInfo, Vec<JournalItem>)>,
) -> Vec<GroupedRun> {
    let mut grouped: Vec<GroupedRun> = Vec::new();
    for (id, info, items) in recent {
        let run = info.run.unwrap_or(id);
        let at = info.finished_at.unwrap_or(info.started_at);
        let undone = info.undone_at.is_some();
        if !grouped.iter().any(|group| group.activity.run == run) {
            grouped.push(GroupedRun {
                activity: ActivityBatch {
                    kind: info.kind,
                    run,
                    at,
                    undone: true,
                    undone_at: None,
                    moves: Vec::new(),
                    stayed: Vec::new(),
                    mail: None,
                },
                documents: Vec::new(),
                undone_files: Vec::new(),
                still_moved: 0,
                undo_ran: false,
            });
        }
        let Some(group) = grouped.iter_mut().find(|group| group.activity.run == run) else {
            continue;
        };
        group.activity.at = group.activity.at.max(at);
        group.activity.undone &= undone;
        group.activity.undone_at = group.activity.undone_at.max(info.undone_at);
        for item in items {
            match item.state {
                JournalState::Moved => group.still_moved += 1,
                JournalState::Undone | JournalState::UndoSkipped => group.undo_ran = true,
                _ => {}
            }
            if item.state == JournalState::UndoSkipped {
                group.activity.stayed.push(item.to.clone());
            }
            if item.state == JournalState::Undone {
                group.undone_files.push(item.to.clone());
            }
            if let Some(document) = item.document_id {
                group.documents.push((document, item.to.clone()));
            }
            group.activity.moves.push((item.from, item.to));
        }
    }
    grouped
}

impl GroupedRun {
    pub(in crate::filing) fn finish(mut self, index: &Index) -> Result<ActivityBatch, String> {
        self.activity.mail = mail_run(
            index,
            self.activity.run,
            &self.documents,
            &self.undone_files,
        )?;
        if self.activity.moves.is_empty() {
            // No file to take back: the run is undone when its mails are back.
            if let Some(mail) = &self.activity.mail {
                let all_back = !mail.mails.is_empty()
                    && mail
                        .mails
                        .iter()
                        .all(|listed| listed.moved.as_ref().is_some_and(|moved| moved.is_back));
                self.activity.undone = all_back;
            }
        }
        // An undo that left a file behind does not mark the batch (a later
        // undo may try it again), yet the run counts as taken back: nothing
        // of it is still filed.
        if !self.activity.undone && self.undo_ran && self.still_moved == 0 {
            self.activity.undone = true;
        }
        if !self.activity.undone {
            self.activity.undone_at = None;
        }
        Ok(self.activity)
    }
}

fn mail_run(
    index: &Index,
    run: BatchId,
    documents: &[(DocumentId, PathBuf)],
    undone_files: &[PathBuf],
) -> Result<Option<MailRun>, String> {
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let Some(automatic) = index.mail_run_is_automatic(run).map_err(failed)? else {
        return Ok(None);
    };
    let moves = index.mail_moves_of(run).map_err(failed)?;
    let mut mails: Vec<ActivityMail> = Vec::new();
    for (document, path) in documents {
        for header in index.mails_with_attachment(*document).map_err(failed)? {
            match mails.iter_mut().find(|listed| listed.mail == header.id) {
                Some(listed) => listed.files.push(path.clone()),
                None => mails.push(ActivityMail {
                    mail: header.id,
                    sender: header.sender,
                    subject: header.subject,
                    account: header.account,
                    files: vec![path.clone()],
                    moved: None,
                    is_undone: false,
                }),
            }
        }
    }
    // A run that only moved mails wrote no file: its mails come from the moves.
    for moved in &moves {
        if mails.iter().any(|listed| listed.mail == moved.mail) {
            continue;
        }
        if let Some(header) = index.mail_header(moved.mail).map_err(failed)? {
            mails.push(ActivityMail {
                mail: header.id,
                sender: header.sender,
                subject: header.subject,
                account: header.account,
                files: Vec::new(),
                moved: None,
                is_undone: false,
            });
        }
    }
    for listed in &mut mails {
        listed.moved = moves
            .iter()
            .find(|moved| moved.mail == listed.mail)
            .map(|moved| ActivityMailMove {
                from_folder: moved.from_folder.clone(),
                to_folder: moved.to_folder.clone(),
                is_back: moved.is_undone,
            });
        let files_are_back = listed.files.iter().all(|file| undone_files.contains(file));
        let is_back = listed.moved.as_ref().is_none_or(|moved| moved.is_back);
        listed.is_undone =
            files_are_back && is_back && (!listed.files.is_empty() || listed.moved.is_some());
    }
    let mut rules = Vec::new();
    for rule in index.mail_run_rules(run).map_err(failed)? {
        if let Some(found) = index.rule(rule).map_err(failed)? {
            rules.push((rule, found.spec.name.unwrap_or(found.spec.filing_pattern)));
        }
    }
    Ok(Some(MailRun {
        automatic,
        mails,
        rules,
    }))
}

/// A rule that works on mail, with how far it is from running by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityRuleStage {
    pub rule: RuleId,
    pub name: String,
    pub mail: RuleMail,
}

/// The rules that work on mail: they move mails, wait for OKs or run by
/// themselves.
pub(in crate::filing) fn mail_rule_stages(index: &Index) -> Result<Vec<ActivityRuleStage>, String> {
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let mut stages = Vec::new();
    for rule in index.rules().map_err(failed)? {
        let mail = index.rule_mail(rule.id).map_err(failed)?;
        let works_on_mail = mail.move_to_folder.is_some()
            || mail.stage == RuleStage::Automatic
            || mail.unchanged_oks > 0;
        if works_on_mail {
            stages.push(ActivityRuleStage {
                rule: rule.id,
                name: rule.spec.name.unwrap_or(rule.spec.filing_pattern),
                mail,
            });
        }
    }
    Ok(stages)
}
