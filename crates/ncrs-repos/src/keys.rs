//! The keys of the Repos tab once `[keys.repos]` is applied, and what a press
//! does while the tab is up. The app builds [`ReposKeys`] from the config and
//! hands them to the tab; the key handler, the menus and the tooltips read them.

use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{ChordTable, ChordTableError, TabActions};
use ncrs_ui_kit::page::keys::{page_key, KeyMode};
use ncrs_ui_kit::page::list_page::PageMessage;

pub use ncrs_config::keymap::{Chord, KeyOverride};

use crate::message::{AtCursor, Message, Ui};
use crate::shortcuts::Shortcut;

/// Why `[keys.repos]` cannot be applied: the place of the line in the
/// overrides, and what is wrong with it.
pub type ReposKeysError = ChordTableError;

/// The keys of every action of the tab, the first one of an action is the one shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReposKeys {
    /// By [`Shortcut::index`].
    table: ChordTable,
}

impl Default for ReposKeys {
    fn default() -> Self {
        Self::defaults_for(cfg!(target_os = "macos"))
    }
}

impl ReposKeys {
    /// The keys the actions ship with on a Mac (`mac`) or elsewhere, whatever
    /// this binary runs on.
    pub fn defaults_for(mac: bool) -> Self {
        let command = if mac {
            Modifiers::LOGO
        } else {
            Modifiers::CTRL
        };
        Self {
            table: ChordTable::new(
                Shortcut::ALL
                    .iter()
                    .map(|&shortcut| vec![shortcut.default_chord(command)])
                    .collect(),
            ),
        }
    }

    /// The default keys with the actions of `overrides` rebound: a named
    /// action loses its default key and gets exactly the listed ones, `[]`
    /// leaves it without a key. Two actions on one key are refused.
    pub fn with_overrides(overrides: &[KeyOverride], mac: bool) -> Result<Self, ReposKeysError> {
        let place_of = |name: &str| Shortcut::from_name(name).map(Shortcut::index);
        let name_of = |index: usize| Shortcut::ALL.get(index).map_or("", |s| s.name());
        let table = Self::defaults_for(mac).table.with_overrides(
            overrides,
            &TabActions {
                table: "repos",
                place_of,
                name_of,
                retired: &[],
            },
        )?;
        Ok(Self { table })
    }

    /// The keys of one action, the one shown first.
    pub fn chords(&self, shortcut: Shortcut) -> &[Chord] {
        self.table.chords(shortcut.index())
    }

    /// The action a press stands for. A symbol that needs Shift on some
    /// layouts (`*`) counts with or without it.
    pub fn pressed(&self, key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
        let find = |held: Modifiers| {
            let index = self.table.pressed(key, held)?;
            Shortcut::ALL.get(index).copied()
        };
        find(modifiers).or_else(|| {
            let is_symbol =
                matches!(key, Key::Character(text) if text.chars().all(|c| !c.is_alphanumeric()));
            (is_symbol && modifiers == Modifiers::SHIFT)
                .then(|| find(Modifiers::empty()))
                .flatten()
        })
    }

    /// The first key of the action as this platform spells it: `⇧⌘E` on a
    /// Mac, `Ctrl+Shift+E` elsewhere; empty for an action without a key.
    pub fn label(&self, shortcut: Shortcut) -> String {
        self.table.label(shortcut.index())
    }
}

/// A key of the app's own keymap that the tab answers for the row under its
/// cursor: the app resolves the press, so the tab follows what the user bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKey {
    ContextMenu,
    OpenTerminal,
    CopyPath,
}

