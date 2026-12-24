//! Everything the settings pages send.

use std::path::PathBuf;

use iced::mouse::ScrollDelta;
use ncrs_config::config::{
    AiProviderChoice, AiProviderName, Config, FilingLocation, FilingWriteError, OwnDetail,
    ProgramLine, ServerEntry,
};
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::keymap::Binding;
use ncrs_config::palette::{ColorRole, ThemePreset};
use ncrs_config::panel_columns::{Appearance, DateFormat, PanelColumns, SizeFormat};
use ncrs_config::system_monitor::SystemSettings;
use ncrs_config::SettingsFeature;
use ncrs_core::{Column, PanelSide};
use ncrs_fs::OpenKind;
use ncrs_i18n::Language;
use ncrs_pipeline::Load;

use crate::ai_model::DownloadError as AiDownloadError;
use crate::facts::{LoadedFacts, ModelKind};
use crate::folders::AddAs;
use crate::ocr_models::DownloadError;
use crate::open_vsx::FetchError;
use crate::theme_fetch::{Fetched, Installed};

/// A setting the settings tab changes: applied at once and written to the
/// config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingChange {
    Preset(ThemePreset),
    Language(Language),
    /// The `check_for_updates` switch.
    CheckForUpdates(bool),
    /// The top-level `favourites_bar` switch.
    FavouritesBar(bool),
    /// The notes settings besides their folder, all of them as they are to be written.
    Notes(ncrs_core::notes_sync::NotesSettings),
    /// The `[repos]` settings of the Repos tab, all of them as they are to be written.
    Repos(ncrs_config::repos::ReposSettings),
    /// The `[space]` settings of the Platz page, all of them as they are to be written.
    Space(ncrs_config::space::SpaceSettings),
    /// The `[git]` settings: how a pull joins and how often the Git tab fetches.
    Git(ncrs_config::git::GitSettings),
    Load(Load),
    /// The `[hermes]` switch: off, nothing is watched and no model is called.
    HermesSwitch(bool),
    /// `None` hands the file to the system default again.
    Program {
        kind: OpenKind,
        line: Option<ProgramLine>,
    },
    /// The theme file as `[theme] vscode` names it, `None` drops it.
    VscodeTheme(Option<String>),
    /// `#rrggbb` or `#rgb`, `None` leaves the role to the color scheme.
    Color {
        role: ColorRole,
        color: Option<String>,
    },
    /// Drops these own colors from `[theme]`, all in one write.
    ColorsCleared(Vec<ColorRole>),
    AiProvider(AiProviderChoice),
    /// The whole list of saved SFTP servers, as it is to be written.
    Servers(Vec<ServerEntry>),
    /// The whole list of `[[mail.account]]`, as it is to be written. The
    /// passwords and sign-ins are in the keychain, not here.
    MailAccounts(Vec<ncrs_config::config::MailAccount>),
    /// The whole list of `[[open.by_type]]` rules, as it is to be written.
    OpenRules(Vec<ncrs_fs::OpenRule>),
    /// One whole list of the user's own names, accounts or tax numbers.
    OwnDetails {
        detail: OwnDetail,
        entries: Vec<String>,
    },
    /// Which tags follow a file name in the file lists.
    FileListTags(FileListTags),
    /// The whole `[system]` section.
    System(SystemSettings),
    /// The whole `[columns]` section, as it is to be written.
    Columns(PanelColumns),
    /// The whole `[git_view]` section: what the Git tab remembers.
    GitView(ncrs_config::git_view::GitViewSettings),
    /// The whole `[panes]` section: the sizes the user dragged panes to.
    Panes(ncrs_config::panes::PaneSizes),
    /// The whole `[appearance]` section: the font and its size.
    Appearance(Appearance),
    /// The whole list of read folders, as it is to be written. Hermes and the
    /// AI stay as they are.
    Locations(Vec<FilingLocation>),
}

impl SettingChange {
    /// How a page looks, saved on its own while the user works; not a setting the user changed.
    pub const fn is_view_state(&self) -> bool {
        matches!(self, Self::GitView(_) | Self::Panes(_))
    }
}

