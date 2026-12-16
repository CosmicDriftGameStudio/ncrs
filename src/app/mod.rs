//! Root application: state, `update` (the only place state changes) and
//! `view` (pure composition of UI components).
use std::path::{Path, PathBuf};
use std::rc::Rc;

use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, OnceLock};

use iced::futures;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::{container, mouse_area, operation, row, Column, Container, Space, Stack};
use iced::{event, mouse, window, Element, Length, Point, Size, Subscription, Task, Theme};

use crate::ai_model::{
    download_ai_model, AiModelCard, DownloadError as AiDownloadError, DownloadJob, InstallOutcome,
};
use crate::clipboard_paste::{self, FileListWriter, PastedContent};
use crate::command_line::{self, CommandLine, CommandLineAction, CommandLineCtx};
#[cfg(test)]
use crate::config::FilingWriteError;
use crate::config::ServerEntry;
use crate::config::{
    self, Config, ConfigError, ContrastWarning, Filing, KindWarning, LanguageWarning, VscodeWarning,
};
use crate::context_action_message::ContextActionMessage as _;
use crate::context_menu::ContextAction;
use crate::context_menu::{ContextMenu, HermesAction};
use crate::dialog::Prompt;
use crate::file_list_tags::{FileListTags, TagExceptions};
#[cfg(test)]
use crate::filing::Phase;
use crate::filing::{DocumentFinder, FilingMessage, FilingModule};
use crate::fs;
use crate::fs::remote::credentials::KeyringPasswords;
use crate::fs::remote::credentials::PasswordStore;
use crate::fs::remote::session::Pool;
use crate::fs::remote::{KnownHostsFiles, RemotePath, ServerId};
#[cfg(test)]
use crate::fs::CreateDirError;
use crate::hermes_column::ColumnView;
use crate::hermes_overview::OverviewFacts;
#[cfg(test)]
use crate::hermes_overview::{ModuleState, Protection};
use crate::i18n::{Language, Msg};
use crate::input_state::InputState;
use crate::jobs;
use crate::key_bindings::KeyBindings;
use crate::keymap::{self, KeyAction, KeyScope, Keymap};
use crate::keymap::{KeyActionMessage as _, KeymapMessages as _};
#[cfg(any(target_os = "macos", test))]
use crate::menu::Availability;
use crate::messages::{
    AboutMessage, AiModelMessage, ClipboardKind, CommandLineMessage, CommandPaletteMessage,
    CompareMessage, ConflictChoice, FilingStatusMessage, GitTabId, GrantMessage, HermesFileMessage,
    HermesOverviewMessage, HermesPage, HitListMessage, KeyBindingsMessage, MenuMessage, Message,
    OcrModelsMessage, OpsMessage, PanelSide, QuickOpenMessage, RemoteMessage, SavedQueriesMessage,
    SearchMessage, SettingChange, SettingsMessage, ShownTab, ThemeFetchMessage, TitleBarMessage,
    TransferKind, TrashMessage,
};
#[cfg(target_os = "macos")]
use crate::native_menu;
#[cfg(test)]
use crate::ocr_models::OcrModelsCard;
use crate::ocr_models::{download_models, DownloadError};
use crate::open_vsx::{self, ExtensionId, FetchError, FetchedExtension};
use crate::palette::{Palette, ThemePreset};
use crate::quick_open::{self, QuickOpen, QuickOpenAction, QuickOpenCtx};
use crate::saved_queries::Draft;
#[cfg(test)]
use crate::saved_queries::SavedQueries;
#[cfg(test)]
use crate::search_view::SearchField;
use crate::search_view::SearchView;
use crate::session_state::{self, PanelRecord, SessionState, WindowSize, WriteOrder};
use crate::system_dialogs::FilePick;
#[cfg(test)]
use crate::tags_page::TagsPage;
#[cfg(test)]
use crate::theme_fetch::{Fetched, Stage, ThemeFetch};
use crate::theme_fetch::{Installed, Pick};
#[cfg(test)]
use crate::transfer_dialog::TransferDialog;
use crate::transfer_dialog::TransferDialogMessage;
#[cfg(test)]
use crate::transfer_dialog::{self, Policy};
#[cfg(test)]
use crate::trash_view::TrashView;
use crate::ui::about as about_ui;
use crate::ui::ai_model as ai_model_ui;
use crate::ui::command_line as command_line_ui;
use crate::ui::context_menu as context_menu_view;
use crate::ui::delete as delete_dialog_view;
use crate::ui::filing as filing_ui;
use crate::ui::grant as grant_ui;
use crate::ui::hermes_overview as hermes_overview_ui;
use crate::ui::key_bindings as key_bindings_ui;
use crate::ui::ocr_models as ocr_models_ui;
use crate::ui::quick_open as quick_open_ui;
use crate::ui::remote as remote_ui;
use crate::ui::settings as settings_ui;
use crate::ui::theme_fetch as theme_fetch_ui;
use crate::ui::titlebar;
use crate::ui::transfer as transfer_ui;
use crate::ui::trash as trash_ui;
#[cfg(test)]
use crate::ui::volumes::FavouriteRow;
use crate::ui::volumes::{self as volumes_view, ServerRow};
use crate::ui::{conflict, dialog, fkeys, layout, panel, statusbar, theme, PanelState};
use ncrs_files::context_menu_flow::{HermesCursor, HermesFacts, MenuFacts, MenuNav, MenuOpenCtx};
#[cfg(test)]
use ncrs_files::hit_list::HitList;
use ncrs_files::hit_list_flow::HitListAsk;
use ncrs_files::keys::{ContextMenuKey, VolumeMenuKey};
use ncrs_files::load_flow::LoadStart;
use ncrs_files::open_plan::{CopyOf, OpenSource};
#[cfg(test)]
use ncrs_files::volumes::VolumeMenu;
use ncrs_files::{PanelMessage, Panels};
use ncrs_hermes_ui::SavedFilingApplies;
pub use ncrs_i18n::fill_template;
use ncrs_index::{KeyStore, KeyringKeyStore, KindSkip, Kinds, QuerySpec, SavedQueryId};
use ncrs_ops::keys::{
    Bound as OpsBound, ConflictKey, DialogKey, TransferOverlayKey, TrashBound, TrashKey,
};
use ncrs_ops::prompt_view::PromptMessages;
use ncrs_ops::PanelRows;
#[cfg(test)]
pub use ncrs_ops::RowFailure;
#[cfg(test)]
pub use ncrs_ops::Transfer;
#[cfg(test)]
use ncrs_ops::{restore_one, Restoration};
#[cfg(test)]
use ncrs_ops::{Deletion, Extracting, PendingConflict};
use ncrs_palette::command_list::{
    self, view as command_palette_ui, CommandPalette, CommandPaletteAction, CommandPaletteCtx,
    GitCommandEntry, HermesCommands, RECENT_LIMIT,
};
#[cfg(test)]
use ncrs_pipeline::Load;
#[cfg(test)]
use ncrs_search::filters::SearchFilters;
use ncrs_settings::about::AboutCard;

