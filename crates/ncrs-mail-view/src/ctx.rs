//! What the mail tab takes from the app: data it reads, never state it changes.

use std::sync::Arc;
use std::time::SystemTime;

use iced::Size;
use ncrs_i18n::Language;
use ncrs_intake::MailSortSource;
use ncrs_ui_kit::palette::Palette;

use crate::shortcuts::MailKeys;
use crate::source::MailSource;

/// What `update` reads from the app.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub lang: Language,
    /// The mail backend; the tab calls it off the interface thread.
    pub source: Arc<dyn MailSource>,
    pub window: Size,
    pub now: SystemTime,
    /// How far back the index reads mail.
    pub since: SystemTime,
    /// The folders that are set up as sources for filing and not paused.
    pub plan_sources: Vec<MailSortSource>,
    /// The folder F5 saves attachments into: the folder of the other file panel. `None` when no
    /// panel can take them.
    pub save_folder: Option<std::path::PathBuf>,
}

impl Ctx {
    pub fn new(lang: Language, source: Arc<dyn MailSource>) -> Self {
        Self {
            lang,
            source,
            window: Size::new(1740.0, 1130.0),
            now: SystemTime::UNIX_EPOCH,
            since: SystemTime::UNIX_EPOCH,
            plan_sources: Vec::new(),
            save_folder: None,
        }
    }
}

/// What `view` reads from the app.
#[derive(Debug, Clone, Copy)]
pub struct ViewCtx<'a> {
    pub lang: Language,
    pub palette: &'a Palette,
    /// The window: the tab fills it.
    pub window: Size,
    /// The keys of the actions, `[keys.mail]` applied.
    pub keys: &'a MailKeys,
    pub now: SystemTime,
    pub since: SystemTime,
    /// The used share of the drive, once it is past the warn level.
    pub disk_warning: Option<u8>,
    /// As `Ctx::plan_sources`.
    pub plan_sources: &'a [ncrs_config::config::MailSourceSetting],
}
