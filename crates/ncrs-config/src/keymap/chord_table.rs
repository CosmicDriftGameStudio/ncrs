//! The keys of the actions of one tab (`[keys.git]`, `[keys.repos]`): which
//! chords an action holds once the overrides of the file are applied. The tab
//! names its actions and ships the default chords; the rules are the same.

use std::marker::PhantomData;

use super::*;

use iced_core::keyboard::key::Named;

/// The modifiers held and the key pressed.
pub type Chord = (Modifiers, Key);

/// Opens the context menu on a Mac, which has no menu key and sends F10 only
/// with fn held.
pub fn mac_menu_chord() -> Chord {
    (Modifiers::CTRL, Key::Named(Named::Enter))
}

/// One line of `[keys.<tab>]`: the name of an action and the keys written for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyOverride {
    pub action: String,
    pub chords: Vec<Chord>,
}

/// Why `[keys.<tab>]` cannot be applied: the place of the line in the
/// overrides, and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordTableError {
    pub place: usize,
    pub reason: String,
}

/// What a tab says about its actions; [`tab_shortcuts!`](crate::tab_shortcuts)
/// writes it from one row per action.
pub trait TabShortcut: Copy + PartialEq + std::fmt::Debug + 'static {
    /// The table in the config: `[keys.<TABLE>]`.
    const TABLE: &'static str;
    /// Names earlier versions accepted: a file that still lists one loads, the line binds nothing.
    const RETIRED: &'static [&'static str];
    /// A symbol that needs Shift on some layouts (`*`, `/`) counts with or without it.
    const SYMBOLS_WITH_SHIFT: bool;
    /// Only the keys the user rebinds are checked against the keys of the app.
    const ONLY_REBOUND_CLASH: bool;
    const ALL: &'static [Self];

    /// The name of the action in `[keys.<TABLE>]`.
    fn name(self) -> &'static str;
    /// The keys it ships with, written as in the config; bare letters count here.
    fn default_keys(self) -> &'static [&'static str];
    /// The name in the command list; `None` for a movement that is not a command.
    fn text(self) -> Option<Msg>;
    /// The default key means the same to the whole app, or only counts where
    /// the app's does not: the check against the app keymap skips it.
    fn shares_an_app_key(self) -> bool;
}

/// The chords of every action of a tab once `[keys.<tab>]` is applied, the
/// first one of an action is the one shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShortcutKeys<S> {
    /// In the order of `S::ALL`.
    chords: Vec<Vec<Chord>>,
    shortcuts: PhantomData<S>,
}

impl<S: TabShortcut> Default for ShortcutKeys<S> {
    fn default() -> Self {
        Self::defaults_for(cfg!(target_os = "macos"))
    }
}

impl<S: TabShortcut> ShortcutKeys<S> {
    /// The keys the actions ship with on a Mac (`mac`) or elsewhere, whatever
    /// this binary runs on.
    pub fn defaults_for(mac: bool) -> Self {
        let chords = S::ALL.iter().map(|shortcut| {
            shortcut
                .default_keys()
                .iter()
                // A row that does not parse fails the tests of its table.
                .filter_map(|text| read_chord(text, mac).ok())
                .map(|binding| (binding.modifiers, binding.key))
                .collect()
        });
        Self {
            chords: chords.collect(),
            shortcuts: PhantomData,
        }
    }

    /// The default keys with the actions of `overrides` rebound: a named
    /// action loses its default key and gets exactly the listed ones, `[]`
    /// leaves it without a key. Two actions on one key are refused.
    pub fn with_overrides(overrides: &[KeyOverride], mac: bool) -> Result<Self, ChordTableError> {
        let mut keys = Self::defaults_for(mac);
        let mut rebound: Vec<Option<usize>> = Vec::new();
        for (place, entry) in overrides.iter().enumerate() {
            if S::RETIRED.contains(&entry.action.as_str()) {
                rebound.push(None);
                continue;
            }
            let index = S::ALL
                .iter()
                .position(|shortcut| shortcut.name() == entry.action)
                .ok_or_else(|| ChordTableError {
                    place,
                    reason: format!("unknown action {:?}", entry.action),
                })?;
            if let Some(slot) = keys.chords.get_mut(index) {
                slot.clone_from(&entry.chords);
            }
            rebound.push(Some(index));
        }
        for (place, (entry, bound)) in overrides.iter().zip(rebound).enumerate() {
            let Some(index) = bound else {
                continue;
            };
            for chord in &entry.chords {
                let holder = S::ALL
                    .iter()
                    .enumerate()
                    .find(|(other, shortcut)| *other != index && keys.holds(**shortcut, chord));
                if let Some((_, other)) = holder {
                    return Err(ChordTableError {
                        place,
                        reason: format!("already bound to {} in [keys.{}]", other.name(), S::TABLE),
                    });
                }
            }
        }
        Ok(keys)
    }

    fn holds(&self, shortcut: S, chord: &Chord) -> bool {
        self.chords(shortcut)
            .iter()
            .any(|(held, key)| *held == chord.0 && same_key(key, &chord.1))
    }

    /// The keys of one action, the one shown first.
    pub fn chords(&self, shortcut: S) -> &[Chord] {
        S::ALL
            .iter()
            .position(|known| *known == shortcut)
            .and_then(|index| self.chords.get(index))
            .map_or(&[], Vec::as_slice)
    }

