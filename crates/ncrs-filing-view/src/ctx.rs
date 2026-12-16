//! What the filing tab takes from the app: data it reads, never state it changes.

use std::path::Path;

use iced::Size;
use ncrs_filing::sorting::SortingAccess;
use ncrs_i18n::Language;

use crate::mail::Server;
use ncrs_ui_kit::palette::Palette;

/// What `update` reads from the app.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub lang: Language,
    /// `None` while the index is not open; then nothing is planned.
    pub access: Option<SortingAccess>,
    /// The live mail connection; `None` while there is none.
    pub mail_server: Option<Server>,
    /// `(id, name)` of the mail accounts.
    pub mail_accounts: Vec<(String, String)>,
    /// The user hid the explanation box of the plan.
    pub explanation_hidden: bool,
    /// The width of the window and the width the user dragged the left half to.
    pub window_width: f32,
    pub saved_left: Option<u16>,
}

/// What `view` reads from the app.
#[derive(Debug, Clone, Copy)]
pub struct ViewCtx<'a> {
    pub lang: Language,
    pub palette: &'a Palette,
    pub window: Size,
    /// Paths below it are shown with `~`.
    pub home: &'a Path,
    /// The explanation box of the plan is hidden; its link in the head brings it back.
    pub explanation_hidden: bool,
    /// The width the user dragged the left half to.
    pub saved_left: Option<u16>,
}
