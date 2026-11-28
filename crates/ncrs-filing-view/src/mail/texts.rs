//! The words of a mail row.

use ncrs_filing::sorting::{AttachmentRow, MailPlanRow, RowState};
use ncrs_i18n::{Language, Msg};

use super::state::{Change, Kind, MailSession};
use crate::texts::say;

fn attachment_line(session: &MailSession, attachment: &AttachmentRow, lang: Language) -> String {
    let name = &attachment.file_name;
    match &attachment.state {
        RowState::Place(place) => say(
            lang,
            Msg::FilingViewMailAttachmentPlace,
            &[
                ("name", name),
                ("target", &session.target_number(&place.target)),
                ("path", &place.relative.display().to_string()),
            ],
        ),
        RowState::AlreadyThere { .. } => {
            say(lang, Msg::FilingViewMailAttachmentThere, &[("name", name)])
        }
        RowState::NameTaken { place, .. } => say(
            lang,
            Msg::FilingViewMailAttachmentTaken,
            &[("name", &place.relative.display().to_string())],
        ),
        _ => name.clone(),
    }
}

/// Where the rule sends the mail: the target of its attachments, or the folder it moves a mail
/// without attachment to.
fn rule_target(session: &MailSession, row: &MailPlanRow) -> String {
    row.attachments
        .iter()
        .find_map(|attachment| match &attachment.state {
            RowState::Place(place) => Some(session.target_number(&place.target)),
            RowState::AlreadyThere { target, .. } => Some(session.target_number(target)),
            RowState::NameTaken { place, .. } => Some(session.target_number(&place.target)),
            _ => None,
        })
        .or_else(|| {
            row.rule_mail
                .move_to_folder
                .as_ref()
                .map(|folder| format!("{} \u{203a} {}", session.account_name(), folder))
        })
        .unwrap_or_default()
}

/// The second line: the attachments and how it stands, or what the user chose.
pub fn detail_line(session: &MailSession, row: &MailPlanRow, lang: Language) -> String {
    let rule = row
        .rule
        .filter(|_| super::state::kind_of(row) != Kind::Several)
        .map(|rule| {
            let stage = say(
                lang,
                Msg::FilingViewMailStageOk,
                &[("done", &row.rule_mail.unchanged_oks.min(3).to_string())],
            );
            let to = rule_target(session, row);
            say(
                lang,
                Msg::FilingViewMailRule,
                &[
                    ("rule", session.rule_name(rule)),
                    ("target", &to),
                    ("stage", &stage),
                ],
            )
        });
    let attachments = if row.attachments.is_empty() {
        lang.text(Msg::FilingViewMailNoAttachment).to_owned()
    } else {
        row.attachments
            .iter()
            .map(|attachment| attachment_line(session, attachment, lang))
            .collect::<Vec<_>>()
            .join("  ")
    };
    let state = match (session.changes.get(&row.mail), super::state::kind_of(row)) {
        (Some(Change::Stay), _) => Some(lang.text(Msg::FilingViewStateStay).to_owned()),
        (Some(Change::Target { target, .. }), _) => Some(say(
            lang,
            Msg::FilingViewMailChosen,
            &[("target", &session.target_number(target))],
        )),
        (None, Kind::Several) => Some(lang.text(Msg::FilingViewMailSeveral).to_owned()),
        (None, Kind::Open) if row.rule.is_none() => {
            Some(lang.text(Msg::SortingStateNoRule).to_owned())
        }
        _ => None,
    };
    [rule, Some(attachments), state]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

pub fn automatic_line(session: &MailSession, lang: Language) -> Option<String> {
    let names = session.automatic_names();
    (!names.is_empty()).then(|| {
        say(
            lang,
            Msg::FilingViewMailAutomatic,
            &[("names", &names.join(", "))],
        )
    })
}
