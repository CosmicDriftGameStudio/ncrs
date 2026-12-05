//! The words of a mail row.

use ncrs_filing::sorting::{MailPlanRow, RowState};
use ncrs_i18n::{Language, Msg};

use super::row_words::target_label;
use super::state::MailSession;
use crate::texts::say;

/// Where the rule sends the mail: the target of its attachments, or the folder it moves a mail
/// without attachment to.
pub(in crate::mail) fn rule_target(
    session: &MailSession,
    row: &MailPlanRow,
    lang: Language,
) -> String {
    row.attachments
        .iter()
        .find_map(|attachment| match &attachment.state {
            RowState::Place(place) | RowState::NameTaken { place, .. } => {
                let folders: Vec<String> = place
                    .relative
                    .parent()
                    .into_iter()
                    .flat_map(std::path::Path::components)
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                let mut words = target_label(session, &place.target, lang);
                if !folders.is_empty() {
                    words = format!("{words} \u{203a} {}", folders.join(" \u{203a} "));
                }
                Some(words)
            }
            RowState::AlreadyThere { target, .. } => Some(target_label(session, target, lang)),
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