    /// The action a press stands for.
    pub fn pressed(&self, key: &Key, modifiers: Modifiers) -> Option<S> {
        let find = |held: Modifiers| {
            let chord = (held, key.clone());
            S::ALL
                .iter()
                .copied()
                .find(|shortcut| self.holds(*shortcut, &chord))
        };
        find(modifiers).or_else(|| {
            let is_symbol =
                matches!(key, Key::Character(text) if text.chars().all(|c| !c.is_alphanumeric()));
            (S::SYMBOLS_WITH_SHIFT && is_symbol && modifiers == Modifiers::SHIFT)
                .then(|| find(Modifiers::empty()))
                .flatten()
        })
    }

    /// The first key of the action as this platform spells it: `⇧⌘E` on a
    /// Mac, `Ctrl+Shift+E` elsewhere; empty for an action without a key.
    pub fn label(&self, shortcut: S) -> String {
        self.chords(shortcut)
            .first()
            .map_or_else(String::new, |(held, key)| chord_label(*held, key))
    }

    /// Every action that is a command, with its text and key. The place in the
    /// list is what [`Self::command_at`] takes.
    pub fn commands(&self, lang: Language) -> Vec<(String, String)> {
        S::ALL
            .iter()
            .filter_map(|&shortcut| {
                let label = lang.text(shortcut.text()?).to_owned();
                Some((label, self.label(shortcut)))
            })
            .collect()
    }

    /// The action at `place` in [`Self::commands`].
    pub fn command_at(place: usize) -> Option<S> {
        S::ALL
            .iter()
            .copied()
            .filter(|shortcut| shortcut.text().is_some())
            .nth(place)
    }
}

/// The table of a tab's actions from one row per action: name in `[keys.<tab>]`,
/// keys, text and message. The header gives the enum, its message, the table of
/// the config and what differs between the tabs; `tab_shortcuts!` then writes
/// the enum, `commands` and `message_of_command`.
#[macro_export]
macro_rules! tab_shortcuts {
    (
        $(#[$doc:meta])*
        $name:ident -> $message:ty;
        table: $table:literal,
        retired: [$($retired:literal),*],
        symbols_with_shift: $symbols:literal,
        only_rebound_clash: $only:literal,
        shares_app_keys: [$($shared:ident),*],
        fn $text_fn:ident -> $text_type:ty;
        $(
            $(#[$row:meta])*
            $variant:ident, $action:literal, [$($key:literal),*], $text:expr, $sent:expr;
        )+
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$row])* $variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn label(self, keys: &$crate::keymap::ShortcutKeys<Self>) -> String {
                keys.label(self)
            }

            /// The name in the command list and in the menu.
            pub const fn $text_fn(self) -> $text_type {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn message(self) -> $message {
                match self {
                    $(Self::$variant => $sent),+
                }
            }
        }

        impl $crate::keymap::TabShortcut for $name {
            const TABLE: &'static str = $table;
            const RETIRED: &'static [&'static str] = &[$($retired),*];
            const SYMBOLS_WITH_SHIFT: bool = $symbols;
            const ONLY_REBOUND_CLASH: bool = $only;
            const ALL: &'static [Self] = Self::ALL;

            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $action),+
                }
            }

            fn default_keys(self) -> &'static [&'static str] {
                match self {
                    $(Self::$variant => &[$($key),*]),+
                }
            }

            fn text(self) -> Option<::ncrs_i18n::Msg> {
                self.$text_fn().into()
            }

            fn shares_an_app_key(self) -> bool {
                false $(|| matches!(self, Self::$shared))*
            }
        }

        /// Every action the command list offers while the tab is shown, with
        /// its label and key. The place in the list is what the app sends back
        /// to [`message_of_command`].
        pub fn commands(
            lang: ::ncrs_i18n::Language,
            keys: &$crate::keymap::ShortcutKeys<$name>,
        ) -> Vec<(String, String)> {
            keys.commands(lang)
        }

        /// The message of the command at `place` in [`commands`].
        pub fn message_of_command(place: usize) -> Option<$message> {
            $crate::keymap::ShortcutKeys::<$name>::command_at(place).map($name::message)
        }
    };
}

/// Letters ignore case: a press with Shift arrives as the capital.
pub fn same_key(left: &Key, right: &Key) -> bool {
    match (left, right) {
        (Key::Character(a), Key::Character(b)) => a.eq_ignore_ascii_case(b),
        _ => left == right,
    }
}

/// A chord as this platform spells it.
pub fn chord_label(held: Modifiers, key: &Key) -> String {
    let key_name = match key {
        Key::Character(character) => character.to_uppercase(),
        Key::Named(Named::Enter) => "\u{21b5}".to_owned(),
        Key::Named(Named::Backspace) => "\u{232b}".to_owned(),
        Key::Named(Named::Delete) => "Del".to_owned(),
        Key::Named(Named::ArrowLeft) => "\u{2190}".to_owned(),
        Key::Named(Named::ArrowRight) => "\u{2192}".to_owned(),
        Key::Named(Named::ArrowUp) => "\u{2191}".to_owned(),
        Key::Named(Named::ArrowDown) => "\u{2193}".to_owned(),
        Key::Named(named) => format!("{named:?}"),
        Key::Unidentified => String::new(),
    };
    let mut label = String::new();
    if cfg!(target_os = "macos") {
        for (is_held, symbol) in [
            (held.control(), '\u{2303}'),
            (held.alt(), '\u{2325}'),
            (held.shift(), '\u{21e7}'),
            (held.logo(), '\u{2318}'),
        ] {
            if is_held {
                label.push(symbol);
            }
        }
    } else {
        for (is_held, name) in [
            (held.control(), "Ctrl+"),
            (held.alt(), "Alt+"),
            (held.shift(), "Shift+"),
            (held.logo(), "Super+"),
        ] {
            if is_held {
                label.push_str(name);
            }
        }
    }
    label.push_str(&key_name);
    label
}
