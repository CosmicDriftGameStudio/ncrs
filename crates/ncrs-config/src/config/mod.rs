//! The config file: the shared shape of everything the user can set.
//!
//! Later subsystems (keymap, theme, language) add their sections as optional
//! fields on `Config`, so a file written for today's version keeps loading.
//! `version` is there for migration. Unknown fields are rejected rather than
//! ignored: a misspelt key would otherwise silently do nothing.
//!
//! A missing file is not an error, the defaults apply. A broken file is: the
//! whole config falls back to the defaults (no partial merge, which would
//! leave a half-applied setup nobody can reason about) and the caller reports
//! the error.

use std::ffi::OsString;
use std::fmt;
use std::io::Read as _;
use std::num::{NonZeroI64, NonZeroU32, NonZeroUsize};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub use ncrs_fs::{
    forbid_user_machine_in_tests, is_separator, parse_extensions, replace_file_atomically,
    OpenPrograms, OpenRule, OpenWith, ProgramLine, ProgramLineProblem,
};
use ncrs_index::{iban_is_valid, CustomKind, KindCatalog, KindSkip};
use ncrs_intake::LocationMode;
pub use ncrs_intake::LocationTransfer;
use ncrs_pipeline::Load;
use serde::de::{Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use serde_spanned::Spanned;

use crate::file_list_tags::{FileListTags, TagGroup};
use crate::git::{GitSection, GitSettings};
use crate::git_view::GitViewSettings;
use crate::keymap::{KeyAction, Keymap, TabKeys, TAB_KEY_TABLES};
use crate::palette::{
    ColorRole, Palette, PaletteFromSection as _, ThemePreset, PRESET_KEY, VSCODE_KEY,
};
use crate::panel_columns::{
    columns_from_keys, Appearance, DateFormat, FontChoice, FontSizeChoice, PanelColumns, SizeFormat,
};
use crate::panes::{PaneKey, PaneSizes};
use crate::repos::{ReposSection, ReposSettings};
use crate::space::{SpaceSection, SpaceSettings};
use crate::system_monitor::SystemSettings;
use crate::vscode_theme::VscodeTheme;
use ncrs_ai::ConsentedOrigins;
use ncrs_core::Column;
use ncrs_fs::OpenKind;
use ncrs_i18n::Language;

const FIRST_VERSION: u32 = 1;

/// The newest version this build reads. A change that would reject or
/// reinterpret what an older file says raises it and converts the older form
/// while loading, in memory; the file is never rewritten to migrate it.
pub const CURRENT_VERSION: u32 = 1;

/// A config is a few lines; anything bigger is not one, and reading it would
/// only delay the start. A VS Code theme file is held to the same limit.
pub const SIZE_LIMIT: u64 = 1024 * 1024;

/// The `[notes]` section. A missing section or key leaves the folder to the
/// app: `Notes` in the home folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotesSection {
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// The second folder the notes are copied to.
    #[serde(default)]
    pub sync_folder: Option<PathBuf>,
    /// `one_way` or `both_ways`; anything else is the default.
    #[serde(default)]
    pub sync_direction: Option<String>,
    /// `after_save`, `at_start` or `every_<minutes>`.
    #[serde(default)]
    pub sync_when: Option<String>,
    #[serde(default)]
    pub lock_minutes: Option<u32>,
    #[serde(default)]
    pub encrypt_all: Option<bool>,
    /// Does nothing any more; read so that a file that still has it loads.
    #[serde(default)]
    pub hermes: Option<bool>,
}

