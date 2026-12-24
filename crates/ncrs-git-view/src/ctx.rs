//! What the Git tab takes from the app: data it reads, never state it changes.

use std::path::Path;
use std::sync::Arc;

use iced::keyboard::Modifiers;
use iced::Size;
use ncrs_config::keymap::Keymap;
use ncrs_git::PullStrategy;
use ncrs_i18n::Language;
use ncrs_ui_kit::format::DateFormat;
use ncrs_ui_kit::git_rows::CommitColumns;
use ncrs_ui_kit::palette::Palette;

use crate::git_keys::GitKeys;
use crate::panes::SavedPanes;
use crate::picker::RepoEntry;

/// The window a tab that remembers nothing is in.
const STANDARD_WINDOW_WIDTH: f32 = 1740.0;
const STANDARD_WINDOW_HEIGHT: f32 = 1130.0;

/// What `update` reads from the app.
#[derive(Debug, Clone, PartialEq)]
pub struct Ctx {
    pub lang: Language,
    /// The folded groups the app remembers for the repository that is opened,
    /// as [`crate::state::SideRow::fold_key`] spells them.
    pub folded: Vec<String>,
    /// The widths of the commit columns the app remembers.
    pub columns: CommitColumns,
    /// The sizes of the sidebar and the detail pane the user dragged to.
    pub panes: SavedPanes,
    /// The width of the window, for the bounds of the panes.
    pub window_width: f32,
    /// The height of the window, for the bounds of the panes of the changes.
    pub window_height: f32,
    /// The repositories the app knows besides the open one, for the repository picker.
    pub repositories: Vec<RepoEntry>,
    /// How the Pull button joins the fetched commits; the Pull menu picks another way for one pull.
    pub pull_default: PullStrategy,
    /// The keys held now: Shift on a press extends the selection.
    pub modifiers: Modifiers,
    /// The keys of the Git actions, `[keys.git]` applied: the row menus show them.
    pub keys: Arc<GitKeys>,
}

impl Ctx {
    /// A tab that remembers nothing: nothing folded, the standard widths.
    pub fn new(lang: Language) -> Self {
        Self {
            lang,
            folded: Vec::new(),
            columns: CommitColumns::STANDARD,
            panes: SavedPanes::NONE,
            window_width: STANDARD_WINDOW_WIDTH,
            window_height: STANDARD_WINDOW_HEIGHT,
            repositories: Vec::new(),
            pull_default: PullStrategy::FastForwardOnly,
            modifiers: Modifiers::empty(),
            keys: Arc::default(),
        }
    }
}

/// What `view` reads from the app.
#[derive(Debug, Clone, Copy)]
pub struct ViewCtx<'a> {
    /// The used share of the drive, once it is past the warn level.
    pub disk_warning: Option<u8>,
    /// The key that opens the Platz tab, resolved; empty when it has none.
    pub space_key: &'a str,
    pub lang: Language,
    pub palette: &'a Palette,
    pub date_format: DateFormat,
    /// The window: the tab fills it.
    pub window: Size,
    /// The widths of the commit columns the app remembers.
    pub columns: CommitColumns,
    /// The sizes of the sidebar and the detail pane the user dragged to.
    pub panes: SavedPanes,
    /// The home folder, to write paths with `~`; empty where it is not known.
    pub home: &'a Path,
    /// The keys of the Git actions, `[keys.git]` applied.
    pub keys: &'a GitKeys,
    /// The keymap of the app: the status line shows the key that opens the menu.
    pub keymap: &'a Keymap,
    /// The way the Pull button takes, marked in the Pull menu.
    pub pull_default: PullStrategy,
}
