//! What a key does while the System page is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode};

use crate::ending::EndForce;
use crate::message::MonitorMessage;
use crate::page::SortKey;
use crate::state::State;

#[derive(Debug, Clone)]
pub enum MonitorKey {
    Message(MonitorMessage),
    /// The key is bound to something that is not the page's: the app sends
    /// that binding on.
    Bound,
}

/// What the page and the app know about the press.
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyFacts {
    pub filter_focused: bool,
    pub dialog_open: bool,
    pub menu_open: bool,
    /// The press is the keymap's key for the context menu (Shift+F10).
    pub context_menu_pressed: bool,
    /// The press is bound to something and is not a key a text field types.
    pub bound_untyped: bool,
}

impl KeyFacts {
    pub fn of(state: &State, context_menu_pressed: bool, bound_untyped: bool) -> Self {
        Self {
            filter_focused: state.filter_focused,
            dialog_open: state.end_dialog.is_some(),
            menu_open: state.menu.is_some(),
            context_menu_pressed,
            bound_untyped,
        }
    }

    /// What has the keyboard of the page.
    pub const fn mode(self) -> KeyMode {
        if self.dialog_open {
            KeyMode::Question
        } else if self.menu_open {
            KeyMode::Menu
        } else if self.filter_focused {
            KeyMode::Field
        } else {
            KeyMode::List
        }
    }
}

fn is_letter(key: &Key, letter: &str) -> bool {
    matches!(key.as_ref(), Key::Character(typed) if typed.eq_ignore_ascii_case(letter))
}

/// Ending without the question of the dialog's buttons. A held key never gets here: the app
/// repeats movement keys only.
fn force_key(key: &Key, modifiers: Modifiers) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    if !matches!(key.as_ref(), Key::Named(Named::Enter)) {
        return None;
    }
    if modifiers == Modifiers::COMMAND {
        // Ignored by the update where asking is not offered.
        Some(M::ConfirmEnd(EndForce::Ask))
    } else {
        (modifiers == Modifiers::COMMAND | Modifiers::SHIFT)
            .then_some(M::ConfirmEnd(EndForce::Force))
    }
}

pub const COPY_KEY: &str = if cfg!(target_os = "macos") {
    "⌘C"
} else {
    "Ctrl+C"
};
pub const FIND_KEY: &str = if cfg!(target_os = "macos") {
    "⌘F"
} else {
    "Ctrl+F"
};

/// The page's own shortcuts: they count while the list or a handle has the keys.
fn own_key(key: &Key, modifiers: Modifiers) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    let plain = (modifiers - Modifiers::SHIFT).is_empty();
    match key.as_ref() {
        // "=" is where "+" sits unshifted on a US keyboard.
        Key::Character("+" | "=") if plain => return Some(M::CloserSpan),
        Key::Character("-") if plain => return Some(M::WiderSpan),
        _ => {}
    }
    if modifiers == Modifiers::COMMAND && is_letter(key, "c") {
        return Some(M::CopySelectedCommand);
    }
    if !modifiers.is_empty() {
        return None;
    }
    [
        ("p", M::PreviousPeak),
        ("c", M::SortBy(SortKey::Cpu)),
        ("m", M::NextMemorySort),
        ("d", M::NextDiskSort),
        ("s", M::SortBy(SortKey::Age)),
        ("t", M::SortBy(SortKey::CpuTime)),
        ("g", M::NextKind),
        ("k", M::AskEnd),
        ("o", M::GoToSelectedFolder),
    ]
    .into_iter()
    .find_map(|(letter, message)| is_letter(key, letter).then_some(message))
}

