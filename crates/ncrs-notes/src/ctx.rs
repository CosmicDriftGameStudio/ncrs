//! What the notes tab takes from the app: data it reads, never state it changes.

use std::path::Path;

use ncrs_i18n::Language;
use ncrs_ui_kit::palette::Palette;

use crate::panes::SavedPanes;

/// What `update` reads from the app.
#[derive(Debug, Clone, Copy)]
pub struct Ctx {
    pub lang: Language,
    /// The window, for the widths of the list and the preview.
    pub window_width: f32,
    /// The sizes the user dragged the panes to.
    pub panes: SavedPanes,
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
    pub home: &'a Path,
    pub date_format: ncrs_ui_kit::format::DateFormat,
    /// The window, for the size of the questions over the tab.
    pub window: iced::Size,
    pub panes: SavedPanes,
}