impl NotesSection {
    /// The settings with the defaults where the file says nothing or something unknown.
    pub fn settings(&self) -> ncrs_core::notes_sync::NotesSettings {
        use ncrs_core::notes_sync::{NotesSettings, NotesSyncDirection, NotesSyncWhen};
        let default = NotesSettings::default();
        NotesSettings {
            sync_folder: self.sync_folder.clone(),
            direction: self
                .sync_direction
                .as_deref()
                .and_then(NotesSyncDirection::from_key)
                .unwrap_or(default.direction),
            when: self
                .sync_when
                .as_deref()
                .and_then(NotesSyncWhen::from_key)
                .unwrap_or(default.when),
            lock_minutes: self.lock_minutes.unwrap_or(default.lock_minutes),
            encrypt_all: self.encrypt_all.unwrap_or(false),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub version: Version,
    /// The `lang` entry as written; `load` checks it into `lang`.
    #[serde(default, rename = "lang")]
    pub lang_entry: Option<Spanned<String>>,
    /// The language the session starts in; F9 switches it for the session
    /// only, nothing is written back.
    #[serde(skip)]
    pub lang: Option<Language>,
    /// Set when `lang` names no known language; English is used then.
    #[serde(skip)]
    pub language_warning: Option<LanguageWarning>,
    /// The `check_for_updates` switch; `None` leaves it to how this copy was
    /// installed.
    #[serde(default)]
    pub check_for_updates: Option<bool>,
    /// The `favourites_bar` switch; `None` shows the bar.
    #[serde(default)]
    pub favourites_bar: Option<bool>,
    /// The `filing_explanation_hidden` switch: the user closed the explanation box of the
    /// filing plan; `None` shows it.
    #[serde(default)]
    pub filing_explanation_hidden: Option<bool>,
    /// The `[hermes]` switch as written; `load` leaves `filing.ai` off for it.
    #[serde(default)]
    pub hermes: HermesSection,
    #[serde(default)]
    pub open: OpenPrograms,
    /// The `[notes]` section: where the notes tab keeps its files.
    #[serde(default)]
    pub notes: NotesSection,
    /// The `[mail]` section as written; `load` checks it into `mail_accounts`.
    #[serde(default, rename = "mail")]
    pub mail_section: MailSection,
    /// The mail accounts, in the order of the file.
    #[serde(skip)]
    pub mail_accounts: Vec<MailAccount>,
    /// The `[keys]` section as written; `load` turns it into `keymap`.
    #[serde(default)]
    pub keys: KeySection,
    /// The keys in effect: the built-in ones with `keys` applied.
    #[serde(skip)]
    pub keymap: Arc<Keymap>,
    /// The `[keys.git]` table, read for its keys; the Git tab says which names are actions.
    #[serde(skip)]
    pub git_keys: TabKeys,
    /// The `[keys.repos]` table, read for its keys; the repos tab says which names are actions.
    #[serde(skip)]
    pub repos_keys: TabKeys,
    /// The `[repos]` section as written; `load` checks it into `repos`.
    #[serde(default, rename = "repos")]
    pub repos_section: ReposSection,
    /// Where the repo manager looks and how its bulk actions run.
    #[serde(skip)]
    pub repos: ReposSettings,
    /// The `[keys.space]` table, read for its keys; the Platz tab says which names are actions.
    #[serde(skip)]
    pub space_keys: TabKeys,
    /// The `[keys.mail]` table, read for its keys; the mail tab says which names are actions.
    #[serde(skip)]
    pub mail_keys: TabKeys,
    /// The `[space]` section as written; `load` checks it into `space`.
    #[serde(default, rename = "space")]
    pub space_section: SpaceSection,
    /// What "Platz schaffen" treats as safe and what it leaves alone.
    #[serde(skip)]
    pub space: SpaceSettings,
    /// The `[theme]` section as written; `load` turns it into `palette`.
    #[serde(default)]
    pub theme: ThemeSection,
    /// The colors in effect: the built-in ones with `theme` applied.
    #[serde(skip)]
    pub palette: Palette,
    /// Where each color role of `palette` comes from.
    #[serde(skip)]
    pub role_origins: crate::palette::RoleOrigins,
    /// Set when the palette is legal but hard to read. It does not stop the
    /// palette from being used.
    #[serde(skip)]
    pub contrast_warning: Option<ContrastWarning>,
    /// Set when the VS Code theme named in `[theme]` could not be used in
    /// full. The preset and the roles still apply.
    #[serde(skip)]
    pub vscode_warning: Option<VscodeWarning>,
    /// The `[modules]` sections as written; `load` turns `filing` into the
    /// field of the same name below.
    #[serde(default)]
    pub modules: ModulesSection,
    /// The filing module as `load` checked it: text rules only, the folders
    /// may not exist.
    #[serde(skip)]
    pub filing: Filing,
    /// The `[[servers]]` entries as written; `load` checks them into `servers`.
    #[serde(default, rename = "servers")]
    pub server_sections: Vec<ServerSection>,
    /// The saved SFTP servers, in the order of the file.
    #[serde(skip)]
    pub servers: Vec<ServerEntry>,
    /// The `[file_list_tags]` section as written; `load` checks it into
    /// `file_list_tags`.
    #[serde(default, rename = "file_list_tags")]
    pub file_list_tags_section: FileListTagsSection,
    /// The tags the file panels show after a name.
    #[serde(skip)]
    pub file_list_tags: FileListTags,
    #[serde(default)]
    pub system: SystemSettings,
    /// The `[columns]` section as written; `load` checks it into `columns`.
    #[serde(default, rename = "columns")]
    pub columns_section: ColumnsSection,
    /// The columns the file panels show and how they write dates and sizes.
    #[serde(skip)]
    pub columns: PanelColumns,
    /// The `[git]` section as written; `load` checks it into `git`.
    #[serde(default, rename = "git")]
    pub git_section: GitSection,
    /// How the Git tab pulls and fetches.
    #[serde(skip)]
    pub git: GitSettings,
    /// The `[git_view]` section as written; `load` checks it into `git_view`.
    #[serde(default, rename = "git_view")]
    pub git_view_section: GitViewSection,
    /// What the Git tab remembers.
    #[serde(skip)]
    pub git_view: GitViewSettings,
    /// The `[panes]` section as written; `load` checks it into `panes`.
    #[serde(default, rename = "panes")]
    pub panes_section: PanesSection,
    /// What the user dragged the panes to.
    #[serde(skip)]
    pub panes: PaneSizes,
    /// The `[appearance]` section as written; `load` checks it into `appearance`.
    #[serde(default, rename = "appearance")]
    pub appearance_section: AppearanceSection,
    /// The font of the window.
    #[serde(skip)]
    pub appearance: Appearance,
    /// The `[[kinds]]` entries as written; `load` checks them into `kinds`.
    #[serde(default, rename = "kinds")]
    pub kind_sections: Vec<KindSection>,
    /// The document kinds in effect: the built-in ones with `kind_sections`
    /// applied.
    #[serde(skip)]
    pub kinds: Arc<KindCatalog>,
    /// What `load` left out of `kind_sections`, if anything.
    #[serde(skip)]
    pub kind_warning: Option<KindWarning>,
}

/// The `version` key: a missing one is the first version. Anything outside
/// `FIRST_VERSION..=CURRENT_VERSION` is refused, so a file from a newer ncrs
/// is not half understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version(u32);

impl Default for Version {
    fn default() -> Self {
        Self(FIRST_VERSION)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let number = u32::deserialize(deserializer)?;
        if number < FIRST_VERSION {
            Err(D::Error::custom(format!(
                "version {number} does not exist, the first version is {FIRST_VERSION}"
            )))
        } else if number > CURRENT_VERSION {
            Err(D::Error::custom(format!(
                "config.toml is version {number}, written by a newer ncrs; this ncrs reads up to version {CURRENT_VERSION}"
            )))
        } else {
            Ok(Self(number))
        }
    }
}

struct FilingError {
    span: Range<usize>,
    reason: String,
}

mod error;
mod git_writes;
pub mod instance_lock;
mod loading;
mod mail;
mod mail_provider;
mod mail_sorting;
mod mail_writes;
mod paths;
mod repos_writes;
mod resolving;
mod sections;
mod setting_writes;
mod sorting;
mod sorting_writes;
mod space_writes;
mod write_support;
mod writing;

pub use self::error::ConfigError;
pub use self::git_writes::{git_settings, write_git};
#[cfg(any(test, feature = "test-support"))]
pub use self::loading::from_text;
use self::loading::*;
pub use self::loading::{load, read_source};
pub use self::mail::{
    derive_mail_account_id, with_images_allowed, write_images_allowed, MailAccount,
    MailAccountSection, MailKind, MailSection, MailSecurity, MailServer, MailServerSection,
    MailSince,
};
pub use self::mail_provider::{domain_of, MailProvider, PasswordName};
pub use self::mail_sorting::{
    pause_unknown_accounts, resolve_mail_sources, MailSourceEntry, MailSourceSetting,
};
pub use self::mail_writes::{with_mail_accounts, write_mail_accounts};
use self::paths::*;
pub use self::paths::{
    data_dir_override, default_global_ssh_known_hosts_path, default_index_path,
    default_journal_path, default_known_hosts_path, default_path, default_ssh_known_hosts_path,
    default_state_path, default_view_copies_dir, portable_data_dir, portable_data_dir_of,
    use_data_dir,
};
pub use self::repos_writes::{repos_settings, write_repos};
use self::resolving::*;
pub use self::resolving::{check_ai_endpoint, AiEndpointProblem};
pub use self::sections::{
    merge_saved_server, AiProviderName, AiSection, AiSetting, AppearanceSection, ColumnsSection,
    ContrastWarning, FileListTagsSection, Filing, FilingLocation, FilingSection, GitViewSection,
    HermesSection, KeyEntry, KeySection, KindSection, KindWarning, LanguageWarning, LoadValue,
    LocationEntry, LocationModeName, ModulesSection, PaneEntry, PanesSection, ServerEntry,
    ServerSection, ThemeEntry, ThemeSection, TransferName, VscodeWarning,
};
pub use self::setting_writes::{
    remove_vscode_theme, write_ai_provider, write_appearance, write_check_for_updates, write_color,
    write_colors_cleared, write_columns, write_favourites_bar, write_file_list_tags,
    write_filing_explanation_hidden, write_filing_load, write_git_view, write_hermes_enabled,
    write_keys, write_language, write_notes_settings, write_open_rules, write_own_details,
    write_panes, write_program, write_system_settings, write_theme_preset, AiProviderChoice,
    KeyChange, OwnDetail,
};
use self::sorting::*;
pub use self::sorting::{
    resolve_sorting, same_folder, PauseReason, Sorting, SourceEntry, SourceSetting, TargetEntry,
    TargetSetting, IMAGE_EXCLUDE,
};
pub use self::sorting_writes::{
    add_sort_target, add_sort_target_with_home, remove_mail_source, remove_mail_source_with_home,
    remove_sort_source, remove_sort_source_with_home, remove_sort_target,
    remove_sort_target_with_home, upsert_mail_source, upsert_mail_source_with_home,
    upsert_sort_source, upsert_sort_source_with_home, upsert_sort_target,
    upsert_sort_target_with_home, BACKUP_SUFFIX,
};
pub use self::space_writes::{space_settings, write_space};
use self::write_support::*;
use self::writing::*;
pub use self::writing::{
    check_filing_rules, check_vscode_theme_writable, write_read_folders, write_servers,
    write_vscode_theme, FilingRuleViolation, FilingWriteError,
};

impl Config {
    /// The preset `[theme]` names; the built-in look without one.
    pub fn theme_preset(&self) -> ThemePreset {
        self.theme_text(PRESET_KEY)
            .and_then(ThemePreset::from_name)
            .unwrap_or(ThemePreset::DEFAULT)
    }

    /// The VS Code theme file `[theme]` names, as written.
    pub fn vscode_theme_path(&self) -> Option<&str> {
        self.theme_text(VSCODE_KEY)
    }

    fn theme_text(&self, key: &str) -> Option<&str> {
        self.theme
            .entries
            .iter()
            .find(|entry| entry.key.get_ref() == key)
            .map(|entry| entry.value.get_ref().as_str())
    }
}

#[cfg(test)]
mod tests;