/// The message of a press; `app_key` is what the app's keymap makes of it.
pub fn repos_key(
    keys: &ReposKeys,
    mode: KeyMode,
    key: &Key,
    held: Modifiers,
    app_key: Option<AppKey>,
) -> Option<Message> {
    let at_cursor = |shortcut| Some(Message::Ui(Ui::AtCursor(shortcut)));
    let own = || match app_key {
        Some(AppKey::OpenTerminal) => at_cursor(AtCursor::OpenTerminal),
        Some(AppKey::CopyPath) => at_cursor(AtCursor::CopyPath),
        Some(AppKey::ContextMenu) | None => keys.pressed(key, held).map(Shortcut::message),
    };
    let menu_pressed = app_key == Some(AppKey::ContextMenu);
    page_key(mode, key, held, menu_pressed, own, |pressed| {
        Message::Page(PageMessage::Key(pressed))
    })
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;
    use ncrs_ui_kit::page::keys::{PageKey, Step};

    use super::*;

    fn chord(held: Modifiers, letter: &str) -> Chord {
        (held, Key::Character(letter.into()))
    }

    #[test]
    fn every_default_key_is_its_own_on_both_platforms() {
        for mac in [true, false] {
            let keys = ReposKeys::defaults_for(mac);
            for (index, left) in Shortcut::ALL.iter().enumerate() {
                for right in Shortcut::ALL.iter().skip(index + 1) {
                    assert_ne!(
                        keys.chords(*left),
                        keys.chords(*right),
                        "{left:?} and {right:?}, mac: {mac}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_key_finds_its_shortcut() {
        for mac in [true, false] {
            let keys = ReposKeys::defaults_for(mac);
            for shortcut in Shortcut::ALL {
                for (held, key) in keys.chords(*shortcut) {
                    assert_eq!(keys.pressed(key, *held), Some(*shortcut), "mac: {mac}");
                }
            }
        }
    }

    #[test]
    fn the_names_find_their_shortcut() {
        for shortcut in Shortcut::ALL {
            assert_eq!(Shortcut::from_name(shortcut.name()), Some(*shortcut));
        }
    }

    #[test]
    fn the_star_key_works_with_and_without_shift() {
        let keys = ReposKeys::defaults_for(false);
        let star = Key::Character("*".into());
        assert_eq!(
            keys.pressed(&star, Modifiers::empty()),
            Some(Shortcut::Favourite)
        );
        assert_eq!(
            keys.pressed(&star, Modifiers::SHIFT),
            Some(Shortcut::Favourite)
        );
        assert_eq!(keys.pressed(&star, Modifiers::CTRL), None);
    }

    #[test]
    fn an_override_replaces_the_default_key() {
        let held = Modifiers::CTRL | Modifiers::ALT;
        let keys = ReposKeys::with_overrides(
            &[KeyOverride {
                action: "fetch".to_owned(),
                chords: vec![chord(held, "q")],
            }],
            false,
        )
        .unwrap();
        assert_eq!(
            keys.pressed(&Key::Character("q".into()), held),
            Some(Shortcut::Fetch)
        );
        let (default_held, default_key) = Shortcut::Fetch.default_chord(Modifiers::CTRL);
        assert_eq!(keys.pressed(&default_key, default_held), None);
        let expected = if cfg!(target_os = "macos") {
            "\u{2303}\u{2325}Q"
        } else {
            "Ctrl+Alt+Q"
        };
        assert_eq!(Shortcut::Fetch.label(&keys), expected);
    }

    #[test]
    fn an_override_on_the_key_of_another_action_is_refused() {
        let chord = Shortcut::PullFastForward.default_chord(Modifiers::CTRL);
        let refused = ReposKeys::with_overrides(
            &[KeyOverride {
                action: "fetch".to_owned(),
                chords: vec![chord],
            }],
            false,
        )
        .unwrap_err();
        assert_eq!(refused.place, 0);
        assert!(refused.reason.contains("pull"), "{}", refused.reason);
    }

    #[test]
    fn an_unknown_action_is_refused() {
        let refused = ReposKeys::with_overrides(
            &[KeyOverride {
                action: "teleport".to_owned(),
                chords: Vec::new(),
            }],
            false,
        )
        .unwrap_err();
        assert!(refused.reason.contains("teleport"));
    }

    fn page(key: PageKey) -> Option<Message> {
        Some(Message::Page(PageMessage::Key(key)))
    }

    #[test]
    fn the_arrows_move_and_shift_extends() {
        let keys = ReposKeys::defaults_for(false);
        let press = |held| {
            let down = Key::Named(Named::ArrowDown);
            repos_key(&keys, KeyMode::List, &down, held, None)
        };
        assert_eq!(press(Modifiers::empty()), page(PageKey::Move(Step::Down)));
        assert_eq!(press(Modifiers::SHIFT), page(PageKey::Extend(Step::Down)));
    }

    #[test]
    fn the_keys_open_and_walk_the_menu() {
        let keys = ReposKeys::defaults_for(false);
        let press =
            |key: Named, mode| repos_key(&keys, mode, &Key::Named(key), Modifiers::empty(), None);
        let menu_key = Some(AppKey::ContextMenu);
        let f10 = |mode, app_key| {
            repos_key(
                &keys,
                mode,
                &Key::Named(Named::F10),
                Modifiers::SHIFT,
                app_key,
            )
        };
        assert_eq!(f10(KeyMode::List, menu_key), page(PageKey::Menu));
        assert_eq!(f10(KeyMode::List, None), None);
        assert_eq!(f10(KeyMode::Field, menu_key), None);
        assert_eq!(f10(KeyMode::Menu, menu_key), page(PageKey::Menu));
        let up = page(PageKey::Move(Step::Up));
        assert_eq!(press(Named::ArrowUp, KeyMode::Menu), up);
        assert_eq!(press(Named::Enter, KeyMode::Menu), page(PageKey::Enter));
        assert_eq!(press(Named::Space, KeyMode::Menu), page(PageKey::Space));
        assert_eq!(press(Named::Delete, KeyMode::Menu), None);
    }

    #[test]
    fn the_filter_takes_the_letters() {
        let keys = ReposKeys::defaults_for(false);
        let press = |mode| {
            let space = Key::Named(Named::Space);
            repos_key(&keys, mode, &space, Modifiers::empty(), None)
        };
        assert_eq!(press(KeyMode::Field), None);
        assert_eq!(press(KeyMode::List), page(PageKey::Space));
    }
}
