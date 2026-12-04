//! What the search takes from the app: data it reads, never state it changes.

use std::rc::Rc;
use std::sync::Arc;

use iced::keyboard::{key::Physical, Key, Modifiers};
use iced::Size;
use ncrs_i18n::Language;
pub use ncrs_index::SearchIndex;
use ncrs_ui_kit::palette::Palette;

use crate::message::SearchMessage;

/// What `update` reads from the app.
pub struct Ctx {
    pub window_size: Size,
    /// Height of the favourites bar above the panels, 0 while it is hidden.
    pub favourites_bar_height: f32,
    /// The panel the search stands in for shows a server, which the search
    /// cannot walk.
    pub side_is_remote: bool,
    /// The search is up and its panel is the active one.
    pub has_keys: bool,
    /// `None` while the filing has no index to ask.
    pub index: Option<Arc<dyn SearchIndex>>,
    /// What `~` in the folder field stands for.
    pub home: std::path::PathBuf,
}

impl std::fmt::Debug for Ctx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx")
            .field("window_size", &self.window_size)
            .field("favourites_bar_height", &self.favourites_bar_height)
            .field("side_is_remote", &self.side_is_remote)
            .field("has_keys", &self.has_keys)
            .field("has_index", &self.index.is_some())
            .finish()
    }
}

/// The keys of the three toggles as the keymap spells them, for the tooltips.
/// `None` for a toggle without a key.
#[derive(Debug, Clone, Default)]
pub struct ToggleShortcuts {
    pub case: Option<String>,
    pub whole_word: Option<String>,
    pub regex: Option<String>,
    pub more_filters: Option<String>,
    /// The key that jumps from the fields to the buttons of an empty result.
    pub next_field: Option<String>,
}

/// A mail account that cannot be read right now, so the mail search leaves it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedMailbox {
    pub account: String,
    /// The password is what is wrong, as opposed to the server or the sign-in.
    pub password_rejected: bool,
}

/// The first read of a mail account that is still running: how far it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailReading {
    pub account: String,
    pub done: usize,
    pub of: usize,
}

/// Resolves a key press to the toggle it is bound to, if any.
pub type TogglePress<'a> = Rc<dyn Fn(Key, Physical, Modifiers) -> Option<SearchMessage> + 'a>;

/// What `view` reads from the app.
pub struct ViewCtx<'a> {
    pub lang: Language,
    pub palette: &'a Palette,
    /// The home folder, so a folder in it reads as `~/…`.
    pub home: &'a std::path::Path,
    /// The panel of the search is the active one.
    pub is_active: bool,
    /// The panel the search stands in for shows a server: its folder is shown,
    /// not edited.
    pub side_is_remote: bool,
    /// How the changed column writes a date, as in the panels.
    pub date_format: ncrs_core::DateFormat,
    pub shortcuts: ToggleShortcuts,
    /// The toggle a press is bound to, so the fields claim it before they
    /// type its character.
    pub toggle_for_press: TogglePress<'a>,
    /// The account whose first read is running, if any.
    pub mail_reading: Option<MailReading>,
    /// The accounts the mail search cannot read.
    pub mail_blocked: Vec<BlockedMailbox>,
}

impl std::fmt::Debug for ViewCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewCtx")
            .field("lang", &self.lang)
            .field("is_active", &self.is_active)
            .field("shortcuts", &self.shortcuts)
            .finish_non_exhaustive()
    }
}
