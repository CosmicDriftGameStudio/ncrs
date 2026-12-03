//! The words of a mail of the plan, line by line, as the plan shows them.

use ncrs_filing::sorting::{AttachmentRow, MailPlanRow, RowPlace, RowState};
use ncrs_i18n::{Language, Msg};
use ncrs_index::DocumentFields;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::mail_kit::PlanInk;

use super::state::{Change, Kind, MailSession};
use crate::texts::say;

/// What the lines of one mail say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowWords {
    pub what: String,
    pub what_ink: PlanInk,
    /// `OK 2 von 3`, empty when no rule is at work.
    pub ok: String,
    pub recognised: String,
    /// A dim line in the name column naming a second attachment.
    pub name_extra: String,
    pub extra: Vec<(String, PlanInk)>,
}

fn place_words(session: &MailSession, place: &RowPlace, lang: Language) -> String {
    say(
        lang,
        Msg::FilingViewMailAttachmentPlace,
        &[
            ("target", &session.target_number(&place.target, lang)),
            ("path", &file_name_of(&place.relative)),
        ],
    )
}

/// The folder of the target stands in the tree on the right already; the line keeps the name.
fn file_name_of(relative: &std::path::Path) -> String {
    relative.file_name().map_or_else(
        || relative.display().to_string(),
        |part| part.to_string_lossy().into_owned(),
    )
}

fn taken_words(session: &MailSession, place: &RowPlace, lang: Language) -> String {
    say(
        lang,
        Msg::FilingViewMailTaken,
        &[
            ("target", &session.target_number(&place.target, lang)),
            ("name", &file_name_of(&place.relative)),
        ],
    )
}

fn exists_words(
    session: &MailSession,
    target: &ncrs_index::TargetId,
    path: &std::path::Path,
    lang: Language,
) -> String {
    let name = path
        .file_name()
        .map(|part| part.to_string_lossy().into_owned())
        .unwrap_or_default();
    say(
        lang,
        Msg::FilingViewMailExists,
        &[
            ("target", &session.target_number(target, lang)),
            ("name", &name),
        ],
    )
}

/// What the rule would do with one attachment, and in which colour.
fn attachment_words(
    session: &MailSession,
    attachment: &AttachmentRow,
    lang: Language,
) -> (String, PlanInk) {
    match &attachment.state {
        RowState::Place(place) => (place_words(session, place, lang), PlanInk::New),
        RowState::AlreadyThere { target, path } => {
            (exists_words(session, target, path, lang), PlanInk::Dim)
        }
        RowState::NameTaken { place, .. } => (taken_words(session, place, lang), PlanInk::Error),
        _ => (attachment.file_name.clone(), PlanInk::Dim),
    }
}

fn first_fields(row: &MailPlanRow) -> Option<&DocumentFields> {
    row.attachments
        .iter()
        .find_map(|attachment| match &attachment.state {
            RowState::Place(place) | RowState::NameTaken { place, .. } => Some(&place.fields),
            RowState::Several(places) => places.first().map(|place| &place.fields),
            _ => None,
        })
}

/// `Rechnung · RE-2026-1102 · 25.11.`: what was read from the attachment.
fn read_words(fields: &DocumentFields) -> Option<String> {
    let date = fields.date.map(|day| day.format("%d.%m.").to_string());
    let parts: Vec<String> = fields
        .kind
        .iter()
        .cloned()
        .chain(fields.number.iter().cloned())
        .chain(date)
        .collect();
    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
}

/// `Mail nach Privat › Rechnungen`, or that the mail stays.
pub fn mail_note(session: &MailSession, row: &MailPlanRow, lang: Language) -> String {
    match &row.rule_mail.move_to_folder {
        Some(folder) => say(
            lang,
            Msg::FilingViewMailMailTo,
            &[(
                "place",
                &format!(
                    "{} \u{203a} {}",
                    session.account_label(&row.facts.account),
                    ncrs_ui_kit::format::folder_name_shown(folder, lang)
                ),
            )],
        ),
        None => lang.text(Msg::FilingViewMailMailStays).to_owned(),
    }
}

