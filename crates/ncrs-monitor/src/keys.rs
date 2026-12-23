//! What a key does while the System page is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::splitter::{key_message, Axis, PaneSide};

use crate::ending::{EndForce, ASK_OFFERED};
use crate::message::MonitorMessage;
use crate::page::SortKey;
use crate::panes::Split;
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
    /// The drive list has the cursor.
    pub drive_focused: bool,
    /// The handle that has the keys, when one has.
    pub bar_focused: Option<Split>,
}

impl KeyFacts {
    pub fn of(state: &State, context_menu_pressed: bool, bound_untyped: bool) -> Self {
        Self {
            filter_focused: state.filter_focused,
            dialog_open: state.end_dialog.is_some(),
            menu_open: state.menu.is_some(),
            context_menu_pressed,
            bound_untyped,
            drive_focused: state.drive_focus.is_some(),
            bar_focused: state.bar_focus,
        }
    }
}

fn is_letter(key: &Key, letter: &str) -> bool {
    matches!(key.as_ref(), Key::Character(typed) if typed.eq_ignore_ascii_case(letter))
}

/// Cmd+F on a Mac, Ctrl+F elsewhere.
fn is_find(key: &Key, modifiers: Modifiers) -> bool {
    modifiers == Modifiers::COMMAND && is_letter(key, "f")
}

fn bar_key(
    split: Split,
    key: &Key,
    modifiers: Modifiers,
) -> Option<ncrs_ui_kit::splitter::SplitMessage<Split>> {
    let axis = match split {
        Split::Side => Axis::Columns,
        Split::Top | Split::Detail => Axis::Rows,
    };
    let side = match split {
        Split::Side | Split::Top => PaneSide::Start,
        Split::Detail => PaneSide::End,
    };
    key_message(split, axis, side, key, modifiers)
}

/// Tab and the keys of whatever the keys are on besides the list: a handle or the drive list.
fn stop_key(key: &Key, modifiers: Modifiers, facts: KeyFacts) -> Option<MonitorKey> {
    use MonitorMessage as M;
    if matches!(key.as_ref(), Key::Named(Named::Tab)) {
        return Some(MonitorKey::Message(if modifiers == Modifiers::SHIFT {
            M::PreviousStop
        } else {
            M::NextStop
        }));
    }
    if let Some(split) = facts.bar_focused {
        return bar_key(split, key, modifiers)
            .map(|moved| MonitorKey::Message(M::Split(moved)))
            .or_else(|| facts.bound_untyped.then_some(MonitorKey::Bound));
    }
    if facts.drive_focused {
        let on_drives = match key.as_ref() {
            Key::Named(Named::ArrowUp) => Some(M::DriveMove(-1)),
            Key::Named(Named::ArrowDown) => Some(M::DriveMove(1)),
            Key::Named(Named::Enter) => Some(M::DriveOpen),
            _ => None,
        };
        return on_drives.map(MonitorKey::Message);
    }
    None
}

/// A held key never gets here: the app repeats movement keys only.
fn dialog_key(key: &Key, modifiers: Modifiers, facts: KeyFacts) -> Option<MonitorKey> {
    use MonitorMessage as M;
    let message = match key.as_ref() {
        Key::Named(Named::Enter) if modifiers.is_empty() => Some(M::DialogEnter),
        Key::Named(Named::Enter) if modifiers == Modifiers::COMMAND => {
            ASK_OFFERED.then_some(M::ConfirmEnd(EndForce::Ask))
        }
        Key::Named(Named::Enter) if modifiers == Modifiers::COMMAND | Modifiers::SHIFT => {
            Some(M::ConfirmEnd(EndForce::Force))
        }
        Key::Named(Named::Tab) => Some(M::DialogFocus(modifiers != Modifiers::SHIFT)),
        Key::Named(Named::ArrowRight) => Some(M::DialogFocus(true)),
        Key::Named(Named::ArrowLeft) => Some(M::DialogFocus(false)),
        _ => None,
    };
    message
        .map(MonitorKey::Message)
        .or_else(|| facts.bound_untyped.then_some(MonitorKey::Bound))
}

fn menu_key(key: &Key, facts: KeyFacts) -> Option<MonitorKey> {
    use MonitorMessage as M;
    let message = match key.as_ref() {
        _ if facts.context_menu_pressed => Some(M::MenuClose),
        Key::Named(Named::ArrowUp) => Some(M::MenuMove(-1)),
        Key::Named(Named::ArrowDown) => Some(M::MenuMove(1)),
        Key::Named(Named::Enter) => Some(M::MenuActivate),
        _ => None,
    };
    message
        .map(MonitorKey::Message)
        .or_else(|| facts.bound_untyped.then_some(MonitorKey::Bound))
}

