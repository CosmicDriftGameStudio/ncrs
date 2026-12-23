//! The keys of the Git actions once `[keys.git]` is applied. The app builds
//! them from the config and hands them to the tab; the key handler, the menus
//! and the tooltips read them.

use ncrs_config::keymap::{ChordTableError, ShortcutKeys};

pub use ncrs_config::keymap::chord_label;
pub use ncrs_config::keymap::{Chord, KeyOverride};

use crate::shortcuts::Shortcut;

/// Why `[keys.git]` cannot be applied: the place of the line in the
/// overrides, and what is wrong with it.
pub type GitKeysError = ChordTableError;

/// The keys of every Git action, the first one of an action is the one shown.
pub type GitKeys = ShortcutKeys<Shortcut>;