pub fn monitor_key(key: &Key, modifiers: Modifiers, facts: KeyFacts) -> Option<MonitorKey> {
    use MonitorMessage as M;
    let mode = facts.mode();
    let message = if matches!(key.as_ref(), Key::Named(Named::Escape)) {
        Some(M::Escape)
    } else {
        force_key(key, modifiers)
            .filter(|_| mode == KeyMode::Question)
            .or_else(|| {
                page_key(
                    mode,
                    key,
                    modifiers,
                    facts.context_menu_pressed,
                    || own_key(key, modifiers),
                    M::Page,
                )
            })
    };
    message
        .map(MonitorKey::Message)
        .or_else(|| facts.bound_untyped.then_some(MonitorKey::Bound))
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::page::keys::{PageKey, Step};

    use super::*;

    fn character(letter: &str) -> Key {
        Key::Character(letter.into())
    }

    fn pressed(key: &Key, modifiers: Modifiers, facts: KeyFacts) -> Option<MonitorMessage> {
        match monitor_key(key, modifiers, facts)? {
            MonitorKey::Message(message) => Some(message),
            MonitorKey::Bound => None,
        }
    }

    fn on_list(key: &Key, modifiers: Modifiers) -> Option<MonitorMessage> {
        pressed(key, modifiers, KeyFacts::default())
    }

    const DIALOG: KeyFacts = KeyFacts {
        filter_focused: false,
        dialog_open: true,
        menu_open: false,
        context_menu_pressed: false,
        bound_untyped: false,
    };

    #[test]
    fn each_letter_sorts_or_acts_while_the_list_has_the_keys() {
        use MonitorMessage as M;
        for (letter, message) in [
            ("p", M::PreviousPeak),
            ("c", M::SortBy(SortKey::Cpu)),
            ("m", M::NextMemorySort),
            ("d", M::NextDiskSort),
            ("s", M::SortBy(SortKey::Age)),
            ("t", M::SortBy(SortKey::CpuTime)),
            ("g", M::NextKind),
            ("k", M::AskEnd),
            ("o", M::GoToSelectedFolder),
            ("+", M::CloserSpan),
            ("-", M::WiderSpan),
        ] {
            assert_eq!(
                on_list(&character(letter), Modifiers::empty()),
                Some(message),
                "{letter}"
            );
        }
        assert_eq!(
            on_list(&character("c"), Modifiers::COMMAND),
            Some(M::CopySelectedCommand)
        );
        assert_eq!(on_list(&character("k"), Modifiers::COMMAND), None);
    }

    #[test]
    fn letters_are_only_text_while_the_filter_field_has_the_focus() {
        let facts = KeyFacts {
            filter_focused: true,
            ..KeyFacts::default()
        };
        for letter in ["c", "m", "d", "k", "p", "+"] {
            assert_eq!(pressed(&character(letter), Modifiers::empty(), facts), None);
        }
        assert_eq!(
            pressed(&Key::Named(Named::ArrowLeft), Modifiers::empty(), facts),
            None
        );
        assert_eq!(
            pressed(&Key::Named(Named::ArrowDown), Modifiers::empty(), facts),
            Some(MonitorMessage::Page(PageKey::Move(Step::Down)))
        );
        assert_eq!(
            pressed(&Key::Named(Named::Enter), Modifiers::empty(), facts),
            Some(MonitorMessage::Page(PageKey::Enter))
        );
    }

    #[test]
    fn find_focuses_the_filter() {
        assert_eq!(
            on_list(&character("f"), Modifiers::COMMAND),
            Some(MonitorMessage::Page(PageKey::Find))
        );
    }

    #[test]
    fn escape_always_goes_to_the_page_which_closes_the_top_layer_first() {
        for facts in [
            KeyFacts::default(),
            DIALOG,
            KeyFacts {
                menu_open: true,
                ..KeyFacts::default()
            },
            KeyFacts {
                filter_focused: true,
                ..KeyFacts::default()
            },
        ] {
            assert_eq!(
                pressed(&Key::Named(Named::Escape), Modifiers::empty(), facts),
                Some(MonitorMessage::Escape)
            );
        }
    }

    #[test]
    fn the_dialog_ends_only_with_a_chord_and_never_with_k_again() {
        let none = Modifiers::empty();
        let enter = Key::Named(Named::Enter);
        for letter in ["k", "c"] {
            assert_eq!(pressed(&character(letter), none, DIALOG), None);
        }
        assert_eq!(
            pressed(&Key::Named(Named::ArrowDown), none, DIALOG),
            None,
            "a question has no cursor"
        );
        assert_eq!(
            pressed(&enter, none, DIALOG),
            Some(MonitorMessage::Page(PageKey::Enter))
        );
        assert_eq!(
            pressed(&enter, Modifiers::COMMAND, DIALOG),
            Some(MonitorMessage::ConfirmEnd(EndForce::Ask))
        );
        assert_eq!(
            pressed(&enter, Modifiers::COMMAND | Modifiers::SHIFT, DIALOG),
            Some(MonitorMessage::ConfirmEnd(EndForce::Force))
        );
    }

    #[test]
    fn a_bound_key_is_handed_back_to_the_app() {
        let facts = KeyFacts {
            bound_untyped: true,
            ..KeyFacts::default()
        };
        assert!(matches!(
            monitor_key(&Key::Named(Named::F12), Modifiers::empty(), facts),
            Some(MonitorKey::Bound)
        ));
    }
}
