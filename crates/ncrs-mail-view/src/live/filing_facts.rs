//! What the index says Hermes did with a mail: the run that moved it, the file its attachments
//! became on the disk, what was recognised in them and the mails the sender wrote before.

use std::time::{Duration, SystemTime};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{Combinator, DocumentStatus, Index, IndexError, MailHeader};
use ncrs_ui_kit::format::amount_shown;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::condition_kind_name;

use crate::source::{EarlierMail, MailFiling, Recognized, SourceError};

const EARLIER_MAILS: usize = 5;

fn failed(error: IndexError) -> SourceError {
    SourceError::Failed(error.to_string())
}

pub fn state_of(status: DocumentStatus) -> Option<HermesFileState> {
    match status {
        DocumentStatus::New => None,
        DocumentStatus::Planned => Some(HermesFileState::Planned),
        DocumentStatus::InReview => Some(HermesFileState::Inquiry),
        DocumentStatus::Filed => Some(HermesFileState::Filed),
    }
}

/// The run that filed the mail and what was recognised in its filed attachments; `None` when
/// the index knows neither.
pub fn filing_of(
    index: &Index,
    mail: ncrs_index::DocumentId,
    lang: Language,
) -> Result<Option<MailFiling>, SourceError> {
    let run = index.latest_filing_run_of_mail(mail).map_err(failed)?;
    let mut recognized = Recognized::default();
    let mut waiting = false;
    for attachment in index.attachments_of(mail).map_err(failed)? {
        let Some(file) = index
            .filed_copy_of_attachment(attachment.document)
            .map_err(failed)?
        else {
            continue;
        };
        waiting |= file.status == DocumentStatus::InReview;
        if recognized.is_empty() {
            recognized = Recognized {
                kind: file.fields.kind.clone(),
                amount: file
                    .fields
                    .amount
                    .as_ref()
                    .map(|amount| amount_shown(amount, lang)),
                date: file.fields.date.map(|date| date.to_string()),
            };
        }
    }
    if run.is_none() && recognized.is_empty() && !waiting {
        return Ok(None);
    }
    Ok(Some(MailFiling {
        filed_at: run.as_ref().and_then(|found| {
            u64::try_from(found.started_at)
                .ok()
                .map(|seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        }),
        automatic: run.as_ref().and_then(|found| found.automatic),
        rule: run.as_ref().and_then(|found| found.rule),
        rule_when: rule_when_of(index, run.as_ref().and_then(|found| found.rule), lang)?,
        rule_name: run.and_then(|found| found.rule_name),
        recognized: (!recognized.is_empty()).then_some(recognized),
        waiting,
    }))
}

pub fn earlier_from(index: &Index, header: &MailHeader) -> Result<Vec<EarlierMail>, SourceError> {
    let mut mails = Vec::new();
    for earlier in index
        .earlier_mails_from(&header.sender, header.id, EARLIER_MAILS)
        .map_err(failed)?
    {
        let place = index
            .mail_places(earlier.id)
            .map_err(failed)?
            .into_iter()
            .next();
        let mut filed_state = None;
        let mut filed_file = None;
        if let Some(attachment) = index.attachments_of(earlier.id).map_err(failed)?.first() {
            if let Some(file) = index
                .filed_copy_of_attachment(attachment.document)
                .map_err(failed)?
            {
                filed_state = state_of(file.status);
                filed_file = file
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
            }
        }
        mails.push(EarlierMail {
            id: earlier.id,
            subject: earlier.subject,
            sent_at: earlier.sent_at.map(SystemTime::from),
            account: place
                .as_ref()
                .map(|spot| spot.account.clone())
                .unwrap_or_default(),
            folder: place.map(|spot| spot.folder).unwrap_or_default(),
            filed_state,
            filed_file,
            gone_since: earlier.gone_since.map(SystemTime::from),
        });
    }
    Ok(mails)
}

/// What the rule behind a filed mail looks for, worded for the preview; empty when the rule is gone.
fn rule_when_of(
    index: &Index,
    rule_id: Option<ncrs_index::RuleId>,
    lang: Language,
) -> Result<String, SourceError> {
    let Some(found) = rule_id else {
        return Ok(String::new());
    };
    let Some(rule) = index.rule(found).map_err(failed)? else {
        return Ok(String::new());
    };
    let phrases: Vec<String> = rule
        .spec
        .conditions
        .list
        .iter()
        .map(|condition| {
            let kind = lang.text(condition_kind_name(condition.kind));
            let msg = if condition.negated {
                Msg::MailViewRuleConditionNot
            } else {
                Msg::MailViewRuleCondition
            };
            fill_template(
                lang.text(msg),
                &[("{kind}", kind), ("{value}", &condition.value)],
            )
        })
        .collect();
    let (msg, joined) = match rule.spec.conditions.combinator {
        Combinator::AllOf => (Msg::MailViewRuleWhen, phrases.join(" \u{b7} ")),
        Combinator::AnyOf => (Msg::MailViewRuleWhenAny, phrases.join(" / ")),
    };
    Ok(fill_template(lang.text(msg), &[("{conditions}", &joined)]))
}
