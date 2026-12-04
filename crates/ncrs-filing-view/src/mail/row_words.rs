//! The words of a mail of the plan, line by line, as the plan shows them.

use ncrs_filing::sorting::{AttachmentRow, MailPlanRow, NameAnswer, RowPlace, RowState, Taken};
use ncrs_i18n::{Language, Msg};
use ncrs_index::DocumentFields;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::mail_kit::PlanInk;

use super::state::{
    kind_of, Change, FiledMail, Kind, MailSession, NotFiled, NotFiledCause, Reread,
};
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
            ("target", &target_label(session, &place.target, lang)),
            ("path", &path_words(&place.relative)),
        ],
    )
}

/// The whole path inside the target, folders and file name, as the line shows it uncut.
fn path_words(relative: &std::path::Path) -> String {
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" \u{203a} ")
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

/// `Z5 Reisen`: the number of the target and its name.
pub fn target_label(
    session: &MailSession,
    target: &ncrs_index::TargetId,
    lang: Language,
) -> String {
    let name = session
        .targets
        .iter()
        .find(|known| known.id == *target)
        .map_or("", |known| known.name.as_str());
    format!("{} {name}", session.target_number(target, lang))
}

/// What the mail says while it waits for the answer to a taken name.
fn taken_question_words(session: &MailSession, place: &RowPlace, lang: Language) -> String {
    say(
        lang,
        Msg::FilingViewMailTakenWhat,
        &[(
            "path",
            &format!(
                "{} \u{203a} {}",
                target_label(session, &place.target, lang),
                path_words(&place.relative)
            ),
        )],
    )
}