use ncrs_monitor::MonitorMessage;
use ncrs_palette::keys::{CommandLineBound, CommandLineKey};
use ncrs_search::{SearchKey, SearchKeyFacts};
use ncrs_settings::focus::FocusKey;
use ncrs_settings::keys::{SettingsKey, ThemeFetchKey};
#[cfg(test)]
use ncrs_settings::theme_fetch::install::download_theme;
#[cfg(test)]
use ncrs_settings::theme_file::theme_file_entry;
use ncrs_settings::Settings;
use ncrs_ui_kit::focus::release_focus;
use std::ffi::{OsStr, OsString};
use tokio::sync::mpsc;

mod bars;
mod columns;
mod compare;
mod config_reload;
mod context_menu;
mod dialogs;
mod favourites_bar;
mod files_mail;
mod filing_tab;
mod git_tab;
mod git_tabs;
mod handoff;
mod hermes;
mod hermes_pages;
mod keys;
mod mail;
mod mail_accounts;
mod mail_filing;
mod monitor;
mod notes;
mod ops;
mod palette;
mod panels;
mod panes;
mod remote;
mod repos;
mod search;
mod session;
mod settings;
mod settings_facts;
mod space;
mod startup;
mod store;
mod subscription;
mod tab_stops;
mod textless;
mod update;
mod updates;
mod view;
mod view_modals;
mod viewer;

use self::columns::column_settings_of;
use self::dialogs::*;
pub use self::keys::*;

use self::panels::*;
use self::session::*;
use self::settings::*;
pub use self::startup::*;
#[cfg(test)]
use self::subscription::receiver_stream;
#[cfg(test)]
use self::update::archive_refusal;
use self::update::refusal_for;
#[cfg(test)]
use self::update::remote_refusal;

