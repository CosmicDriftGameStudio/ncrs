//! What a key does while the System page is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode};
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::ending::EndForce;
use crate::message::MonitorMessage;
use crate::page::SortKey;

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
        Key::Character("+" | "=") if plain => return Some(M::WiderSpan),
        Key::Character("-") if plain => return Some(M::CloserSpan),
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

/// `on_drives`: the drive list has the keys, so none may act on the programs.
/// `menu_pressed`: the press is the keymap's key for the context menu.
pub fn monitor_key(
    mode: KeyMode,
    on_drives: bool,
    key: &Key,
    held: Modifiers,
    menu_pressed: bool,
) -> Option<MonitorMessage> {
    force_key(key, held)
        .filter(|_| mode == KeyMode::Question)
        .or_else(|| {
            page_key(
                mode,
                key,
                held,
                menu_pressed,
                || own_key(key, held).filter(|own| !(on_drives && own.acts_on_programs())),
                |meant| MonitorMessage::Page(PageMessage::Key(meant)),
            )
        })
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::page::keys::{PageKey, Step};

    use super::*;

    fn character(letter: &str) -> Key {
        Key::Character(letter.into())
    }

    fn page(key: PageKey) -> Option<MonitorMessage> {
        Some(MonitorMessage::Page(PageMessage::Key(key)))
    }

    fn on_list(key: &Key, held: Modifiers) -> Option<MonitorMessage> {
        monitor_key(KeyMode::List, false, key, held, false)
    }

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
            ("+", M::WiderSpan),
            ("-", M::CloserSpan),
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
        let typed = |key: &Key| monitor_key(KeyMode::Field, false, key, Modifiers::empty(), false);
        for letter in ["c", "m", "d", "k", "p", "+"] {
            assert_eq!(typed(&character(letter)), None);
        }
        assert_eq!(typed(&Key::Named(Named::ArrowLeft)), None);
        assert_eq!(
            typed(&Key::Named(Named::ArrowDown)),
            page(PageKey::Move(Step::Down))
        );
        assert_eq!(typed(&Key::Named(Named::Enter)), page(PageKey::Enter));
    }

    #[test]
    fn find_focuses_the_filter() {
        assert_eq!(
            on_list(&character("f"), Modifiers::COMMAND),
            page(PageKey::Find)
        );
    }

    #[test]
    fn escape_always_goes_to_the_page_which_closes_the_top_layer_first() {
        for mode in [
            KeyMode::List,
            KeyMode::Question,
            KeyMode::Menu,
            KeyMode::Field,
        ] {
            assert_eq!(
                monitor_key(
                    mode,
                    false,
                    &Key::Named(Named::Escape),
                    Modifiers::empty(),
                    false
                ),
                page(PageKey::Escape)
            );
        }
    }

    #[test]
    fn the_dialog_ends_only_with_a_chord_and_never_with_k_again() {
        let asked = |key: &Key, held| monitor_key(KeyMode::Question, false, key, held, false);
        let none = Modifiers::empty();
        let enter = Key::Named(Named::Enter);
        for letter in ["k", "c"] {
            assert_eq!(asked(&character(letter), none), None);
        }
        assert_eq!(
            asked(&Key::Named(Named::ArrowDown), none),
            None,
            "a question has no cursor"
        );
        assert_eq!(asked(&enter, none), page(PageKey::Enter));
        assert_eq!(
            asked(&enter, Modifiers::COMMAND),
            Some(MonitorMessage::ConfirmEnd(EndForce::Ask))
        );
        assert_eq!(
            asked(&enter, Modifiers::COMMAND | Modifiers::SHIFT),
            Some(MonitorMessage::ConfirmEnd(EndForce::Force))
        );
    }

    #[test]
    fn a_key_the_page_has_no_use_for_stays_with_the_app() {
        assert_eq!(on_list(&Key::Named(Named::F12), Modifiers::empty()), None);
    }
}
