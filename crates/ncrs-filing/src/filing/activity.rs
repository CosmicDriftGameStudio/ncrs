//! The runs of the activity page: what each moved, and for a run of mail the
//! mails, the folder they went to and the rules.

use std::path::PathBuf;

use crate::execute::{is_undecided_stay, StayReason};
use ncrs_index::{
    BatchId, BatchInfo, BatchKind, DocumentId, Index, JournalItem, JournalState, RuleId, RuleMail,
    RuleSpec, RuleStage,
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
    /// Files an undo left where they are and the user has not settled yet.
    pub stayed: Vec<PathBuf>,
    /// Why each of `stayed` stayed.
    pub stayed_why: Vec<(PathBuf, StayReason)>,
    /// What the run was called when it started: the instruction of a chat run.
    pub name: Option<String>,
    /// Set for a run of mail.
    pub mail: Option<MailRun>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRun {
    /// The run did not wait for the user's OK.
    pub automatic: bool,
    pub mails: Vec<ActivityMail>,
    /// The run was confirmed in the plan, not filed by one rule on its own: its name is the plan's.
    pub is_plan: bool,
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
                    stayed_why: Vec::new(),
                    name: info.name.clone(),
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
            if is_undecided_stay(&item) {
                group.activity.stayed.push(item.to.clone());
                group.activity.stayed_why.push((
                    item.to.clone(),
                    StayReason::of_journal(item.reason.as_deref()),
                ));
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
        is_plan: !automatic,
        rules,
    }))
}