/// An edit on the Columns page. All but `Side` become a [`SettingChange::Columns`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnsEdit {
    SameInBoth(bool),
    /// Which list is edited while each panel has its own; nothing is written.
    Side(PanelSide),
    /// Shows the column when it is hidden and hides it when it is shown.
    Toggle(Column),
    Up(Column),
    Down(Column),
    /// The built-in columns for the edited list.
    Restore,
    Date(DateFormat),
    Size(SizeFormat),
}

/// An edit on the Favourites page: the favourite at this position of the list.
/// The app changes the list, which it keeps, and saves it with the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FavouritesEdit {
    Up(usize),
    Down(usize),
    Remove(usize),
}

/// An edit on the Notes page that is not a change of the config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesEdit {
    SyncFolderText(String),
    SyncFolderSubmit,
    /// Asks the app for the recovery key and shows it once.
    ShowRecovery,
    HideRecovery,
    RestoreText(String),
    RestoreSubmit,
    SyncNow,
}

/// A button of the Full version page; the app talks to the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreButton {
    StartTrial,
    Buy,
    Restore,
}

/// A text field of the settings tab. What is typed stays a draft until
/// Enter, which checks it and writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SettingField {
    Program(OpenKind),
    Color(ColorRole),
    AiEndpoint,
    AiModel,
    /// The percent at which the drive counts as full, on the Platz page.
    SpaceWarnFrom,
    /// Where an entry for one of the own details is typed.
    Own(OwnDetail),
}

/// A drive as the Platz page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveRow {
    pub name: String,
    pub total: u64,
    pub used: u64,
    /// The drive the home folder lies on.
    pub is_home: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceListKey {
    Add,
    Remove,
}

/// An entry of the terminal list on the programs page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalChoice {
    /// The first terminal found.
    Automatic,
    /// The terminal at this position of the list found on this computer.
    Detected(usize),
    /// A command typed in the field below the list.
    Own,
}

