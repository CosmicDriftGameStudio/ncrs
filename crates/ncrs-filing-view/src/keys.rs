//! What a key does while the filing tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_intake::LocationTransfer;

use ncrs_ui_kit::splitter::{key_message, Axis, PaneSide};

use crate::mail::MailMessage;
use crate::message::Message;
use crate::panes::Bar;
use crate::state::State;

/// What the keys read of the state of the tab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyFacts {
    /// A source is shown; without one the tab has no keys of its own.
    pub session: bool,
    pub question: bool,
    pub renaming: bool,
    pub link_marked: bool,
    /// Enter moves, as the source is set; Shift+Enter does the other.
    pub enter_moves: bool,
    /// The tab shows a mailbox.
    pub mail: bool,
    /// A run of this tab can be taken back.
    pub mail_undo: bool,
    /// The question whether a rule may run by itself is up.
    pub mail_question: bool,
    /// The mail at the bar has a taken name to answer: the digits choose.
    pub mail_taken: bool,
    /// The bar between the halves has the keys.
    pub bar: bool,
}

pub fn key_facts(state: &State) -> KeyFacts {
    if let Some(mail) = &state.mail {
        return KeyFacts {
            session: true,
            link_marked: mail.marked_link.is_some(),
            enter_moves: true,
            mail: true,
            mail_undo: mail.last_run.is_some() && !mail.is_busy(),
            mail_question: !mail.questions.is_empty(),
            mail_taken: mail.selected_asks_taken() && !mail.is_busy(),
            bar: state.bar_has_focus,
            ..KeyFacts::default()
        };
    }
    state
        .session
        .as_ref()
        .map_or_else(KeyFacts::default, |session| KeyFacts {
            session: true,
            question: session.question.is_some(),
            renaming: session.renaming.is_some(),
            link_marked: session.marked_link.is_some(),
            enter_moves: session.source.transfer == LocationTransfer::Move,
            mail: false,
            mail_undo: false,
            mail_question: false,
            mail_taken: false,
            bar: state.bar_has_focus,
        })
}

/// The message of a press. While a name is typed the text field has the keys;
/// Escape reaches it through the app's input state. An open question has all
/// keys.
pub fn filing_key(key: &Key, modifiers: Modifiers, facts: KeyFacts) -> Option<Message> {
    if !facts.session {
        return None;
    }
    if facts.question {
        return modifiers.is_empty().then(|| question_key(key)).flatten();
    }
    if facts.renaming {
        return None;
    }
    if matches!(key.as_ref(), Key::Named(Named::Tab))
        && (modifiers.is_empty() || modifiers == Modifiers::SHIFT)
        && (facts.bar || !facts.mail_question)
    {
        return Some(Message::ToggleBar);
    }
    if facts.mail_question && modifiers.is_empty() && key.as_ref() == Key::Character("a") {
        return Some(Message::Mail(MailMessage::Automatic(true)));
    }
    if facts.bar {
        return key_message(Bar::Between, Axis::Columns, PaneSide::Start, key, modifiers)
            .map(Message::Split);
    }
    if facts.mail_undo && modifiers == Modifiers::COMMAND && key.as_ref() == Key::Character("z") {
        return Some(Message::Mail(MailMessage::Undo));
    }
    if facts.mail_taken && modifiers.is_empty() {
        if let Some(at) = digit_link(key) {
            return Some(Message::Mail(MailMessage::PressLink(at)));
        }
    }
    if modifiers == Modifiers::SHIFT && key.as_ref() == Key::Named(Named::Enter) {
        return Some(Message::File(transfer_of(!facts.enter_moves)));
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::Enter) if facts.link_marked => Some(Message::PressMarkedLink),
        Key::Named(Named::Enter) => Some(Message::File(transfer_of(facts.enter_moves))),
        Key::Named(Named::ArrowUp) => Some(Message::SelectPrevious),
        Key::Named(Named::ArrowDown) => Some(Message::SelectNext),
        Key::Named(Named::ArrowLeft) => Some(Message::LinkPrevious),
        Key::Named(Named::ArrowRight) => Some(Message::LinkNext),
        Key::Named(Named::F2) if !facts.mail => Some(Message::StartRename),
        Key::Named(Named::F3) if facts.mail => Some(Message::Mail(MailMessage::ShowSelected)),
        Key::Named(Named::F6) => Some(Message::PickFolder),
        Key::Named(Named::F8) => Some(Message::Stay),
        _ => None,
    }
}

/// The place of the link a digit key presses: 1 is the first.
fn digit_link(key: &Key) -> Option<usize> {
    match key.as_ref() {
        Key::Character(digit) => digit.parse::<usize>().ok()?.checked_sub(1),
        _ => None,
    }
}

fn transfer_of(moves: bool) -> LocationTransfer {
    if moves {
        LocationTransfer::Move
    } else {
        LocationTransfer::Copy
    }
}

fn question_key(key: &Key) -> Option<Message> {
    match key.as_ref() {
        Key::Named(Named::Enter) => Some(Message::QuestionConfirm),
        Key::Named(Named::Escape) => Some(Message::QuestionLeave),
        Key::Named(Named::ArrowUp) => Some(Message::QuestionPrevious),
        Key::Named(Named::ArrowDown) => Some(Message::QuestionNext),
        Key::Named(Named::Space) => Some(Message::QuestionToggleMarked),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_about_a_rule_is_answered_and_tab_leaves_while_the_bar_has_the_keys() {
        let facts = KeyFacts {
            session: true,
            mail: true,
            mail_question: true,
            bar: true,
            ..KeyFacts::default()
        };
        let pressed = |key: Key| filing_key(&key, Modifiers::empty(), facts);
        assert_eq!(
            pressed(Key::Character("a".into())),
            Some(Message::Mail(MailMessage::Automatic(true)))
        );
        assert_eq!(pressed(Key::Named(Named::Tab)), Some(Message::ToggleBar));
        assert!(matches!(
            pressed(Key::Named(Named::ArrowRight)),
            Some(Message::Split(_))
        ));
    }
}
