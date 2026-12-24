//! What a key means on a page, by what has the keyboard there.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

/// What has the keyboard of a page. It has no `Default`: a page that forgot to say it would take
/// the letters away from its own text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyMode {
    /// A list or a bar: every key of the tab counts.
    List,
    /// The filter: letters, Space, Home, End, Left and Right belong to the text.
    Field,
    /// A form or an editor: only Escape is the page's, and Tab is the app's, from field to field.
    Text,
    Menu,
    Question,
}

impl KeyMode {
    pub const fn takes_text(self) -> bool {
        matches!(self, Self::Field | Self::Text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

impl Step {
    /// How many rows it moves; `page` is what PageUp and PageDown move by.
    pub const fn rows(self, page: isize) -> isize {
        match self {
            Self::Up => -1,
            Self::Down => 1,
            Self::PageUp => -page,
            Self::PageDown => page,
            Self::First => isize::MIN,
            Self::Last => isize::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKey {
    Move(Step),
    /// Shift with a movement.
    Extend(Step),
    /// Left or Right; `coarse` with Shift.
    Side {
        right: bool,
        coarse: bool,
    },
    Space,
    MarkAll,
    Enter,
    Escape,
    Find,
    /// The menu key of the keymap, or a tap on Option.
    Menu,
    /// Tab: the next stop inside the page.
    NextStop {
        back: bool,
    },
}

/// The message of a key press on a page; `None` leaves the key to the app. `menu_pressed` says that
/// the keymap opens a row menu with this press, `own` what the tab's own shortcuts make of it.
pub fn page_key<M>(
    mode: KeyMode,
    key: &Key,
    held: Modifiers,
    menu_pressed: bool,
    own: impl FnOnce() -> Option<M>,
    page: impl Fn(PageKey) -> M,
) -> Option<M> {
    if mode == KeyMode::List && !menu_pressed {
        if let Some(message) = own() {
            return Some(message);
        }
    }
    let pressed = if menu_pressed {
        Some(PageKey::Menu)
    } else {
        base_key(key, held)
    };
    pressed.filter(|found| reaches(mode, *found)).map(page)
}

const fn reaches(mode: KeyMode, key: PageKey) -> bool {
    match mode {
        KeyMode::List => true,
        KeyMode::Field => matches!(
            key,
            PageKey::Move(Step::Up | Step::Down | Step::PageUp | Step::PageDown)
                | PageKey::Enter
                | PageKey::Escape
                | PageKey::NextStop { .. }
        ),
        KeyMode::Text => matches!(key, PageKey::Escape),
        KeyMode::Menu => !matches!(key, PageKey::Extend(_) | PageKey::MarkAll | PageKey::Find),
        KeyMode::Question => matches!(
            key,
            PageKey::Side { .. }
                | PageKey::Space
                | PageKey::Enter
                | PageKey::Escape
                | PageKey::NextStop { .. }
        ),
    }
}

fn base_key(key: &Key, held: Modifiers) -> Option<PageKey> {
    let shift = held == Modifiers::SHIFT;
    let plain = held.is_empty();
    let named = match key.as_ref() {
        // "/" is a shifted key on some layouts.
        Key::Character("/") if plain || shift => return Some(PageKey::Find),
        // Caps Lock makes them capitals.
        Key::Character("f" | "F") if held == Modifiers::COMMAND => return Some(PageKey::Find),
        Key::Character("a" | "A") if held == Modifiers::COMMAND => return Some(PageKey::MarkAll),
        Key::Named(named) if plain || shift => named,
        _ => return None,
    };
    if let Some(step) = step_of(named) {
        return Some(if shift {
            PageKey::Extend(step)
        } else {
            PageKey::Move(step)
        });
    }
    match named {
        Named::ArrowLeft | Named::ArrowRight => Some(PageKey::Side {
            right: named == Named::ArrowRight,
            coarse: shift,
        }),
        Named::Tab => Some(PageKey::NextStop { back: shift }),
        Named::Space if plain => Some(PageKey::Space),
        Named::Enter if plain => Some(PageKey::Enter),
        Named::Escape if plain => Some(PageKey::Escape),
        _ => None,
    }
}

const fn step_of(named: Named) -> Option<Step> {
    match named {
        Named::ArrowUp => Some(Step::Up),
        Named::ArrowDown => Some(Step::Down),
        Named::PageUp => Some(Step::PageUp),
        Named::PageDown => Some(Step::PageDown),
        Named::Home => Some(Step::First),
        Named::End => Some(Step::Last),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::test_support::parsed;

    #[test]
    fn a_step_moves_one_row_a_page_or_to_the_end() {
        let steps = [
            Step::Up,
            Step::Down,
            Step::PageUp,
            Step::PageDown,
            Step::First,
            Step::Last,
        ];
        assert_eq!(
            steps.map(|step| step.rows(7)),
            [-1, 1, -7, 7, isize::MIN, isize::MAX]
        );
    }

    const MODES: [KeyMode; 5] = [
        KeyMode::List,
        KeyMode::Field,
        KeyMode::Text,
        KeyMode::Menu,
        KeyMode::Question,
    ];

    fn meant(mode: KeyMode, chord: &str) -> Option<PageKey> {
        let (key, held) = parsed(chord)?;
        page_key(mode, &key, held, chord == "menu", || None, |found| found)
    }

    /// The keys of `chords` that reach the page in `mode`.
    fn reaching(mode: KeyMode, chords: &str) -> Vec<&str> {
        chords
            .split_whitespace()
            .filter(|chord| meant(mode, chord).is_some())
            .collect()
    }

    const EVERY_KEY: &str = "up down pageup pagedown home end shift+up shift+end left right \
                             space cmd+a enter esc / cmd+f menu tab shift+tab";

    #[test]
    fn only_the_filter_and_a_form_take_text() {
        let taking: Vec<_> = MODES.into_iter().filter(|mode| mode.takes_text()).collect();
        assert_eq!(taking, [KeyMode::Field, KeyMode::Text]);
    }

    #[test]
    fn the_shortcuts_of_the_tab_come_first_and_only_while_the_list_has_the_keys() {
        for mode in MODES {
            let (key, held) = parsed("enter").unwrap();
            let sent = page_key(mode, &key, held, false, || Some("own"), |_| "page");
            let expected = match mode {
                KeyMode::List => Some("own"),
                KeyMode::Text => None,
                KeyMode::Field | KeyMode::Menu | KeyMode::Question => Some("page"),
            };
            assert_eq!(sent, expected, "{mode:?}");
        }
    }

    #[test]
    fn every_key_of_the_page_reaches_a_list() {
        let all: Vec<_> = EVERY_KEY.split_whitespace().collect();
        assert_eq!(reaching(KeyMode::List, EVERY_KEY), all);
    }

    #[test]
    fn the_filter_leaves_the_page_up_and_down_enter_escape_and_tab() {
        assert_eq!(
            reaching(KeyMode::Field, EVERY_KEY),
            [
                "up",
                "down",
                "pageup",
                "pagedown",
                "enter",
                "esc",
                "tab",
                "shift+tab"
            ]
        );
    }

    #[test]
    fn a_form_leaves_the_page_escape_and_the_app_tab() {
        assert_eq!(reaching(KeyMode::Text, EVERY_KEY), ["esc"]);
    }

    #[test]
    fn a_menu_neither_marks_nor_searches() {
        assert_eq!(
            reaching(
                KeyMode::Menu,
                "shift+up cmd+a / cmd+f up enter space esc menu"
            ),
            ["up", "enter", "space", "esc", "menu"]
        );
    }

    #[test]
    fn a_question_takes_the_keys_between_its_buttons_and_no_list_key() {
        assert_eq!(
            reaching(KeyMode::Question, EVERY_KEY),
            ["left", "right", "space", "enter", "esc", "tab", "shift+tab"]
        );
    }

    #[test]
    fn slash_searches_also_where_it_needs_shift() {
        assert_eq!(meant(KeyMode::List, "/"), Some(PageKey::Find));
        assert_eq!(meant(KeyMode::List, "shift+/"), Some(PageKey::Find));
    }

    #[test]
    fn cmd_with_a_capital_letter_is_the_same_key() {
        assert_eq!(meant(KeyMode::List, "cmd+F"), Some(PageKey::Find));
        assert_eq!(meant(KeyMode::List, "cmd+A"), Some(PageKey::MarkAll));
        assert_eq!(meant(KeyMode::List, "shift+cmd+A"), None);
    }

    #[test]
    fn a_key_with_another_modifier_is_left_to_the_app() {
        for chord in [
            "cmd+down",
            "alt+left",
            "shift+enter",
            "shift+space",
            "a",
            "f5",
        ] {
            assert_eq!(meant(KeyMode::List, chord), None, "{chord}");
        }
    }
}
