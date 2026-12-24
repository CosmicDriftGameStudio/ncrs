//! What a key does in the lists, the questions and the dialogs of the Hermes pages.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::message::{HermesOverviewMessage, HermesPage, ListMessage, Message};
use crate::page_list::heard;
use crate::question::question_is_open;
use crate::state::Hermes;
use crate::update::dialog_is_open;

/// What the keys read of the state of the app.
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyFacts {
    pub start_over_dialog: bool,
}

/// What the keyboard does on the open page right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListKeys {
    pub mode: KeyMode,
    pub page: HermesPage,
}

/// `None` while none of the pages is open.
pub fn list_keys(hermes: &Hermes) -> Option<ListKeys> {
    let page = hermes.open_page()?;
    let mode = if question_is_open(hermes) {
        KeyMode::Question
    } else if dialog_is_open(hermes) {
        KeyMode::Text
    } else {
        hermes.list.mode()
    };
    Some(ListKeys { mode, page })
}

/// The message of a key while the list, its menu or its filter has the keyboard; `None` leaves the
/// key to the app. On a page without a filter that is also the key that asks for one.
pub fn list_key(keys: ListKeys, key: &Key, held: Modifiers, menu_pressed: bool) -> Option<Message> {
    let send = |message| Some(Message::List(message));
    let own = || match key.as_ref() {
        _ if keys.page != HermesPage::Inspection => None,
        Key::Character("r" | "R") if (held - Modifiers::SHIFT).is_empty() => {
            send(ListMessage::ReadAgain)
        }
        Key::Character("c" | "C") if held == Modifiers::COMMAND => send(ListMessage::CopyReason),
        Key::Named(Named::ArrowRight) if held == Modifiers::SHIFT => send(ListMessage::OpenAll),
        _ => None,
    };
    let has_filter = matches!(keys.page, HermesPage::Activity | HermesPage::Tags);
    page_key(keys.mode, key, held, menu_pressed, own, |pressed| {
        heard(PageMessage::Key(pressed))
    })
    .filter(|message| has_filter || *message != heard(PageMessage::Key(PageKey::Find)))
}

/// A key while a question is up, on a page or over the panels.
pub fn question_key(key: &Key, held: Modifiers) -> Option<Message> {
    let answered = |pressed| Message::List(ListMessage::Question(pressed));
    page_key(KeyMode::Question, key, held, false, || None, answered)
}

/// What Escape sends while the question to begin again is up.
pub fn hermes_card_close_message(facts: &KeyFacts) -> Option<Message> {
    facts.start_over_dialog.then_some(Message::HermesOverview(
        HermesOverviewMessage::CancelStartOver,
    ))
}

/// The source dialog: Escape closes it, Enter saves (on "+ Ziel…" it opens the
/// dialog of a target), Tab and Shift+Tab walk the fields, the arrows change the choice that is focused and Space presses
/// what is focused. Typing goes to the text field that has the focus and never reaches here.
pub fn source_dialog_key(key: &Key, shift: bool) -> Option<Message> {
    use crate::message::SortingMessage;
    let sorting = |message| Some(Message::Sorting(message));
    match key.as_ref() {
        Key::Named(Named::Escape) => sorting(SortingMessage::Cancel),
        Key::Named(Named::Enter) => sorting(SortingMessage::Enter),
        Key::Named(Named::Tab) if shift => sorting(SortingMessage::FocusPrevious),
        Key::Named(Named::Tab) => sorting(SortingMessage::FocusNext),
        Key::Named(Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown) => {
            sorting(SortingMessage::StepChoice)
        }
        Key::Named(Named::Space) => sorting(SortingMessage::Press),
        _ => None,
    }
}

/// The dialog of a target over the source dialog.
pub fn target_dialog_key(key: &Key) -> Option<Message> {
    use crate::message::TargetsMessage;
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(Message::Targets(TargetsMessage::Cancel)),
        Key::Named(Named::Enter) => Some(Message::Targets(TargetsMessage::Save)),
        _ => None,
    }
}

/// The rules Hermes proposes: the arrows move, Space ticks, Enter takes the
/// ticked ones over, Tab goes to the next list of the mail rules.
pub fn suggest_dialog_key(key: &Key) -> Option<Message> {
    use crate::message::SuggestMessage;
    let message = match key.as_ref() {
        Key::Named(Named::ArrowUp) => SuggestMessage::CursorUp,
        Key::Named(Named::ArrowDown) => SuggestMessage::CursorDown,
        Key::Named(Named::Space) => SuggestMessage::ToggleCursor,
        Key::Named(Named::Enter) => SuggestMessage::Adopt,
        Key::Named(Named::Escape) => SuggestMessage::Close,
        Key::Named(Named::Tab) => SuggestMessage::NextTab,
        _ => return None,
    };
    Some(Message::Suggest(message))
}

/// The dialog of a report over the settings: ⇥ and ⇧⇥ walk the name, the hits and the tick box,
/// the arrows move the cursor over the hits, ↵ shows the folder of the hit (or presses the
/// tick box), ␣ marks the hit (or ticks the box) and ⌘↵ saves. Typing in the name field never
/// reaches here.
pub fn saved_query_edit_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    use crate::message::SavedQueriesMessage;
    let query = |message| Some(Message::SavedQueries(message));
    if modifiers == Modifiers::COMMAND {
        return match key.as_ref() {
            Key::Named(Named::Enter) => query(SavedQueriesMessage::Save),
            _ => None,
        };
    }
    if !(modifiers - Modifiers::SHIFT).is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::Tab) => query(SavedQueriesMessage::StepFocus {
            back: modifiers.shift(),
        }),
        Key::Named(Named::ArrowUp) => query(SavedQueriesMessage::StepHit(-1)),
        Key::Named(Named::ArrowDown) => query(SavedQueriesMessage::StepHit(1)),
        Key::Named(Named::Enter) => query(SavedQueriesMessage::EnterKey),
        Key::Named(Named::Space) => query(SavedQueriesMessage::SpaceKey),
        _ => None,
    }
}

#[cfg(test)]
mod saved_query_edit_tests {
    use super::*;
    use crate::message::SavedQueriesMessage as Sq;

    fn named(key: Named, modifiers: Modifiers) -> Option<Message> {
        saved_query_edit_key(&Key::Named(key), modifiers)
    }

    #[test]
    fn the_keys_of_the_report_dialog_map_to_their_messages() {
        let none = Modifiers::empty();
        let is = |key, modifiers, expected: Sq| {
            assert_eq!(named(key, modifiers), Some(Message::SavedQueries(expected)));
        };
        is(Named::Enter, Modifiers::COMMAND, Sq::Save);
        is(Named::Enter, none, Sq::EnterKey);
        is(Named::Space, none, Sq::SpaceKey);
        is(Named::ArrowDown, none, Sq::StepHit(1));
        is(Named::ArrowUp, none, Sq::StepHit(-1));
        is(Named::Tab, none, Sq::StepFocus { back: false });
        is(Named::Tab, Modifiers::SHIFT, Sq::StepFocus { back: true });
        assert_eq!(named(Named::Escape, none), None);
    }
}
