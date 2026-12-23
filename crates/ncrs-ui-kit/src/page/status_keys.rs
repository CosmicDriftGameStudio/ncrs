//! The keys the status bar of a page names while something lies over its list: they mean the same
//! on every page.

use ncrs_i18n::{Language, Msg};

use crate::page::keys::KeyMode;
use crate::splitter::Axis;

/// A key and what it does.
pub type KeyHint = (String, Msg);

/// The keys of the filter, a dialog, the menu or the bar that has them; none while the list has them.
pub fn keys_over_the_list(
    mode: KeyMode,
    bar: Option<Axis>,
    lang: Language,
) -> Option<Vec<KeyHint>> {
    let choose = ("\u{2191}\u{2193}", Msg::SpaceKeyChoose);
    let home = lang.text(Msg::PageKeyNameHome);
    let hints = match (mode, bar) {
        (KeyMode::Field, _) => vec![
            choose,
            ("\u{21b5}", Msg::SettingsKeyHandleBack),
            ("Esc", Msg::SpaceKeyBack),
        ],
        (KeyMode::Text, _) => vec![("Esc", Msg::SpaceKeyCancel)],
        (KeyMode::Menu, _) => vec![
            choose,
            (home, Msg::PageKeyFirst),
            (lang.text(Msg::PageKeyNameEnd), Msg::PageKeyLast),
            ("\u{21b5}", Msg::PageKeyRun),
            ("Esc", Msg::SplitterEscapeCloses),
        ],
        (KeyMode::Question, _) => vec![
            ("Tab", Msg::SpaceKeyNextButton),
            ("\u{21b5}", Msg::SpaceKeyFocusedButton),
            ("Esc", Msg::SpaceKeyCancel),
        ],
        (KeyMode::List, Some(axis)) => {
            let (arrows, coarse, moves, resets) = match axis {
                Axis::Columns => (
                    "\u{2190}\u{2192}",
                    "\u{21e7}\u{2190}\u{2192}",
                    Msg::SettingsKeyHandleWidth,
                    Msg::SettingsKeyHandleReset,
                ),
                Axis::Rows => (
                    "\u{2191}\u{2193}",
                    "\u{21e7}\u{2191}\u{2193}",
                    Msg::SplitterKeyHeight,
                    Msg::SplitterKeyDefaultHeight,
                ),
            };
            vec![
                (arrows, moves),
                (coarse, Msg::SettingsKeyHandleCoarse),
                (home, resets),
                ("Tab", Msg::SpaceKeyNextArea),
                ("Esc", Msg::SettingsKeyHandleBack),
            ]
        }
        (KeyMode::List, None) => return None,
    };
    let owned = hints.into_iter().map(|(key, does)| (key.to_owned(), does));
    Some(owned.collect())
}
