//! The line that names the keys, above the figures: only what works right now.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Element;
use ncrs_config::keymap::chord_label;
use ncrs_i18n::{Language, Msg};
use ncrs_intake::LocationTransfer;
use ncrs_ui_kit::format::menu_key_label;
use ncrs_ui_kit::kit::ENTER_KEY;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page_status_bar::page_key_bar;

use crate::ctx::ViewCtx;
use crate::keys::{key_facts, KeyFacts};
use crate::list::PlanStop;
use crate::mail::MailSession;
use crate::menu::{
    answers, can_pick_folder, can_rename, menu_items, stay_does, PICK_FOLDER_KEY, STAY_KEY,
};
use crate::message::Message;
use crate::panes::STOPS;
use crate::state::{Session, State};

/// The key that says yes to the question whether a rule may run by itself.
pub const AUTOMATIC_KEY: &str = "A";

/// The label of the key that files everything.
pub fn file_all_key() -> String {
    chord_label(Modifiers::COMMAND, &Key::Named(Named::Enter))
}

/// The label of the key that copies where the source moves, or moves where it copies.
pub fn file_other_way_key() -> String {
    let held = Modifiers::COMMAND | Modifiers::SHIFT;
    chord_label(held, &Key::Named(Named::Enter))
}

pub fn key_hints(state: &State, lang: Language) -> Vec<KeyHint> {
    let facts = key_facts(state);
    let bar = state.focus.bar(&STOPS).map(|(_, axis, _)| axis);
    if let Some(mut over_the_list) = keys_over_the_list(facts.mode, bar, lang) {
        if facts.mail && facts.mode == KeyMode::Question {
            over_the_list.push((AUTOMATIC_KEY.to_owned(), Msg::FilingViewMailHintAutomatic));
        }
        return over_the_list;
    }
    list_hints(state, facts, lang)
}

fn list_hints(state: &State, facts: KeyFacts, lang: Language) -> Vec<KeyHint> {
    let hint = |key: &str, does: Msg| Some((key.to_owned(), does));
    let cursor = state.cursor();
    let is_head = matches!(cursor, Some(PlanStop::Group(_) | PlanStop::Rest(_)));
    let is_row = cursor.is_some() && !is_head;
    let answer_count = answers(state, lang).len();
    let can_file = state.mail.as_ref().is_some_and(MailSession::can_file)
        || state.session.as_ref().is_some_and(Session::can_file);
    let sides = if is_head {
        Some(Msg::SpaceKeyFold)
    } else {
        (answer_count > 0).then_some(Msg::FilingViewKeyAnswer)
    };
    // Enter folds a head too; the line names the arrows for it.
    let enter = if is_head {
        None
    } else if answer_count > 0 {
        state.marked_link().map(|_| Msg::FilingViewKeyTakeAnswer)
    } else if facts.mail {
        is_row.then_some(Msg::FilingStatusShowMail)
    } else {
        can_rename(state).then_some(Msg::PageKeyRename)
    };
    let run_is_over = state
        .mail
        .as_ref()
        .is_some_and(|mail| mail.outcome.is_some() && mail.entries().is_empty())
        || state
            .session
            .as_ref()
            .is_some_and(|files| files.outcome.is_some() && files.entries().is_empty());
    // Once nothing is left to file there is no plan that could stay.
    let escape = if state.marked_link().is_some() {
        Msg::FilingViewKeyUnmark
    } else if run_is_over {
        Msg::SpaceKeyBack
    } else {
        Msg::FilingViewKeyToPanels
    };
    let space = lang.text(Msg::SpaceKeyNameSpace);
    let digits = format!("1\u{2013}{answer_count}");
    let undo = chord_label(Modifiers::COMMAND, &Key::Character("z".into()));
    let shown = [
        hint("\u{2191}\u{2193}", Msg::SpaceKeyChoose).filter(|_| cursor.is_some()),
        hint(space, Msg::SpaceKeyToggle).filter(|_| has_box(state)),
        sides.and_then(|does| hint("\u{2190}/\u{2192}", does)),
        enter.and_then(|does| hint(ENTER_KEY, does)),
        hint(&digits, Msg::FilingViewMailHintAnswer).filter(|_| facts.mail_taken),
        hint(&file_all_key(), files_all(state)).filter(|_| can_file),
        hint(PICK_FOLDER_KEY, Msg::FilingViewMailPickTargetShort)
            .filter(|_| can_pick_folder(state)),
        stay_does(state).and_then(|does| hint(STAY_KEY, does)),
        hint(menu_key_label(), Msg::ReposKeyMenu).filter(|_| !menu_items(state, lang).is_empty()),
        hint(&undo, Msg::FilingViewMailHintUndo).filter(|_| facts.mail_undo),
        hint(lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
        hint(lang.text(Msg::SpaceKeyNameEscape), escape),
    ];
    shown.into_iter().flatten().collect()
}

/// What the key does that files the plan, as on the green button.
fn files_all(state: &State) -> Msg {
    let transfer = state.session.as_ref().map(|files| files.source.transfer);
    match transfer.filter(|_| state.mail.is_none()) {
        Some(LocationTransfer::Copy) => Msg::FilingViewKeyCopyAll,
        Some(LocationTransfer::Move) | None => Msg::FilingViewKeyMoveAll,
    }
}

/// Whether Space marks the row under the cursor.
fn has_box(state: &State) -> bool {
    let stops = state.stops();
    let list = state.page().map(|page| page.list());
    list.is_some_and(|shown| {
        let stop = shown.cursor(&stops);
        stop.is_some_and(|at| shown.is_on(at).is_some())
    })
}

pub fn key_bar<'a>(state: &State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let hints = key_hints(state, ctx.lang);
    let keys: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, does)| (key.as_str(), ctx.lang.text(*does)))
        .collect();
    page_key_bar(&keys, ctx.palette)
}