/// Everything the settings tab sends.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsMessage {
    /// The key and the command list: opens the tab, or closes it when it is up.
    Toggle,
    /// Switches the tags after the names in the file lists on or off.
    ToggleFileListTags,
    /// Shows the tags page, where the tags for the file lists are chosen.
    ChooseFileListTags,
    Close,
    Select(SettingsFeature),
    /// The bar between the list of pages and the page.
    Split(ncrs_ui_kit::splitter::SplitMessage<crate::panes::Split>),
    /// A key of the keyboard focus: an open question takes it, else the app turns it into a step.
    FocusKey(crate::focus::FocusKey),
    /// Where the keyboard is now.
    SetFocus(crate::focus::Focus),
    /// A click on the row with this number among those that have a key, or
    /// on its control: the control's message goes along and is handled too.
    FocusThen(usize, Option<Box<SettingsMessage>>),
    SearchChanged(String),
    /// Enter in the search field: the list of pages gets the keys, the text stays.
    SearchDone,
    ClearSearch,
    /// The answer to the open question; only `true` does what it asks about.
    Answer(bool),
    Change(SettingChange),
    Columns(ColumnsEdit),
    Favourites(FavouritesEdit),
    Notes(NotesEdit),
    /// A section, the button for the reset or the color picker of the Appearance page.
    Look(crate::look::LookEdit),
    Store(StoreButton),
    Edit {
        field: SettingField,
        text: String,
    },
    /// A row of "F3 by file type".
    TypeRule(crate::settings::TypeRuleEdit),
    Submit(SettingField),
    /// Opens the system file dialog for the program behind F3 or F4.
    PickProgram(OpenKind),
    ProgramPicked {
        kind: OpenKind,
        path: Option<PathBuf>,
    },
    PickThemeFile,
    ThemeFilePicked(Option<PathBuf>),
    ChooseProvider(AiProviderName),
    ChooseTerminal(TerminalChoice),
    /// The button that opens the card to fetch a color theme.
    OpenThemeFetch,
    OpenKeyBindings,
    OpenOcrModels,
    /// "Read documents without text" on the Index page: the same reading as after the download.
    ReadTextless,
    /// "Index einrichten" where a feature finds no index: the setup dialog, not the page.
    OpenIndexSetup,
    OpenConfigFile,
    /// "Neu einlesen" beside a broken config.toml.
    ReloadConfig,
    /// The button that adds a saved server.
    OpenServerAdd,
    /// The button of the saved server with this address.
    OpenServer(PathBuf),
    /// The button at this position of the protection of the index.
    Protection(usize),
    /// "+ Ordner wählen …": opens the system folder dialog.
    AddFolder(AddAs),
    FolderPicked {
        kind: AddAs,
        path: Option<PathBuf>,
    },
    /// The access to the picked folder is kept (sandbox), or not.
    FolderGranted {
        kind: AddAs,
        path: PathBuf,
        result: Result<(), String>,
    },
    RemoveFolder(PathBuf),
    /// A click or Enter on a folder of a list of the Platz page: the folder "Remove" works on.
    SelectSpaceFolder {
        kind: AddAs,
        position: usize,
    },
    /// The "Remove" button of a list of the Platz page: removes the selected folder of that list.
    RemoveSelectedSpaceFolder(AddAs),
    /// "Search now" on the Git page: the Repos tab scans the folders again.
    ScanRepos,
    /// The "+" next to the field of an own detail.
    AddOwnDetail(OwnDetail),
    /// The API key typed in the dialog of the own server.
    AiKey(ncrs_ai::Secret),
    /// "Test connection": asks the server for its models.
    TestAiServer,
    /// What the server said to the test for this address.
    AiChecked {
        endpoint: String,
        result: crate::ai_server::AiCheckResult,
    },
    /// "Allow" for one kind of data that goes to a server on another computer:
    /// the server as typed is saved and agreed to for that kind.
    ConfirmAiConsent(ncrs_ai::ConsentPurpose),
    /// "Withdraw" for one kind of data: only that kind is taken back for the
    /// server as typed, and the change is saved.
    WithdrawAiConsent(ncrs_ai::ConsentPurpose),
    /// "Withdraw all": every kind of data is taken back for the server as
    /// typed, and the change is saved.
    WithdrawAllAiConsent,
    /// Unfolds or folds the list of what is sent for one kind of data.
    SetConsentDetails {
        purpose: ncrs_ai::ConsentPurpose,
        open: bool,
    },
    /// Save on the AI page: address, model and key together.
    SaveServer,
    /// The mailbox dialog and the question before a mailbox is removed.
    Accounts(crate::accounts::AccountsMessage),
    /// The key was kept in the keychain, or why not.
    AiKeyStored(Result<(), String>),
    /// The period of the Usage page, in days.
    UsagePeriod(u32),
    /// The arrow keys move the selected day of the chart: -1 or 1.
    UsageSelectDay(i32),
    /// Shows or hides the table with a line per day.
    UsageToggleDayTable,
    /// Turns the order of the by-model table round.
    UsageToggleSort,
    /// The sums of the usage log, per period, and the system's text when the
    /// log could not be read whole.
    UsageLoaded(Vec<(u32, ncrs_ai::UsageSummary)>, Option<String>),
    TogglePause,
    /// Folds or unfolds "More settings" of the Index page without an index.
    ToggleIndexMore,
    /// The app read the facts the Index page shows.
    FactsLoaded(LoadedFacts),
    /// The app read the mailbox figures from the index.
    MailFactsLoaded(Vec<crate::facts::MailAccountFacts>),
    /// The drives of this computer, measured after the tab opened.
    DrivesLoaded(Vec<DriveRow>),
    /// A key of the Platz page that works on the folder list under the cursor.
    SpaceListKey(SpaceListKey),
    /// The disk warning in the status bar was pressed.
    AskWhyDiskFull,
    /// The terminals and monospace fonts of this machine, read after the tab
    /// opened.
    SystemLoaded {
        terminals: Vec<ncrs_fs::KnownTerminal>,
        fonts: Vec<String>,
        integration: ncrs_handoff::integration::State,
    },
    /// A switch of "ncrs opens folders" on the programs page.
    Integrate {
        switch: ncrs_handoff::integration::Switch,
        on: bool,
    },
    /// The system's state after a switch was changed, or why it was not.
    Integrated(Result<ncrs_handoff::integration::State, String>),
    OpenAiModel,
    /// Asks before this model is removed from the computer.
    AskRemoveModel(ModelKind),
    ModelRemoved {
        kind: ModelKind,
        result: Result<(), String>,
    },
    /// The config as read back after the write of `change`.
    Written {
        change: SettingChange,
        result: Result<Box<Config>, FilingWriteError>,
    },
}

