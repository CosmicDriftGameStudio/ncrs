//! The dry run of a rule that is not stored: which mails of an account it takes and which
//! attachments it would file, named as the real move names them. Nothing is fetched or moved.

use chrono::NaiveDate;
use ncrs_index::{RuleId, RuleSpec};
use ncrs_intake::MailSortSource;

use super::plan::{plan_mail_with, MailCandidate};
use super::planned_file::{planned_files, PlannedFile};
use super::MailPlanRow;
use crate::sorting::access::SortingAccess;
use crate::sorting::plan_run::{PlanError, RowState};

/// A mail the rule takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriedMail {
    pub subject: String,
    pub sent_at: Option<NaiveDate>,
    /// The attachments of the mail this rule files.
    pub files: Vec<PlannedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MailTry {
    /// Newest first.
    pub mails: Vec<TriedMail>,
    /// The mails `before` would take.
    pub before: usize,
    /// Of `mails`, how many have every attachment they file in the target already.
    pub lying: usize,
    /// Of the `before` mails, how many lie in the target like that.
    pub before_lying: usize,
}

impl MailTry {
    pub fn file_count(&self) -> usize {
        self.mails.iter().map(|mail| mail.files.len()).sum()
    }
}

/// Plans the sources of `account` that file into the target of `candidate` with the candidate in
/// the rules, and with `before` in its place for the count of what the rule took until now.
pub fn try_mail_rule(
    access: &SortingAccess,
    sources: &[MailSortSource],
    account: &str,
    candidate: &MailCandidate,
    before: &RuleSpec,
) -> Result<MailTry, String> {
    let before_candidate = MailCandidate {
        spec: before.clone(),
        ..candidate.clone()
    };
    let mut tried = MailTry::default();
    for source in sources
        .iter()
        .filter(|source| source.account == account && source.targets.contains(&candidate.target))
    {
        let (plan, id) = plan_mail_with(access, source, Some(candidate)).map_err(plan_error)?;
        let Some(rule_id) = id else {
            continue;
        };
        for row in plan.rows.iter().filter(|row| row.rule == Some(rule_id)) {
            let files = planned_files(access, &only_rule(row, rule_id));
            tried.lying += usize::from(all_lie_there(&files));
            tried.mails.push(TriedMail {
                subject: row.facts.subject.clone(),
                sent_at: row.sent_at.map(|sent| sent.date_naive()),
                files,
            });
        }
        let (before_plan, before_id) =
            plan_mail_with(access, source, Some(&before_candidate)).map_err(plan_error)?;
        for row in before_plan
            .rows
            .iter()
            .filter(|row| before_id.is_some() && row.rule == before_id)
        {
            tried.before += 1;
            if let Some(before_rule) = before_id {
                let files = planned_files(access, &only_rule(row, before_rule));
                tried.before_lying += usize::from(all_lie_there(&files));
            }
        }
    }
    tried
        .mails
        .sort_by_key(|mail| std::cmp::Reverse(mail.sent_at));
    Ok(tried)
}

fn all_lie_there(files: &[PlannedFile]) -> bool {
    !files.is_empty() && files.iter().all(|file| file.already_there)
}

fn only_rule(row: &MailPlanRow, rule: RuleId) -> MailPlanRow {
    let mut kept = row.clone();
    kept.attachments
        .retain(|attachment| match &attachment.state {
            RowState::Place(place) | RowState::NameTaken { place, .. } => place.rule == rule,
            RowState::AlreadyThere { .. } => true,
            _ => false,
        });
    kept
}

fn plan_error(error: PlanError) -> String {
    match error {
        PlanError::Index(text) | PlanError::Filter(text) => text,
        other => other.to_string(),
    }
}