fn recognised(session: &MailSession, row: &MailPlanRow, lang: Language) -> String {
    let read = first_fields(row)
        .and_then(read_words)
        .map(|what| say(lang, Msg::FilingViewMailRecognised, &[("what", &what)]));
    // The first line does not name the rule: this one does, unless the rule is named like the
    // sender, who stands in the name column already.
    let already_there = matches!(
        row.attachments.first().map(|first| &first.state),
        Some(RowState::AlreadyThere { .. })
    );
    let sender = row.facts.from.to_lowercase();
    let rule = row
        .rule
        .filter(|rule| already_there || !sender.contains(&session.rule_name(*rule).to_lowercase()))
        .map(|rule| {
            say(
                lang,
                Msg::FilingViewMailAskHead,
                &[("rule", session.rule_name(rule))],
            )
        });
    // A mail that fits several targets says in each candidate what happens to the mail.
    let note = (super::state::kind_of(row) != Kind::Several).then(|| mail_note(session, row, lang));
    [rule, read, note]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

fn ok_words(row: &MailPlanRow, lang: Language) -> String {
    if row.rule.is_none() {
        return String::new();
    }
    say(
        lang,
        Msg::FilingViewMailStageOk,
        &[("done", &row.rule_mail.unchanged_oks.min(3).to_string())],
    )
}

/// The words after "Wartet auf dich": why the mail waits.
pub fn wait_note(row: &MailPlanRow, lang: Language) -> String {
    let fitting = row
        .attachments
        .iter()
        .find_map(|attachment| match &attachment.state {
            RowState::Several(places) => Some(places.len()),
            _ => None,
        });
    match fitting {
        Some(2) => lang.text(Msg::FilingViewMailNoteTwo).to_owned(),
        Some(count) => say(
            lang,
            Msg::FilingViewMailNoteMany,
            &[("count", &count.to_string())],
        ),
        None => lang.text(Msg::FilingViewMailNoteNoRule).to_owned(),
    }
}

pub fn row_words(session: &MailSession, row: &MailPlanRow, lang: Language) -> RowWords {
    let rule = row
        .rule
        .map_or_else(String::new, |rule| session.rule_name(rule).to_owned());
    let waits = matches!(super::state::kind_of(row), Kind::Several | Kind::Open);
    let change = session.changes.get(&row.mail);
    let (what, what_ink) = match (change, waits) {
        (Some(Change::Stay), _) => (lang.text(Msg::FilingViewStateStay).to_owned(), PlanInk::Dim),
        (Some(Change::Target { target, .. }), _) => (
            say(
                lang,
                Msg::FilingViewMailChosen,
                &[("target", &session.target_number(target, lang))],
            ),
            PlanInk::New,
        ),
        (None, true) => (
            format!(
                "{}{}",
                state_label(HermesFileState::Inquiry, lang),
                wait_note(row, lang)
            ),
            PlanInk::Warn,
        ),
        (None, false) => match row.attachments.first() {
            Some(first) => attachment_words(session, first, lang),
            None => (
                format!("{rule} \u{2192} {}", mail_note(session, row, lang)),
                PlanInk::New,
            ),
        },
    };
    let name_extra = row
        .attachments
        .get(1)
        .map(|second| {
            say(
                lang,
                Msg::FilingViewMailNextAttachment,
                &[("number", "2"), ("name", &second.file_name)],
            )
        })
        .unwrap_or_default();
    let extra = if waits {
        Vec::new()
    } else {
        row.attachments
            .iter()
            .skip(1)
            .map(|attachment| attachment_words(session, attachment, lang))
            .collect()
    };
    RowWords {
        what,
        what_ink,
        ok: if waits {
            String::new()
        } else {
            ok_words(row, lang)
        },
        recognised: if row.attachments.is_empty() {
            let none = lang.text(Msg::FilingViewMailNoAttachment).to_owned();
            match session.unsent_drafts.get(&row.mail) {
                Some(folder) => format!(
                    "{none} \u{b7} {}",
                    say(lang, Msg::FilingViewMailUnsentAnswer, &[("folder", folder)])
                ),
                None => none,
            }
        } else {
            recognised(session, row, lang)
        },
        name_extra,
        extra,
    }
}