/// A rule that works on mail, with how far it is from running by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityRuleStage {
    pub rule: RuleId,
    pub name: String,
    pub mail: RuleMail,
    /// The account the rule filed most mail from; `None` before its first run.
    pub account: Option<String>,
    /// The mails its runs moved, and of them the ones an undo moved back.
    pub filed_mails: u64,
    pub taken_back: u64,
    /// When (unix seconds) the rule switched to running by itself, if the index kept it.
    pub automatic_since: Option<i64>,
    /// The rule as it is kept: its conditions and where it files.
    pub spec: RuleSpec,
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
            let tally = index.rule_mail_tally(rule.id).map_err(failed)?;
            stages.push(ActivityRuleStage {
                rule: rule.id,
                name: rule
                    .spec
                    .name
                    .clone()
                    .unwrap_or_else(|| rule.spec.filing_pattern.clone()),
                mail,
                account: tally.account,
                filed_mails: tally.filed_mails,
                taken_back: tally.taken_back,
                automatic_since: index.rule_automatic_since(rule.id).map_err(failed)?,
                spec: rule.spec,
            });
        }
    }
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use ncrs_index::{ContentHash, NewJournalItem};
    use tempfile::TempDir;

    use super::*;

    fn index() -> (TempDir, Index) {
        let dir = TempDir::new().unwrap();
        let index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        (dir, index)
    }

    fn item(from: &str, to: &str, seed: u8) -> NewJournalItem {
        NewJournalItem {
            from: PathBuf::from(from),
            to: PathBuf::from(to),
            hash: ContentHash([seed; 32]),
            document_id: None,
            duplicate: false,
            rule: None,
            state: JournalState::Pending,
            reason: None,
        }
    }

    /// One batch with one moved file.
    fn moved_batch(index: &Index, kind: BatchKind, from: &str, to: &str, seed: u8) -> BatchId {
        let batch = index.begin_batch(kind).unwrap();
        let seq = index
            .add_journal_item(batch, &item(from, to, seed))
            .unwrap();
        index
            .set_journal_state(batch, seq, JournalState::Moved, None)
            .unwrap();
        index.finish_batch(batch).unwrap();
        batch
    }

    fn runs(index: &Index) -> Vec<ActivityBatch> {
        grouped_by_run(index.recent_activity(10).unwrap())
            .into_iter()
            .map(|group| group.finish(index).unwrap())
            .collect()
    }

    #[test]
    fn a_run_lists_what_it_moved_newest_run_first() {
        let (_dir, index) = index();
        moved_batch(&index, BatchKind::Reorganisation, "/a/x", "/b/x", 1);
        moved_batch(&index, BatchKind::Filing, "/d/p", "/e/p", 2);

        let shown = runs(&index);

        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].kind, BatchKind::Filing);
        assert_eq!(
            shown[0].moves,
            [(PathBuf::from("/d/p"), PathBuf::from("/e/p"))]
        );
        assert_eq!(shown[1].kind, BatchKind::Reorganisation);
        assert!(shown.iter().all(|run| !run.undone && run.mail.is_none()));
    }

    #[test]
    fn a_run_taken_back_shows_as_undone_with_its_time() {
        let (_dir, index) = index();
        let batch = moved_batch(&index, BatchKind::Filing, "/a/x", "/b/x", 1);
        index
            .set_journal_state(batch, 0, JournalState::Undone, None)
            .unwrap();
        index.mark_batch_undone(batch).unwrap();

        let shown = runs(&index);

        assert!(shown[0].undone);
        assert!(shown[0].undone_at.is_some());
        assert!(shown[0].stayed.is_empty());
    }

    #[test]
    fn a_file_an_undo_left_behind_is_named_and_the_run_still_counts_as_taken_back() {
        let (_dir, index) = index();
        let batch = index.begin_batch(BatchKind::Filing).unwrap();
        for (seq, (to, state)) in [
            ("/b/gone", JournalState::Undone),
            ("/b/stayed", JournalState::UndoSkipped),
        ]
        .into_iter()
        .enumerate()
        {
            let at = index
                .add_journal_item(batch, &item("/a/f", to, u8::try_from(seq).unwrap()))
                .unwrap();
            index.set_journal_state(batch, at, state, None).unwrap();
        }
        index.finish_batch(batch).unwrap();

        let shown = runs(&index);

        assert_eq!(shown[0].stayed, [PathBuf::from("/b/stayed")]);
        assert!(shown[0].undone);
    }

    #[test]
    fn a_run_with_a_file_still_moved_is_not_undone() {
        let (_dir, index) = index();
        let batch = index.begin_batch(BatchKind::Filing).unwrap();
        for (to, state) in [
            ("/b/one", JournalState::Undone),
            ("/b/two", JournalState::Moved),
        ] {
            let at = index.add_journal_item(batch, &item("/a/f", to, 3)).unwrap();
            index.set_journal_state(batch, at, state, None).unwrap();
        }
        index.finish_batch(batch).unwrap();

        assert!(!runs(&index)[0].undone);
    }

    #[test]
    fn mail_rule_stages_list_only_rules_that_work_on_mail() {
        let (_dir, index) = index();

        assert!(mail_rule_stages(&index).unwrap().is_empty());
    }

    #[test]
    fn a_rule_that_filed_mail_shows_its_account_and_its_counts() {
        use std::collections::BTreeSet;

        use chrono::{TimeZone as _, Utc};
        use ncrs_index::{
            Condition, ConditionKind, MailPlace, NewMail, NewMailMove, RuleConditions, RuleSpec,
            Transfer,
        };

        let (_dir, mut index) = index();
        let rule = index
            .create_rule(&RuleSpec {
                name: Some("Stadtwerke".to_owned()),
                conditions: RuleConditions::all_of(vec![Condition::new(
                    ConditionKind::Word,
                    "Abschlag",
                )]),
                extract_number: None,
                extract_date: None,
                extract_amount: None,
                kind: None,
                tags: BTreeSet::new(),
                filing_pattern: "{year}".to_owned(),
                confirmed: true,
                enabled: true,
            })
            .unwrap();
        index.set_rule_stage(rule, RuleStage::Automatic).unwrap();
        let place = MailPlace {
            account: "privat".to_owned(),
            folder: "INBOX".to_owned(),
            uidvalidity: 1,
            uid: 1,
        };
        let mail = index
            .insert_mail(&NewMail {
                hash: ContentHash([4; 32]),
                place,
                message_id: None,
                references: Vec::new(),
                sender: "a@example.org".to_owned(),
                recipients: "me@example.org".to_owned(),
                subject: "Abschlag".to_owned(),
                sent_at: None,
                flags: String::new(),
                received_at: Utc.with_ymd_and_hms(2026, 11, 27, 8, 0, 0).unwrap(),
                text: "Abschlag".to_owned(),
            })
            .unwrap()
            .id;
        let batch = index
            .begin_named_batch(BatchKind::Hermes, "mail", Transfer::Copy)
            .unwrap();
        index.record_mail_run_rules(batch, &[rule]).unwrap();
        let moved = NewMailMove {
            batch,
            mail,
            account: "privat".to_owned(),
            from_folder: "INBOX".to_owned(),
            to_folder: "Rechnungen".to_owned(),
            to: None,
        };
        let first = index.record_mail_move(&moved).unwrap();
        index.record_mail_move(&moved).unwrap();
        index.mark_mail_move_undone(first).unwrap();

        let stages = mail_rule_stages(&index).unwrap();

        assert_eq!(stages.len(), 1);
        assert_eq!(stages[0].account.as_deref(), Some("privat"));
        assert_eq!((stages[0].filed_mails, stages[0].taken_back), (2, 1));
        assert!(stages[0].automatic_since.is_some_and(|since| since > 0));
    }
}
