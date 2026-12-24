use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ncrs_config::config::MailAccount;
use ncrs_config::file_list_tags::FileListTags;
use ncrs_core::PanelSide;
use ncrs_filing::sorting::MailServer;
use ncrs_i18n::Language;
use ncrs_index::Kinds;
use std::sync::Arc;

use crate::view::ViewCtx;

/// The trash the app deletes into, so what an answer removes can be got back.
#[derive(Clone)]
pub struct Bin(pub Arc<dyn ncrs_fs::Trash>);

ncrs_ui_kit::opaque_debug!(Bin);

/// A folder of a mail account the rule form offers for "move the mail to".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFolderChoice {
    pub account: String,
    /// What the index calls the folder; this is what a rule stores.
    pub folder: String,
    /// The name to show.
    pub label: String,
}

/// What `update` reads from the app.
#[derive(Clone)]
pub struct Ctx<'a> {
    pub lang: Language,
    pub kinds: &'a Kinds,
    pub file_list_tags: &'a FileListTags,
    /// The question whether to remove the index and begin again is up.
    pub start_over_dialog_open: bool,
    /// The module is being built again.
    pub hermes_is_restarting: bool,
    pub search_open: bool,
    pub jobs_busy: bool,
    /// The watched sources may be filed from: a locked trial holds the
    /// background filing back without a word.
    pub watching_allowed: bool,
    pub trash: Bin,
    /// The source folder of the "Ablegen" tab while it plans or files.
    pub filing_tab_source: Option<&'a Path>,
    pub config_path: Option<&'a Path>,
    /// The `[[mail.account]]` entries the dialogs of mail sources offer.
    pub mail_accounts: &'a [MailAccount],
    /// The live connection the filing of mail fetches attachments and moves
    /// mails through; without one nothing of mail is filed by itself.
    pub mail_server: Option<Arc<dyn MailServer + Send + Sync>>,
    /// What a leading `~` in a path stands for.
    pub home: &'a Path,
    /// The key that opens the status page, worded for a notice.
    pub filing_status_shortcut: Option<String>,
    pub active_panel_path: &'a Path,
    pub other_panel_path: &'a Path,
    /// The wall clock the status page measures the time of a worker by.
    pub now: SystemTime,
    /// The left and the right panel, in this order.
    pub panels: [PanelFacts<'a>; 2],
    /// The row under the cursor of the active panel, not the `..` row, and
    /// whether it is a folder: what the Hermes file commands act on.
    pub cursor_row: Option<(&'a Path, bool)>,
    /// A dialog or menu lies over the panels, so the panel keys are not theirs.
    pub overlay_open: bool,
    /// The files the F5/F6/F8 commands would act on; filled only for "process
    /// again".
    pub action_sources: Vec<PathBuf>,
    /// The folders of the mail accounts, for the rule form that moves mail.
    pub mail_folders: Vec<MailFolderChoice>,
    /// What the pages are drawn with: `update` builds the same rows as the view.
    pub view: ViewCtx<'a>,
}

impl std::fmt::Debug for Ctx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx")
            .field("lang", &self.lang)
            .field("mail_server", &self.mail_server.is_some())
            .finish_non_exhaustive()
    }
}

impl<'a> Ctx<'a> {
    pub fn panel(&self, side: PanelSide) -> Option<&PanelFacts<'a>> {
        self.panels.iter().find(|panel| panel.side == side)
    }
}

/// What the column of Hermes reads of a panel.
#[derive(Debug, Clone)]
pub struct PanelFacts<'a> {
    pub side: PanelSide,
    pub directory: &'a Path,
    pub request_id: u64,
    /// The panel is not loading and shows a real directory.
    pub readable: bool,
    /// The rows in view.
    pub visible: Vec<VisibleEntry<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct VisibleEntry<'a> {
    pub path: &'a Path,
    pub is_dir: bool,
    pub is_parent: bool,
}
