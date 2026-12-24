//! What a key does while the filing tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_intake::LocationTransfer;

use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::mail::MailMessage;
use crate::message::Message;
use crate::panes::STOPS;
use crate::question::{Choice, Question};
use crate::state::State;

/// What the keys read of the state of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyFacts {
    /// A source is shown; without one the tab has no keys of its own.
    pub session: bool,
    pub mode: KeyMode,
    /// Cmd+Enter moves, as the source is set; with Shift it does the other.
    pub enter_moves: bool,
    /// The tab shows a mailbox.
    pub mail: bool,
    /// A run of this tab can be taken back.
    pub mail_undo: bool,
    /// The question about several targets is up with its focus on leaving the file.
    pub on_leave: bool,
    /// The mail under the cursor has a taken name to answer: the digits choose.
    pub mail_taken: bool,
    /// The bar between the halves has the keys.
    pub bar: bool,
}

impl Default for KeyFacts {
    fn default() -> Self {
        Self {
            session: false,
            mode: KeyMode::List,
            enter_moves: false,
            mail: false,
            mail_undo: false,
            on_leave: false,
            mail_taken: false,
            bar: false,
        }
    }
}

pub fn key_facts(state: &State) -> KeyFacts {
    let shared = KeyFacts {
        session: true,
        mode: state.key_mode(),
        bar: state.focus.bar(&STOPS).is_some(),
        ..KeyFacts::default()
    };
    match (&state.mail, &state.session) {
        (Some(mail), _) => KeyFacts {
            enter_moves: true,
            mail: true,
            mail_undo: mail.last_run.is_some() && !mail.is_busy(),
            mail_taken: mail.selected_asks_taken() && !mail.is_busy(),
            ..shared
        },
        (None, Some(session)) => KeyFacts {
            enter_moves: session.source.transfer == LocationTransfer::Move,
            on_leave: session.question.as_ref().and_then(Question::focused) == Some(Choice::Leave),
            ..shared
        },
        (None, None) => KeyFacts::default(),
    }
}

/// The message of a press. What files, answers or decides leaves the crate as a message of its own
/// and not as a key of the page: the app holds these back when the trial is over.
pub fn filing_key(
    key: &Key,
    held: Modifiers,
    facts: KeyFacts,
    menu_pressed: bool,
) -> Option<Message> {
    if !facts.session {
        return None;
    }
    let asks = facts.mode == KeyMode::Question;
    if asks && held.is_empty() {
        match key.as_ref() {
            Key::Character("a" | "A") if facts.mail => {
                return Some(Message::Mail(MailMessage::Automatic(true)))
            }
            Key::Named(Named::ArrowUp) if !facts.mail => return Some(Message::QuestionPrevious),
            Key::Named(Named::ArrowDown) if !facts.mail => return Some(Message::QuestionNext),
            _ => {}
        }
    }
    let own = || own_key(key, held, facts);
    let to_page = |found| Message::Page(PageMessage::Key(found));
    let message = page_key(facts.mode, key, held, menu_pressed, own, to_page)?;
    match message {
        // There is no filter that could take the keys.
        Message::Page(PageMessage::Key(PageKey::Find)) => None,
        Message::Page(PageMessage::Key(found)) if asks && !facts.mail => {
            Some(question_key(found, facts.on_leave).unwrap_or(message))
        }
        _ => Some(message),
    }
}

/// The keys of the list that are not those of every page.
fn own_key(key: &Key, held: Modifiers, facts: KeyFacts) -> Option<Message> {
    if facts.bar {
        return None;
    }
    let is_enter = key.as_ref() == Key::Named(Named::Enter);
    if held == Modifiers::COMMAND {
        return match key.as_ref() {
            _ if is_enter => Some(Message::File(transfer_of(facts.enter_moves))),
            Key::Character("z" | "Z") if facts.mail_undo => Some(Message::Mail(MailMessage::Undo)),
            _ => None,
        };
    }
    if held == Modifiers::COMMAND | Modifiers::SHIFT {
        return (is_enter && !facts.mail).then(|| Message::File(transfer_of(!facts.enter_moves)));
    }
    if !held.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::F2) if !facts.mail => Some(Message::StartRename),
        Key::Named(Named::F3) if facts.mail => Some(Message::Mail(MailMessage::ShowSelected)),
        Key::Named(Named::F6) => Some(Message::PickFolder),
        Key::Named(Named::F8) => Some(Message::Stay),
        _ if facts.mail_taken => {
            digit_link(key).map(|at| Message::Mail(MailMessage::PressLink(at)))
        }
        _ => None,
    }
}

/// What a key does in the question about several targets; `None` leaves it to the page.
const fn question_key(key: PageKey, on_leave: bool) -> Option<Message> {
    match key {
        PageKey::Enter if on_leave => Some(Message::QuestionLeave),
        PageKey::Enter => Some(Message::QuestionConfirm),
        PageKey::Space => Some(Message::QuestionToggleMarked),
        PageKey::Side { right, .. } => Some(Message::QuestionFocus { back: !right }),
        PageKey::NextStop { back } => Some(Message::QuestionFocus { back }),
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

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::page::keys::Step;

    use super::*;

    #[test]
    fn a_question_about_a_rule_is_answered_and_tab_walks_its_buttons_while_the_bar_has_the_keys() {
        let facts = KeyFacts {
            session: true,
            mode: KeyMode::Question,
            mail: true,
            bar: true,
            ..KeyFacts::default()
        };
        let pressed = |key: Key| filing_key(&key, Modifiers::empty(), facts, false);
        assert_eq!(
            pressed(Key::Character("a".into())),
            Some(Message::Mail(MailMessage::Automatic(true)))
        );
        assert_eq!(
            pressed(Key::Named(Named::Tab)),
            Some(Message::Page(PageMessage::Key(PageKey::NextStop {
                back: false
            })))
        );
        assert!(matches!(
            pressed(Key::Named(Named::ArrowRight)),
            Some(Message::Page(PageMessage::Key(PageKey::Side {
                right: true,
                ..
            })))
        ));
    }

    #[test]
    fn slash_and_cmd_f_leave_the_keys_with_the_list() {
        for mail in [false, true] {
            let facts = KeyFacts {
                session: true,
                mail,
                ..KeyFacts::default()
            };
            let pressed = |key: Key, held| filing_key(&key, held, facts, false);
            assert_eq!(
                pressed(Key::Character("/".into()), Modifiers::empty()),
                None
            );
            assert_eq!(
                pressed(Key::Character("f".into()), Modifiers::COMMAND),
                None
            );
            assert_eq!(
                pressed(Key::Named(Named::ArrowDown), Modifiers::empty()),
                Some(Message::Page(PageMessage::Key(PageKey::Move(Step::Down))))
            );
        }
    }
}
