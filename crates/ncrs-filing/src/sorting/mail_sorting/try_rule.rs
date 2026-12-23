//! The dry run of a rule that is not stored: which mails of an account it takes and which
//! attachments it would file, named as the real move names them. Nothing is fetched or moved.

use chrono::NaiveDate;
use ncrs_index::{RuleSpec, TargetId};
use ncrs_intake::MailSortSource;

use super::plan::{plan_mail_with, planned_files, written_place, PlannedFile};
use crate::rules_work::RuleTry;
use crate::sorting::access::SortingAccess;
use crate::sorting::error::SortError;
use crate::sorting::RowState;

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

/// Plans the sources of `account` that file into `target` with the rule among those of the
/// target, and with `before` in its place for the count of what the rule took until now.
pub fn try_mail_rule(
    access: &SortingAccess,
    sources: &[MailSortSource],
    account: &str,
    target: &TargetId,
    rule: &RuleTry,
    before: &RuleSpec,
) -> Result<MailTry, SortError> {
    let taken_by = |tried: &RuleTry| {
        let mut taken = Vec::new();
        for source in sources
            .iter()
            .filter(|source| source.account == account && source.targets.contains(target))
        {
            let (plan, id) = plan_mail_with(access, source, Some((target, tried)))?;
            for row in plan.rows {
                if id.is_none() || row.rule != id {
                    continue;
                }
                let by_rule = row.attachments.iter().filter(|found| {
                    matches!(found.state, RowState::AlreadyThere { .. })
                        || written_place(&found.state).map(|place| place.rule) == id
                });
                taken.push(TriedMail {
                    files: planned_files(access, by_rule),
                    subject: row.facts.subject,
                    sent_at: row.sent_at.map(|sent| sent.date_naive()),
                });
            }
        }
        Ok::<_, SortError>(taken)
    };
    let lying = |mails: &[TriedMail]| {
        let lies_there = |mail: &&TriedMail| {
            !mail.files.is_empty() && mail.files.iter().all(|file| file.already_there)
        };
        mails.iter().filter(lies_there).count()
    };
    let mut mails = taken_by(rule)?;
    mails.sort_by_key(|mail| std::cmp::Reverse(mail.sent_at));
    let mails_before = taken_by(&RuleTry {
        replaces: rule.replaces,
        spec: before.clone(),
    })?;
    Ok(MailTry {
        lying: lying(&mails),
        mails,
        before: mails_before.len(),
        before_lying: lying(&mails_before),
    })
}
