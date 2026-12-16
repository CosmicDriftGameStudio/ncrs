use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::keymap::Keymap;
use ncrs_i18n::Language;

use ncrs_ai::Secret;
use ncrs_mail::{FolderName, MailError, MailSecrets};

use crate::accounts::{CheckJob, OutlookJob, OutlookTokens};
use crate::ai_model::{DownloadError as AiDownloadError, DownloadJob};
use crate::ai_server::{AiCheckJob, AiCheckResult};
use crate::key_bindings::GitShortcut;
use crate::ocr_models::DownloadError as OcrDownloadError;
use crate::open_vsx::{ExtensionId, FetchError, FetchedExtension};
use crate::theme_fetch::{Installed, Pick};

/// What `update` reads from the app.
#[derive(Debug)]
pub struct Ctx<'a> {
    pub lang: Language,
    pub keymap: &'a Arc<Keymap>,
    pub config_path: Option<&'a Path>,
    pub home: &'a Path,
    pub sandbox_active: bool,
    /// A page of Hermes or a dialog is up that nothing opens over.
    pub blocking_overlay_open: bool,
    /// Same, apart from the pages of Hermes, over which the settings and the
    /// model cards open.
    pub dialog_open: bool,
    pub ocr_models_dir: Option<PathBuf>,
    pub ai_models_dir: Option<PathBuf>,
    pub file_list_tags: &'a FileListTags,
    pub hermes_on: bool,
    /// The log of what the own server used, next to the index; none while
    /// there is no index.
    pub usage_log: Option<PathBuf>,
    /// The Git actions with their keys, for the shortcuts dialog to list.
    pub git_shortcuts: Vec<GitShortcut>,
    /// Where the passwords and sign-ins of the mailboxes are kept.
    pub mail_secrets: Arc<dyn MailSecrets>,
    pub services: Services,
    pub window_width: f32,
    /// The saved width of the list of pages.
    pub nav_width: Option<u16>,
}

/// The downloads, which the tests of the app replace by fakes.
#[derive(Debug, Clone, Copy)]
pub struct Services {
    pub fetch_extension: fn(&ExtensionId) -> Result<FetchedExtension, FetchError>,
    pub install_theme: fn(&Pick, &Path) -> Result<Box<Installed>, FetchError>,
    pub download_ocr_models: fn(&Path, &AtomicU64) -> Result<(), OcrDownloadError>,
    pub download_ai_model: fn(&DownloadJob) -> Result<(), AiDownloadError>,
    /// "Test connection" of the own server.
    pub check_ai_server: fn(&AiCheckJob) -> AiCheckResult,
    /// Keeps the API key of the own server: the endpoint, whether the App
    /// Store build runs, the key.
    pub store_ai_key: fn(&str, bool, &Secret) -> Result<(), String>,
    /// "Check connection" of a mailbox: the folders the server lists.
    pub check_mail: fn(&CheckJob) -> Result<Vec<FolderName>, MailError>,
    /// The sign-in of Outlook in the browser.
    pub sign_in_outlook: fn(&OutlookJob) -> Result<OutlookTokens, MailError>,
    /// Opens an address in the browser.
    pub open_link: fn(&str) -> Result<(), String>,
}
