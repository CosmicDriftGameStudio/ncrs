//! What can be done with the row under the cursor: its answers, and the menu.

use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::page::list_page::{MenuItem, MenuLabel};

use crate::left::link_of;
use crate::list::PlanStop;
use crate::mail::{self, link_label, link_message, MailMessage, MailSession, Reread};
use crate::message::Message;
use crate::state::{Change, Link, Session, State};

const RENAME_KEY: &str = "F2";
const SHOW_KEY: &str = "F3";
pub const PICK_FOLDER_KEY: &str = "F6";
pub const STAY_KEY: &str = "F8";

/// The keys that answer for a taken name.
pub const DIGITS: [&str; 3] = ["1", "2", "3"];

/// An answer of the row, as its button says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub label: String,
    /// The key that gives it without the list being asked first; empty when it has none.
    pub key: &'static str,
    pub message: Message,
    pub is_danger: bool,
}

/// The answers of the row under the cursor, in the order of its buttons.
pub fn answers(state: &State, lang: Language) -> Vec<Answer> {
    if let Some(session) = &state.mail {
        return mail_answers(session, lang);
    }
    let Some(session) = &state.session else {
        return Vec::new();
    };
    let Some(row) = session.selected_row() else {
        return Vec::new();
    };
    let shown = session.links(row).into_iter().map(|link| {
        let (label, message) = link_of(link, row);
        Answer {
            label: lang.text(label).to_owned(),
            key: match link {
                Link::Assign => PICK_FOLDER_KEY,
                Link::Leave => STAY_KEY,
                Link::MakeRule | Link::SuggestRule | Link::Ask => "",
            },
            message,
            is_danger: false,
        }
    });
    shown.collect()
}

fn mail_answers(session: &MailSession, lang: Language) -> Vec<Answer> {
    let Some((row, links)) = session.answers() else {
        return Vec::new();
    };
    let asks_taken = session.selected_asks_taken();
    // F8 is for the marked mails once there are some.
    let stay_key = if session.marked().is_empty() {
        STAY_KEY
    } else {
        ""
    };
    let shown = links.into_iter().enumerate().map(|(at, link)| Answer {
        label: link_label(session, row, &link, lang),
        key: match link {
            _ if asks_taken => DIGITS.get(at).copied().unwrap_or_default(),
            mail::Link::PickTarget => PICK_FOLDER_KEY,
            mail::Link::Leave => stay_key,
            _ => "",
        },
        is_danger: link == mail::Link::Replace,
        message: Message::Mail(link_message(link, row.mail)),
    });
    shown.collect()
}

/// F2 has a name to change.
pub fn can_rename(state: &State) -> bool {
    let has_name = |session: &&Session| {
        let row = session.selected_row();
        session.once
            && session.running.is_none()
            && row.is_some_and(|selected| session.one_place(selected).is_some())
    };
    state.session.as_ref().filter(has_name).is_some()
}

/// F6 has a file or a mail of the plan to place.
pub fn can_pick_folder(state: &State) -> bool {
    match (&state.mail, &state.session) {
        (Some(mail), _) => mail.can_pick_folder(),
        (None, Some(session)) => session.can_pick_folder(),
        (None, None) => false,
    }
}

/// What F8 does right now; `None` when it does nothing.
pub fn stay_does(state: &State) -> Option<Msg> {
    let stays = match (&state.mail, &state.session) {
        (Some(mail), _) if !mail.is_busy() => {
            let mails = mail.mails_to_leave();
            if mails.is_empty() {
                let held = mail.selected().and_then(|mail_id| mail.held(mail_id))?;
                if held.reread == Reread::Reading {
                    return None;
                }
            }
            mail.all_stay(&mails)
        }
        (None, Some(session)) if session.running.is_none() => {
            let from = &session.selected_row()?.relative;
            if session.answering.contains(from) {
                return None;
            }
            session.changes.get(from) == Some(&Change::Stay)
        }
        _ => return None,
    };
    Some(if stays {
        Msg::FilingViewMenuFollowRule
    } else {
        Msg::FilingViewLinkLeave
    })
}

/// The menu of the row under the cursor; a head has none.
pub fn menu_items(state: &State, lang: Language) -> Vec<Vec<MenuItem<Message>>> {
    if !matches!(state.cursor(), Some(PlanStop::File(_) | PlanStop::Mail(_))) {
        return Vec::new();
    }
    let entry = |label: MenuLabel, key: &str, message, is_danger| MenuItem {
        label,
        key: key.to_owned(),
        message: Some(message),
        is_danger,
    };
    let of_row = answers(state, lang);
    let is_answer = |key: &str| of_row.iter().any(|answer| answer.key == key);
    let mut own = Vec::new();
    if can_rename(state) {
        let label = Msg::PageKeyRename.into();
        own.push(entry(label, RENAME_KEY, Message::StartRename, false));
    }
    if can_pick_folder(state) && !is_answer(PICK_FOLDER_KEY) {
        let label = Msg::FilingViewMailPickTargetShort.into();
        own.push(entry(label, PICK_FOLDER_KEY, Message::PickFolder, false));
    }
    // A taken name gives leaving a digit instead of F8. With marked mails F8 means those.
    let row_offers_leave = state
        .mail
        .as_ref()
        .is_some_and(|session| session.marked().is_empty())
        && of_row
            .iter()
            .any(|answer| matches!(answer.message, Message::Mail(MailMessage::Leave(_))));
    if let Some(does) = stay_does(state).filter(|_| !is_answer(STAY_KEY) && !row_offers_leave) {
        own.push(entry(does.into(), STAY_KEY, Message::Stay, false));
    }
    let show = state.mail.as_ref().map(|_| {
        let message = Message::Mail(MailMessage::ShowSelected);
        entry(Msg::FilingStatusShowMail.into(), SHOW_KEY, message, false)
    });
    let given = of_row.into_iter().map(|answer| {
        let Answer {
            label,
            key,
            message,
            is_danger,
        } = answer;
        entry(label.into(), key, message, is_danger)
    });
    let groups = [given.collect(), own, show.into_iter().collect()];
    groups
        .into_iter()
        .filter(|group: &Vec<_>| !group.is_empty())
        .collect()
}