/// The routing state, shared with the keyboard subscription.
///
/// A newtype rather than a bare `Arc<Mutex<..>>`, because a subscription's
/// identity is its hash, and `Arc` hashes through to what it points at. The
/// value inside here *changes* on every message, so hashing the `Arc` directly
/// would change the subscription's identity on every message — the exact bug
/// this type exists to avoid.
///
/// Hashing nothing makes the identity fixed for the life of the app: one cell,
/// one subscription, and it reads whatever the current value is when a key
/// arrives.
struct KeyStateCell(Mutex<PromptKeyState>);

impl std::hash::Hash for KeyStateCell {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // Deliberately content-free. See the type's own comment.
        "ncrs-key-state".hash(state);
    }
}

/// The pointer position and the Option tap, shared with the raw event
/// subscription. Like [`KeyStateCell`], hashed by nothing so the subscription
/// keeps its identity while the contents change.
#[derive(Debug, Default)]
struct InputCell(Mutex<InputState>);

impl InputCell {
    fn lock(&self) -> std::sync::MutexGuard<'_, InputState> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl std::hash::Hash for InputCell {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        "ncrs-input-state".hash(state);
    }
}

pub struct App {
    /// Both panels, which one is active, the type-ahead and the drag between them.
    panels: Panels,
    /// Number of file rows that fit into a panel (derived from window size).
    visible_rows: usize,
    lang: Language,
    /// Function key bar labels, kept in state so `view` does not look them up
    /// per frame.
    function_keys: [Option<&'static str>; keymap::FUNCTION_KEY_COUNT],
    /// The bar while the search has the keys: only the actions that work there.
    search_function_keys: [Option<&'static str>; keymap::FUNCTION_KEY_COUNT],
    /// The keys in effect: the built-in ones, or those of the config file.
    keymap: Arc<Keymap>,
    /// The keys of the Git tab: the built-in ones, or those of `[keys.git]`.
    git_keys: Arc<ncrs_git_view::GitKeys>,
    /// The keys of the Repos tab: the built-in ones, or those of `[keys.repos]`.
    repos_keys: Arc<ncrs_repos::ReposKeys>,
    /// The Repos tab, open or not.
    repos: Option<ncrs_repos::State>,
    /// `[repos]` of the config.
    repos_settings: ncrs_config::repos::ReposSettings,
    /// The keys of the Mail tab: the built-in ones, or those of `[keys.mail]`.
    mail_keys: Arc<ncrs_mail_view::MailKeys>,
    /// The Mail tab, open or not.
    mail: Option<ncrs_mail_view::State>,
    /// The side whose panel holds the mail list; the other side shows the preview.
    mail_side: PanelSide,
    /// The mailboxes of the config.
    mail_accounts: Vec<ncrs_config::config::MailAccount>,
    /// What the status bar over file panels says about the mail accounts once the Mail tab is
    /// closed: when they were read and which one is out of reach.
    mail_last_read: mail::MailLastRead,
    /// `[mail] images_always`: senders whose mails load remote images without asking.
    mail_images_always: Vec<String>,
    /// The `filing_explanation_hidden` switch: the box that explains the filing plan is hidden.
    filing_explanation_hidden: bool,
    /// What the Mail tab reads and acts through; built on first use, dropped when the accounts change.
    mail_source: Option<Arc<dyn ncrs_mail_view::MailSource>>,
    /// The keys of the Platz tab: the built-in ones, or those of `[keys.space]`.
    space_keys: Arc<ncrs_space_view::SpaceKeys>,
    /// The Platz tab, open or not.
    space: Option<ncrs_space_view::State>,
    /// `[space]` of the config.
    space_settings: ncrs_config::space::SpaceSettings,
    /// The running processes can be listed here; asked once at the start.
    space_processes_known: bool,
    /// The last measure of the drive.
    space_last_scan: Option<Arc<ncrs_space::Scan>>,
    /// How far the delete run of the tab has come, for the status bar.
    space_progress: Option<fs::transfer::Tick>,
    /// What the last trash run of the Platz tab moved, for its undo.
    last_own_trash: Vec<PathBuf>,
    /// The journal batch of that run, when the index was open: its undo.
    last_own_batch: Option<ncrs_index::BatchId>,
    /// The drive is nearly full: the hint in the status bar.
    space_hint: Option<ncrs_monitor::DiskHint>,
    /// The drive of the home folder as last measured, whether or not it is nearly full.
    home_volume: Option<ncrs_os_probe::VolumeSpace>,
    /// Long-running file operations, one at a time.
    jobs: jobs::Queue,
    /// The question whether to remove the Hermes index and begin again.
    start_over_dialog: bool,
    /// The button the open dialog has focused, counted from the left.
    dialog_focus: usize,
    /// Modifiers held right now, for Cmd/Ctrl-click on a row.
    modifiers: Modifiers,
    /// Where F8 sends entries. Injected so tests never touch the real trash.
    trash: Arc<dyn fs::Trash>,
    /// Starts the external program of F3 and F4. Injected so tests never
    /// launch a real viewer.
    launcher: Arc<dyn fs::Launcher>,
    /// The `[open]` programs from the config. What it leaves out is filled in
    /// per OS by `open_command`.
    open_programs: config::OpenPrograms,
    /// Why the config file was not used. Stays until Escape; moving the cursor
    /// does not clear it, and a job error covers it while that is shown.
    config_error: Option<String>,
    /// The error behind `config_error`, kept to word it again after F9.
    config_problem: Option<ConfigProblem>,
    /// The colors every view draws with.
    palette: Palette,
    /// Why the last job failed, in the active language. Shown in the status bar
    /// until the next thing happens.
    job_error: Option<String>,
    /// What a press on `job_error` sends. Only read while `job_error` is set, and
    /// every `Some` error goes through a setter that replaces it.
    job_error_press: Option<Message>,
    /// The trial and the purchase of the App Store build.
    store: store::StoreState,
    /// The app is on its way out: the window is hidden while the local model is
    /// freed. A second quit does nothing.
    quitting: bool,
    /// A neutral confirmation, such as "Path copied". Goes the way of `job_error`.
    notice: Option<String>,
    /// Counts the notices shown, so a timer can tell if it is still the latest.
    notice_generation: u64,
    /// How many items the running job has finished, for the progress bar.
    job_done: usize,
    /// The state of the transfer, delete, restore and archive flows and the
    /// generation that tells a late result from the current one.
    ops: ncrs_ops::Ops,
    /// How far the running transfer has got, filled from the job's channel.
    job_progress: Option<fs::transfer::Tick>,
    /// Receives the transfer's ticks, for the life of the app rather than of
    /// one transfer. Kept as an `Arc<Mutex<..>>` because a subscription cannot
    /// borrow the app and a tokio Receiver is neither `Clone` nor `Hash` —
    /// both of which `Subscription::run_with` needs from its data.
    progress_rx: Option<Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<fs::transfer::Tick>>>>,
    /// The sending half, kept so a new transfer can reuse the same channel.
    progress_tx: Option<tokio::sync::mpsc::UnboundedSender<fs::transfer::Tick>>,
    /// The routing state the keyboard subscription reads on every key.
    ///
    /// `None` only before the first `subscription()` call. The subscription
    /// cannot close over `&self`, so this is how the two are connected: the
    /// subscription puts its cell here, and `update` keeps the value in it
    /// current after every message.
    key_state: OnceLock<Arc<KeyStateCell>>,
    command_line: CommandLine,
    /// What a leading `~` in a typed path stands for.
    home: PathBuf,
    /// The time type-ahead measures against. Injected so tests control it.
    clock: Arc<dyn Fn() -> std::time::Instant + Send + Sync>,
    /// The window's size, for keeping the context menu inside it.
    window_size: Size,
    /// The first title bar tab that shows while the tabs do not all fit.
    title_tabs_first: usize,
    /// Where the session is remembered; `None` writes nothing.
    state_path: Option<PathBuf>,
    /// The snapshot last scheduled for writing, so a message that changes
    /// nothing worth remembering schedules nothing.
    session_scheduled: SessionState,
    /// Identifies the newest scheduled write; an older timer finds it moved on.
    session_save_generation: u64,
    /// Shared with the background writes so none lands after the one at quit.
    session_writes: Arc<WriteOrder>,
    /// The pointer and the Option tap, fed by the raw event subscription.
    input: Arc<InputCell>,
    /// Where the drive menu gets its list. Injected so tests offer their own
    /// directories instead of the machine's disks.
    list_volumes: Arc<dyn Fn() -> Vec<fs::Volume> + Send + Sync>,
    /// The search: its view, which is kept when it is closed, and its run.
    search: ncrs_search::Search,
    /// The System page (F12) and the badge in the status bar.
    monitor: ncrs_monitor::State,
    viewer: ncrs_viewer::State,
    /// The notes tab; also read at start for the note marker of the file rows.
    notes: ncrs_notes::State,
    /// The filing tab, shown while it has a session.
    filing_view: ncrs_filing_view::State,
    /// The Git tabs, one per repository that is open.
    git_tabs: git_tabs::GitTabs,
    /// Which of the open tabs the area under the title bar shows.
    shown_tab: ShownTab,
    /// The check for a newer release and what it found.
    updates: ncrs_updates::State,
    /// The `check_for_updates` setting; `None` follows how ncrs was installed.
    update_check: Option<bool>,
    /// The `favourites_bar` setting: the bar under the tabs is wanted.
    favourites_bar_on: bool,
    /// The bar height the lists were last sized for.
    favourites_bar_applied: f32,
    /// The menu of a favourites bar slot, while it is up.
    favourite_menu: Option<ncrs_files::FavouriteMenu>,
    /// Asks GitHub for the newest release. Injected so tests need no network.
    fetch_latest_release: ncrs_updates::FetchFn,
    /// The local model the field AI talks to, created on first use.
    hermes_model: Option<Arc<dyn ncrs_ai::ChatModel>>,
    /// The setting `hermes_model` was built for.
    hermes_model_setting: Option<crate::config::AiSetting>,
    /// The protection phase a quit was held back in; a second quit in the
    /// same phase ends the app, a quit in another phase is held back again.
    protection_quit_warned: Option<std::mem::Discriminant<crate::filing::Phase>>,
    /// Quick Open (Cmd/Ctrl+P), while its box is up.
    quick_open: Option<QuickOpen>,
    /// The command palette (Cmd/Ctrl+Shift+P), while its box is up.
    command_palette: Option<CommandPalette>,
    /// The commands run from the command list this session, most recent
    /// first. Not kept across runs.
    recent_commands: Vec<KeyAction>,
    /// The Repos tab offers no write action although this build could: set by
    /// the picture generators to show the sandbox build.
    repos_read_only: bool,
    /// The time the status page measures how long a worker has been busy by.
    wall_clock: Arc<dyn ncrs_pipeline::Clock>,
    /// When the open Index or Hermes page last asked for its facts.
    facts_requested_at: Option<std::time::SystemTime>,
    /// The system brings a recognizer for scans (macOS Vision); the Index page
    /// lists it then.
    system_reads_scans: bool,
    /// Where the filing setup writes. `None` when the system names no place.
    config_path: Option<PathBuf>,
    /// Which tags the file panels show after a file name.
    file_list_tags: FileListTags,
    /// The document kinds the config asks for, on top of the built-in ones.
    kinds: Kinds,
    /// The `[columns]` setting: which columns the panels show and how wide.
    columns: ncrs_config::panel_columns::PanelColumns,
    /// The `[git_view]` setting: the commit columns and the folded groups of the Git tabs.
    git_view_settings: ncrs_config::git_view::GitViewSettings,
    /// What the user dragged the panes of every tab to, from `[panes]`.
    pane_sizes: ncrs_config::panes::PaneSizes,
    view_writes: panes::ViewWrites,
    /// How the Git tab pulls and how often it fetches in the background.
    git_settings: ncrs_config::git::GitSettings,
    /// Folders that get a symbol of their own, worked out from the
    /// targets and sources in `special_folders_source` so a frame only reads
    /// them.
    special_folders: Vec<(PathBuf, ncrs_ui_kit::file_icon::SpecialFolder)>,
    special_folders_source: (Vec<PathBuf>, Vec<PathBuf>),
    /// The `[appearance]` setting and the scale of the window it asks for.
    appearance: ncrs_config::panel_columns::Appearance,
    ui_scale: f32,
    /// The settings tab, while it is open.
    settings: Settings,
    /// The pages of Hermes that its crate owns and the quick-fix menu.
    hermes: ncrs_hermes_ui::Hermes,
    /// The preset and the VS Code theme file the config names, as last loaded
    /// or written.
    theme_preset: ThemePreset,
    vscode_theme: Option<String>,
    /// Must be called from `update`: on macOS rfd sets up the panel as soon as
    /// the dialog is asked for, and AppKit allows that only on the main thread,
    /// which is the one that runs `update`.
    pick_folder: fn(&Path) -> Task<Option<PathBuf>>,
    /// The file dialog of the settings tab; same rule as `pick_folder`.
    pick_file: fn(FilePick) -> Task<Option<PathBuf>>,
    /// Reads the system clipboard for a paste, off the UI thread. Injected so
    /// tests paste fixed content and never touch the real clipboard.
    read_clipboard: fn() -> Task<Option<PastedContent>>,
    /// Puts files on the system clipboard. A closure rather than a function
    /// pointer: the real one keeps the clipboard open between calls.
    write_clipboard_files: clipboard_paste::ClipboardFileWriter,
    /// The tags the file list shows against their group, from the index.
    tag_exceptions: TagExceptions,
    /// Downloads an extension, on a blocking thread. Injected so tests need
    /// no network.
    fetch_extension: fn(&ExtensionId) -> Result<FetchedExtension, FetchError>,
    /// Writes the picked theme and switches it on, on a blocking thread.
    /// Injected so tests write no files.
    install_theme: fn(&Pick, &Path) -> Result<Box<Installed>, FetchError>,
    /// Where the passwords and tokens of the mail accounts are kept. Injected
    /// so tests never touch the system keychain.
    mail_secrets: std::sync::Arc<dyn ncrs_mail::MailSecrets>,
    /// The about card, while it is up.
    about: Option<AboutCard>,
    /// Finds the file with the third-party licenses of this installation.
    /// Injected so tests do not look at the machine they run on.
    find_third_party_licenses: fn() -> Option<PathBuf>,
    /// The version the about card shows.
    app_version: &'static str,
    /// Downloads the OCR models into the folder, on a blocking thread.
    /// Injected so tests need no network.
    download_ocr_models: fn(&Path, &AtomicU64) -> Result<(), DownloadError>,
    /// The dialog that asks for access to the home folder, while it is up.
    grant_dialog: bool,
    /// The App Sandbox side: whether it applies, where grants are kept, and
    /// the checks that touch the system. Injected so tests need no sandbox.
    sandbox: fs::SandboxAccess,
    /// The connections to SFTP servers.
    remote: Arc<Pool>,
    /// Where the passwords the user asked to remember are kept.
    passwords: Arc<dyn PasswordStore>,
    /// The dialog that connects to a server, while it is up, and the count of
    /// its attempts.
    remote_ui: ncrs_remote::Remote,
    compare: ncrs_compare::Compare,
    /// The servers of `[[servers]]`, as last loaded or written.
    saved_servers: Vec<ServerEntry>,
    /// Downloads the AI model, on a blocking thread. Injected so tests need no
    /// network.
    download_ai_model: fn(&DownloadJob) -> Result<(), AiDownloadError>,
}

/// The part of the prompt the key routing needs, cheap to clone.
///
/// A subscription outlives the call that created it, so it cannot borrow the
/// app. It gets this instead: two flags and the name typed so far. `Arc<str>`
/// rather than `&'static str` because leaking a copy per keypress would grow
/// without bound, and a `String` per keypress is what this avoids.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PromptKeyState {
    /// The keys in effect. A shared handle: cloning the state per message
    /// must not copy the table.
    pub keymap: Arc<Keymap>,
    /// The keys of the Git tab, shared like the keymap.
    pub git_keys: Arc<ncrs_git_view::GitKeys>,
    /// A prompt is open, so keys belong to it.
    pub open: bool,
    /// A job is running, so Escape stops it rather than doing nothing.
    pub job_running: bool,
    /// The config error is up, so Escape dismisses it.
    pub config_error: bool,
    /// The conflict dialog is up, so keys answer it rather than the panels.
    pub conflict_open: bool,
    /// The copy or move confirmation is up: Enter confirms, Tab switches.
    pub transfer_dialog: bool,
    /// The progress mask of a transfer is up: Escape stops the job.
    pub transfer_progress: bool,
    /// The list of the waiting jobs is up: the arrows move in it, Escape closes it.
    pub queue_mask: bool,
    /// The permissions dialog is up: Escape closes it, Enter applies.
    pub permissions_dialog: bool,
    /// The batch rename dialog is up: Escape closes it, Enter renames.
    pub batch_rename_dialog: bool,
    /// The path field or the name input of a row is being edited: its keys
    /// are the text field's.
    pub path_editing: bool,
    /// The command line has the focus: its field types, Up and Down walk the history.
    pub command_line: bool,
    /// The search view is up, so the cursor keys move in its results.
    pub search: bool,
    /// The trash view is up, so the cursor keys move in its rows and Enter
    /// restores.
    pub trash: bool,
    /// The active panel lists search hits, so Escape goes back to the search.
    pub hit_list: bool,
    /// Quick Open is up, so the up and down keys move in its hits.
    pub quick_open: bool,
    /// The command palette is up, so the up and down keys move in its entries.
    pub command_palette: bool,
    /// The keyboard shortcuts dialog is up: its keys edit the bindings.
    pub key_bindings: bool,
    /// The dialog waits for a key to record: every key but Escape is that key.
    pub key_bindings_recording: bool,
    /// A filing card that "Not now" may leave is up, so Escape leaves it.
    pub filing_card: bool,
    /// The theme download card is up, so Enter and the arrows are its.
    pub theme_fetch: bool,
    /// The about card is up, so keys answer it like a button dialog.
    pub about: bool,
    /// The OCR models card is up, so keys answer it like a button dialog.
    pub ocr_models: bool,
    /// The AI model card is up, so keys answer it like a button dialog.
    pub ai_model: bool,
    /// The installed model card is up: the arrow keys fold and unfold its details
    /// instead of moving the button focus.
    pub model_details_keys: bool,
    /// The dialog that asks for access to the home folder is up.
    pub grant_dialog: bool,
    /// The dialog after the first action the ended trial held back is up.
    pub trial_dialog: bool,
    /// The dialog that connects to a server is up, so the text fields take the
    /// typing and Tab moves between them.
    pub connect_dialog: bool,
    /// A dialog of the folder comparison is up: Enter confirms, Escape closes it.
    pub compare_dialog: bool,
    /// The settings tab is up, so the panel keys are inert and Escape closes it.
    pub settings: bool,
    /// The System page is up: its keys are the list's, and Escape closes it.
    pub monitor: bool,
    /// Its filter field has the focus: it types the letters.
    pub monitor_filter: bool,
    /// Its kill question is up.
    pub monitor_dialog: bool,
    /// Its context menu is up.
    pub monitor_menu: bool,
    /// The drive list of the System page has the cursor.
    pub monitor_drive_focused: bool,
    /// The handle of the System page that has the keys.
    pub monitor_bar_focused: Option<ncrs_monitor::Split>,
    /// The viewer tab is up: its keys scroll and Escape closes it.
    pub viewer: bool,
    /// The viewer shows Markdown, so Tab switches rendered and source.
    pub viewer_markdown: bool,
    /// The notes tab is up: its keys move in the tree and Escape leaves it.
    pub notes: bool,
    /// Who has the keys of the notes tab: the tree, the editor, a question or a menu.
    pub notes_keys: ncrs_notes::KeyMode,
    /// The filing tab is up: its keys move in the list and pick a folder.
    pub filing: bool,
    /// What the keys of the filing tab depend on.
    pub filing_keys: ncrs_filing_view::KeyFacts,
    /// A Git tab is up: its keys move in its lists and Escape goes back.
    pub git: Option<GitTabId>,
    /// The Repos tab is up: its keys move in the list and Escape goes back.
    pub repos: bool,
    /// The Repos tab has a text field: the filter with the focus or the clone dialog.
    pub repos_text: bool,
    /// The Repos tab shows its context menu.
    pub repos_menu: bool,
    /// The keys of the Repos tab, shared like the keymap.
    pub repos_keys: Arc<ncrs_repos::ReposKeys>,
    /// The Mail tab is up: its keys move in the list and Escape goes back.
    pub mail: bool,
    /// The Mail tab has the delete question up.
    pub mail_confirm: bool,
    /// The Mail tab has the folder choice for a move up.
    pub mail_move: bool,
    /// The Mail tab has the menu of a row up.
    pub mail_menu: bool,
    /// The Mail tab has the list of mailboxes open.
    /// The Mail tab has the form that writes a mail up.
    pub mail_compose: bool,
    /// The form asks whether to keep the draft.
    pub mail_draft_ask: bool,
    /// The form shows proposals for an address.
    pub mail_suggestions: bool,
    /// The keys of the Mail tab, shared like the keymap.
    pub mail_keys: Arc<ncrs_mail_view::MailKeys>,
    /// The Platz tab is up: its keys move in the list and Escape goes back.
    pub space: bool,
    /// The Platz tab has the filter with the keyboard.
    pub space_filter: bool,
    /// The Platz tab shows its context menu.
    pub space_menu: bool,
    /// The Platz tab shows its confirm.
    pub space_confirm: bool,
    /// The keys of the Platz tab, shared like the keymap.
    pub space_keys: Arc<ncrs_space_view::SpaceKeys>,
    /// What the Git tab is doing as far as its keys care: filter, diff, dialog, picker, area.
    pub git_context: ncrs_git_view::KeyContext,
    /// The delete dialog is up, so keys answer it.
    pub delete_dialog: DeleteKeys,
    /// The question before a file that can run is opened is up, so keys answer it.
    pub open_file_dialog: bool,
    /// The question whether to stop the running job and quit is up, so keys answer it.
    pub quit_dialog: bool,
    /// The question whether to remove the Hermes index is up: keys answer it.
    pub start_over_dialog: bool,
    /// The drive menu is up, so keys move its highlight.
    pub volume_menu: bool,
    /// The box that tells what is with the mail of a file is up: Enter, Escape and the arrows are its.
    pub mail_box: bool,
    /// The column menu over a panel header is up: arrows and Enter are its.
    pub header_menu: bool,
    /// The context menu is up, so keys move its highlight.
    pub context_menu: bool,
    /// A slot menu of the favourites bar is up: Escape closes it.
    pub favourite_menu: bool,
    /// Its Hermes submenu is up too: Escape and Left go back to the menu.
    pub context_submenu: bool,
    /// The question about many files to process again is up.
    pub confirm_again: bool,
    /// The dialog of Hermes that has the keys, if one is up.
    pub hermes_dialog: HermesDialogKeys,
    /// The activity page is the settings page on show: Enter on it follows what waits.
    pub activity_page: bool,
    /// The dialog of a report is up over the settings: it has keys of its own for the hits.
    pub saved_query_edit: bool,
    /// The activity page is on show: "/" filters it and Tab switches its view.
    pub activity_open: bool,
    /// The read errors page is on show: R reads the file under the cursor again, ⌘C copies its
    /// message and Shift+Right opens every group.
    pub read_errors_open: bool,
    /// The menu of the row of a tag is up on the tags page: the arrows and Enter are its.
    pub tags_menu: bool,
    /// The Appearance or Index page is on show: Backspace takes the color row under the keyboard back, or
    /// removes the folder row.
    pub appearance_page: bool,
    /// Whether the operation is running; keys are ignored then.
    pub busy: bool,
    /// The name typed so far.
    pub typed: std::sync::Arc<str>,
}

impl PromptKeyState {
    /// The viewer, the notes or the System page is up and takes the keys.
    pub fn shows_viewer_or_monitor(&self) -> bool {
        self.viewer
            || self.monitor
            || self.notes
            || self.filing
            || self.repos
            || self.space
            || self.mail
            || self.git.is_some()
    }
}

impl Default for PromptKeyState {
    fn default() -> Self {
        Self {
            keymap: Keymap::built_in(),
            git_keys: Arc::default(),
            open: false,
            job_running: false,
            config_error: false,
            conflict_open: false,
            transfer_dialog: false,
            transfer_progress: false,
            queue_mask: false,
            permissions_dialog: false,
            batch_rename_dialog: false,
            path_editing: false,
            command_line: false,
            search: false,
            trash: false,
            hit_list: false,
            quick_open: false,
            command_palette: false,
            key_bindings: false,
            key_bindings_recording: false,
            filing_card: false,
            theme_fetch: false,
            about: false,
            ocr_models: false,
            ai_model: false,
            model_details_keys: false,
            grant_dialog: false,
            trial_dialog: false,
            connect_dialog: false,
            compare_dialog: false,
            settings: false,
            monitor: false,
            monitor_filter: false,
            monitor_dialog: false,
            monitor_menu: false,
            monitor_drive_focused: false,
            monitor_bar_focused: None,
            viewer: false,
            viewer_markdown: false,
            notes: false,
            notes_keys: ncrs_notes::KeyMode::Tree,
            filing: false,
            filing_keys: ncrs_filing_view::KeyFacts::default(),
            git: None,
            repos: false,
            repos_text: false,
            repos_menu: false,
            repos_keys: Arc::default(),
            mail: false,
            mail_confirm: false,
            mail_move: false,
            mail_menu: false,
            mail_compose: false,
            mail_draft_ask: false,
            mail_suggestions: false,
            mail_keys: Arc::default(),
            space: false,
            space_filter: false,
            space_menu: false,
            space_confirm: false,
            space_keys: Arc::default(),
            git_context: ncrs_git_view::KeyContext::default(),
            delete_dialog: DeleteKeys::default(),
            open_file_dialog: false,
            quit_dialog: false,
            start_over_dialog: false,
            volume_menu: false,
            mail_box: false,
            header_menu: false,
            context_menu: false,
            favourite_menu: false,
            context_submenu: false,
            confirm_again: false,
            hermes_dialog: HermesDialogKeys::default(),
            activity_page: false,
            saved_query_edit: false,
            activity_open: false,
            read_errors_open: false,
            tags_menu: false,
            appearance_page: false,
            busy: false,
            typed: Arc::default(),
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub use tests::support::fixed::fixed_result_entry;