fn cursor_key(key: &Key, facts: KeyFacts) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(M::Move(-1)),
        Key::Named(Named::ArrowDown) => Some(M::Move(1)),
        Key::Named(Named::PageUp) => Some(M::PageMove(-1)),
        Key::Named(Named::PageDown) => Some(M::PageMove(1)),
        Key::Named(Named::Home) => Some(M::First),
        Key::Named(Named::End) => Some(M::Last),
        Key::Named(Named::Enter) if facts.filter_focused => Some(M::FilterDone),
        Key::Named(Named::Enter) => Some(M::ToggleDetail),
        _ => None,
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

/// How far Shift+arrow goes back, in single steps.
const LONG_STEP: isize = 10;

/// The keys that are text while the filter field has the focus.
fn page_key(key: &Key, modifiers: Modifiers) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    let plain = (modifiers - Modifiers::SHIFT).is_empty();
    let step = if modifiers == Modifiers::SHIFT {
        LONG_STEP
    } else {
        1
    };
    match key.as_ref() {
        Key::Named(Named::ArrowLeft) if plain => return Some(M::LookBack(-step)),
        Key::Named(Named::ArrowRight) if plain => return Some(M::LookBack(step)),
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
    let message = |message| Some(MonitorKey::Message(message));
    let plain = (modifiers - Modifiers::SHIFT).is_empty();

    if matches!(key.as_ref(), Key::Named(Named::Escape)) {
        return message(M::Escape);
    }
    if facts.dialog_open {
        return dialog_key(key, modifiers, facts);
    }
    if facts.menu_open {
        return menu_key(key, facts);
    }
    if is_find(key, modifiers) {
        return message(M::FocusFilter);
    }
    if facts.context_menu_pressed {
        return message(M::OpenMenuAtCursor);
    }
    if plain && !facts.filter_focused {
        if let Some(stop) = stop_key(key, modifiers, facts) {
            return Some(stop);
        }
    }
    if plain {
        if let Some(moved) = cursor_key(key, facts) {
            return message(moved);
        }
    }
    // A field that has the focus types the letters itself; what reaches here
    // from it is not text.
    if !facts.filter_focused {
        if let Some(pressed) = page_key(key, modifiers) {
            return message(pressed);
        }
    }
    facts.bound_untyped.then_some(MonitorKey::Bound)
}

#[cfg(test)]
mod tests {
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
        drive_focused: false,
        bar_focused: None,
    };

    #[test]
    fn tab_moves_the_cursor_to_the_drives_and_enter_opens_one() {
        let on_drives = KeyFacts {
            drive_focused: true,
            ..KeyFacts::default()
        };
        let tab = Key::Named(Named::Tab);
        assert_eq!(
            on_list(&tab, Modifiers::empty()),
            Some(MonitorMessage::NextStop)
        );
        assert_eq!(
            pressed(&Key::Named(Named::Enter), Modifiers::empty(), on_drives),
            Some(MonitorMessage::DriveOpen)
        );
        assert_eq!(
            pressed(&tab, Modifiers::SHIFT, on_drives),
            Some(MonitorMessage::PreviousStop)
        );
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
    fn arrows_go_back_in_time_and_shift_takes_the_long_step() {
        let left = Key::Named(Named::ArrowLeft);
        assert_eq!(
            on_list(&left, Modifiers::empty()),
            Some(MonitorMessage::LookBack(-1))
        );
        assert_eq!(
            on_list(&Key::Named(Named::ArrowRight), Modifiers::SHIFT),
            Some(MonitorMessage::LookBack(LONG_STEP))
        );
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
            Some(MonitorMessage::Move(1))
        );
        assert_eq!(
            pressed(&Key::Named(Named::Enter), Modifiers::empty(), facts),
            Some(MonitorMessage::FilterDone)
        );
    }

    #[test]
    fn find_focuses_the_filter() {
        assert_eq!(
            on_list(&character("f"), Modifiers::COMMAND),
            Some(MonitorMessage::FocusFilter)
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
        assert_eq!(pressed(&Key::Named(Named::ArrowDown), none, DIALOG), None);
        assert_eq!(
            pressed(&enter, none, DIALOG),
            Some(MonitorMessage::DialogEnter)
        );
        assert_eq!(
            pressed(&enter, Modifiers::COMMAND, DIALOG),
            ASK_OFFERED.then_some(MonitorMessage::ConfirmEnd(EndForce::Ask))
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
