//! What the mail tab takes from the app: data it reads, never state it changes.

use std::sync::Arc;
use std::time::SystemTime;

use iced::Size;
use ncrs_config::keymap::Keymap;
use ncrs_i18n::Language;
use ncrs_intake::MailSortSource;
use ncrs_ui_kit::palette::Palette;

use crate::shortcuts::MailKeys;
use crate::source::{MailSource, SourceError};

/// What `update` reads from the app.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub lang: Language,
    /// The keys of the actions, `[keys.mail]` applied: the menu of a row names them.
    pub keys: Arc<MailKeys>,
    /// The mail backend; the tab calls it off the interface thread.
    pub source: Arc<dyn MailSource>,
    pub window: Size,
    pub now: SystemTime,
    /// How far back the index reads mail.
    pub since: SystemTime,
    /// The folders that are set up as sources for filing and not paused.
    pub plan_sources: Vec<MailSortSource>,
    /// The filing, to read which rules would move a mail; `None` while it is not set up.
    pub filing_access: Option<ncrs_filing::sorting::SortingAccess>,
    /// The folder F5 saves attachments into: the folder of the other file panel. `None` when no
    /// panel can take them.
    pub save_folder: Option<std::path::PathBuf>,
    /// Senders that may load remote images without asking (`[mail] images_always`).
    pub images_always: Vec<String>,
    /// Written `~` in the paths the tab shows.
    pub home: std::path::PathBuf,
    /// The targets of the filing, for "Ziel wählen…".
    pub filing_targets: Vec<FilingTarget>,
    /// What the background sync said went wrong, as the app keeps it while no tab is open: the
    /// tab shows these at the account.
    pub sync_failures: Vec<(String, SourceError)>,
    /// The user hid the explanation box of the filing plan.
    pub explanation_hidden: bool,
}

/// A place the filing puts files into, as the question "Ziel wählen…" lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingTarget {
    pub id: ncrs_index::TargetId,
    pub name: String,
    pub path: std::path::PathBuf,
    /// The folder of the mail account the rules of this target move the mail to, when they do.
    pub mail_folder: Option<String>,
}

impl Ctx {
    pub fn new(lang: Language, source: Arc<dyn MailSource>) -> Self {
        Self {
            lang,
            keys: Arc::new(MailKeys::default()),
            source,
            window: Size::new(1740.0, 1130.0),
            now: SystemTime::UNIX_EPOCH,
            since: SystemTime::UNIX_EPOCH,
            plan_sources: Vec::new(),
            filing_access: None,
            save_folder: None,
            images_always: Vec::new(),
            home: ncrs_fs::home_dir(),
            filing_targets: Vec::new(),
            sync_failures: Vec::new(),
            explanation_hidden: false,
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
    /// The width of the panel with the list, as the bar between the panels leaves it.
    pub list_width: f32,
    /// The width of the panel beside it: the mail under the cursor, or the plan.
    pub other_width: f32,
    /// The keys of the actions, `[keys.mail]` applied.
    pub keys: &'a MailKeys,
    /// The keys of the app: the filter names the one of the search, which finds older mails too.
    pub keymap: &'a Keymap,
    pub now: SystemTime,
    pub since: SystemTime,
    /// The used share of the drive, once it is past the warn level.
    pub disk_warning: Option<u8>,
    /// The key that opens the Platz tab, resolved; empty when it has none.
    pub space_key: &'a str,
    /// Written `~` in the paths the tab shows.
    pub home: &'a std::path::Path,
    /// As `Ctx::plan_sources`.
    pub plan_sources: &'a [ncrs_config::config::MailSourceSetting],
    /// The targets of the filing in the order of their numbers (Z1, Z2, …), paused ones included.
    pub targets: &'a [ncrs_config::config::TargetSetting],
    /// The panel with the list is the active one; the cursor of the other is only outlined.
    pub panel_active: bool,
    /// The explanation box of the filing plan is hidden; its link in the head brings it back.
    pub explanation_hidden: bool,
}