/// Everything the keyboard shortcuts dialog sends.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyBindingsMessage {
    /// The key, the command list and the settings tab open the dialog.
    Open,
    Close,
    /// The Git note's button: opens config.toml in the editor.
    OpenConfigFile,
    SearchChanged(String),
    /// A character typed while the list has the keys: it goes to the search
    /// field, which takes the keys again.
    Typed(String),
    /// A chord pressed in the search field: finds what it is bound to.
    SearchByKey(Binding),
    /// The arrows: a row up or down.
    Move(isize),
    /// The arrows: the key cap left or right; past the last one is the slot
    /// that adds a key.
    MoveKey(isize),
    /// A click on a row, or on one of its key caps.
    Select {
        row: usize,
        key: Option<usize>,
    },
    Scrolled(ScrollDelta),
    /// Enter: records a new key for the focused cap, or a further one on the
    /// slot that adds a key.
    Record,
    /// Records a further key for the selected action.
    RecordAdditional,
    /// The key pressed while recording.
    Recorded(Binding),
    /// Escape while recording.
    CancelRecording,
    /// Delete or Backspace: removes the focused key.
    RemoveKey,
    /// Back to the keys the action ships with.
    Reset,
    /// Asks before every action goes back to its built-in keys.
    ResetAll,
    /// Takes the key from the action it is bound to, or confirms a reset of
    /// everything.
    Confirm,
    /// Leaves the clash or the question without changing anything.
    Dismiss,
    /// The config as read back after a write.
    Written(Result<Box<Config>, FilingWriteError>),
}

/// Everything the card that fetches a color theme sends.
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeFetchMessage {
    /// Opens the card, or gives its field the focus again when it is up.
    Open,
    Close,
    TextChanged(String),
    /// Enter: fetches the typed extension, or installs the theme under the
    /// cursor, whichever the card is waiting for.
    Activate,
    Move(isize),
    /// A click on the theme at this position of the list: installs it.
    Pick(usize),
    /// The download of the generation is done. Dropped when the card was
    /// closed or opened again meanwhile.
    Fetched {
        generation: u64,
        result: Result<Fetched, FetchError>,
    },
    /// The installation of the generation is done.
    Installed {
        generation: u64,
        result: Result<Box<Installed>, FetchError>,
    },
}

/// Everything the card that asks for the text recognition models sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrModelsMessage {
    Open,
    Close,
    Download,
    /// The 250 ms look at the byte counter of the running download.
    Progress,
    /// Unfolds (`true`) or folds (`false`) the technical details.
    SetDetails(bool),
    /// Puts the folder of the models on the clipboard.
    CopyPath,
    /// Shows the folder of the models in the active panel and closes the card.
    ShowInPanel,
    /// Closes the card and asks whether the models are deleted.
    Delete,
    /// The download of the generation is done. Dropped when the card was
    /// closed or opened again meanwhile.
    Downloaded {
        generation: u64,
        result: Result<(), DownloadError>,
    },
}

/// Everything the card that asks for the AI model sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiModelMessage {
    Open,
    Close,
    /// Download, or continue where an earlier download stopped.
    Download,
    Stop,
    /// The 250 ms look at the byte counter of the running download: nothing to
    /// change, the redraw is the point.
    Progress,
    /// Writes the AI switch on and closes the card.
    TurnOn,
    /// Unfolds (`true`) or folds (`false`) the technical details.
    SetDetails(bool),
    /// Puts the folder of the model on the clipboard.
    CopyPath,
    /// Puts the checksum of the model file on the clipboard.
    CopyChecksum,
    /// Shows the folder of the model in the active panel and closes the card.
    ShowInPanel,
    /// Closes the card and asks whether the model is deleted.
    Delete,
    /// The download of the generation has ended. Dropped when the card was
    /// closed or opened again meanwhile.
    Downloaded {
        generation: u64,
        result: Result<(), AiDownloadError>,
    },
}

/// Everything the settings send to `update`: the messages of its pages.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Settings(SettingsMessage),
    KeyBindings(KeyBindingsMessage),
    ThemeFetch(ThemeFetchMessage),
    OcrModels(OcrModelsMessage),
    AiModel(AiModelMessage),
}