/// Where the file goes after the user answered a taken name.
fn answered_words(
    session: &MailSession,
    row: &MailPlanRow,
    place: &RowPlace,
    answer: NameAnswer,
    lang: Language,
) -> String {
    let placed = match (answer, session.free_name(row)) {
        (NameAnswer::Suffix, Some(free)) => place.relative.with_file_name(free),
        _ => place.relative.clone(),
    };
    let words = say(
        lang,
        Msg::FilingViewMailAttachmentPlace,
        &[
            ("target", &target_label(session, &place.target, lang)),
            ("path", &path_words(&placed)),
        ],
    );
    match answer {
        NameAnswer::Suffix => words,
        NameAnswer::Replace => format!(
            "{words} \u{b7} {}",
            lang.text(Msg::FilingViewMailTakenReplaced)
        ),
    }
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
            ("target", &target_label(session, target, lang)),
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

/// `Privat › Rechnungen`: the folder the rule moves the mail to.
pub fn mail_folder(session: &MailSession, row: &MailPlanRow, lang: Language) -> Option<String> {
    row.rule_mail.move_to_folder.as_ref().map(|folder| {
        format!(
            "{} \u{203a} {}",
            session.account_label(&row.facts.account),
            ncrs_ui_kit::format::folder_name_shown(folder, lang)
        )
    })
}

/// `Mail nach Privat › Rechnungen`, or that the mail stays.
pub fn mail_note(session: &MailSession, row: &MailPlanRow, lang: Language) -> String {
    match mail_folder(session, row, lang) {
        Some(place) => say(lang, Msg::FilingViewMailMailTo, &[("place", &place)]),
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
    let taken = (session.asks(row) && kind_of(row) == Kind::Taken)
        .then(|| session.taken_attachment(row))
        .flatten()
        .map(|(_, _, by)| {
            lang.text(match by {
                Taken::OnDisk => Msg::FilingViewMailTakenOther,
                Taken::InPlan => Msg::FilingViewMailTakenPlanOther,
            })
            .to_owned()
        });
    // A mail that fits several targets says in each candidate what happens to the mail.
    let note = (super::state::kind_of(row) != Kind::Several).then(|| mail_note(session, row, lang));
    [taken, rule, read, note]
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

/// What the run did with one attachment of a mail it filed.
fn done_words(
    session: &MailSession,
    attachment: &AttachmentRow,
    done: &FiledMail,
    lang: Language,
) -> (String, PlanInk) {
    let placed = |place: &RowPlace, relative: &std::path::Path| {
        format!(
            "{} \u{203a} {}",
            target_label(session, &place.target, lang),
            path_words(relative)
        )
    };
    match (&attachment.state, done.answer) {
        (RowState::Place(place), _) => (
            say(
                lang,
                Msg::FilingViewMailDoneFiled,
                &[("path", &placed(place, &place.relative))],
            ),
            PlanInk::New,
        ),
        (RowState::AlreadyThere { target, path }, _) => (
            say(
                lang,
                Msg::FilingViewMailDoneThere,
                &[(
                    "path",
                    &format!(
                        "{} \u{203a} {}",
                        target_label(session, target, lang),
                        file_name_of(path)
                    ),
                )],
            ),
            PlanInk::Dim,
        ),
        (RowState::NameTaken { place, .. }, Some(NameAnswer::Suffix)) => {
            let relative = match &done.suffixed {
                Some(free) => place.relative.with_file_name(free),
                None => place.relative.clone(),
            };
            (
                say(
                    lang,
                    Msg::FilingViewMailDoneSuffix,
                    &[("path", &placed(place, &relative))],
                ),
                PlanInk::New,
            )
        }
        (RowState::NameTaken { place, .. }, _) => (
            say(
                lang,
                Msg::FilingViewMailDoneReplace,
                &[("path", &placed(place, &place.relative))],
            ),
            PlanInk::New,
        ),
        _ => (attachment.file_name.clone(), PlanInk::Dim),
    }
}

/// The words of a mail the run filed: what happened to its files, and where the mail is now.
pub fn filed_words(session: &MailSession, done: &FiledMail, lang: Language) -> RowWords {
    let row = &done.row;
    let mut shown = row
        .attachments
        .iter()
        .map(|attachment| done_words(session, attachment, done, lang));
    let (what, what_ink) = shown.next().unwrap_or_else(|| {
        (
            format!("\u{2192} {}", mail_note(session, row, lang)),
            PlanInk::New,
        )
    });
    let mail_now = match mail_folder(session, row, lang) {
        Some(place) => say(lang, Msg::FilingViewMailDoneMail, &[("place", &place)]),
        None => lang.text(Msg::FilingViewMailMailStays).to_owned(),
    };
    RowWords {
        what,
        what_ink,
        ok: if row.rule.is_some() {
            say(
                lang,
                Msg::FilingViewMailStageOk,
                &[(
                    "done",
                    &(row.rule_mail.unchanged_oks + 1).min(3).to_string(),
                )],
            )
        } else {
            String::new()
        },
        recognised: mail_now,
        name_extra: String::new(),
        extra: shown.collect(),
    }
}

/// The words of a mail the run did not file: that, why, and how the new reading went.
pub fn not_filed_words(held: &NotFiled, lang: Language) -> RowWords {
    let cause = match held.cause {
        NotFiledCause::MovedAway => Msg::FilingViewMailCauseMovedAway,
        NotFiledCause::GoneOnServer => Msg::FilingViewMailCauseGoneOnServer,
        NotFiledCause::AttachmentChanged => Msg::FilingViewMailCauseAttachmentChanged,
    };
    let recognised = match &held.reread {
        Reread::Idle => lang.text(cause).to_owned(),
        Reread::Reading => lang.text(Msg::FilingViewMailReading).to_owned(),
        Reread::Done(Ok(_)) => lang.text(Msg::FilingViewMailRereadDone).to_owned(),
        Reread::Done(Err(reason)) => reason.clone(),
    };
    RowWords {
        what: lang.text(Msg::FilingViewMailNotFiledWhat).to_owned(),
        what_ink: PlanInk::Error,
        ok: String::new(),
        recognised,
        name_extra: String::new(),
        extra: Vec::new(),
    }
}

pub fn row_words(session: &MailSession, row: &MailPlanRow, lang: Language) -> RowWords {
    let waits = session.asks(row);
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
        (None, true) => match session.taken_attachment(row) {
            Some((_, place, _)) if kind_of(row) == Kind::Taken => {
                (taken_question_words(session, place, lang), PlanInk::Warn)
            }
            _ => (
                format!(
                    "{}{}",
                    state_label(HermesFileState::Inquiry, lang),
                    wait_note(row, lang)
                ),
                PlanInk::Warn,
            ),
        },
        (Some(Change::OnTaken(answer)), _) => match session.taken_attachment(row) {
            Some((_, place, _)) => (
                answered_words(session, row, place, *answer, lang),
                PlanInk::New,
            ),
            None => (String::new(), PlanInk::Dim),
        },
        (None, false) => match row.attachments.first() {
            Some(first) => attachment_words(session, first, lang),
            None => (
                format!("\u{2192} {}", mail_note(session, row, lang)),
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
            let no_attachment = lang.text(Msg::FilingViewMailNoAttachment).to_owned();
            let none = match row.rule {
                Some(rule) => format!(
                    "{no_attachment} \u{b7} {}",
                    say(
                        lang,
                        Msg::FilingViewMailAskHead,
                        &[("rule", session.rule_name(rule))]
                    )
                ),
                None => no_attachment,
            };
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
