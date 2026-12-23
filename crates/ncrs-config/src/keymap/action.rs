use super::*;
use crate::commands::{
    Command, CommandGroup, MenuPlace,
    Submenu::{Favourites, HermesReview, HermesSetup, Places},
};
use ncrs_i18n::FuturamaName;

/// Defines `KeyAction` from one row per action: its config name, where it
/// works, its command (`[]` for cursor and tag movement, which is not something
/// to look up by name; else group, place in the menu and text) and its built-in
/// keys, in the order that decides which one a label shows. The sections of a
/// menu are in the order the menu shows them.
macro_rules! key_actions {
    ($($variant:ident, $name:literal, $reach:ident, $command:tt, [$($key:literal),*];)+) => {
        /// Something a key can do. The name is what `[keys]` calls it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum KeyAction {
            $($variant),+
        }

        impl KeyAction {
            /// Every action, in the order of this list.
            pub const ALL: &'static [KeyAction] = &[$(Self::$variant),+];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }

            fn reach(self) -> Reach {
                match self {
                    $(Self::$variant => Reach::$reach),+
                }
            }

            pub(in crate::keymap) fn default_keys(self) -> &'static [&'static str] {
                match self {
                    $(Self::$variant => &[$($key),*]),+
                }
            }

            pub fn command(self) -> Option<Command> {
                match self {
                    $(Self::$variant => key_actions!(@command self, $command)),+
                }
            }
        }
    };
    (@command $action:expr, []) => {
        None
    };
    (@command $action:expr, [$group:ident, $menu:expr, $label:ident $(, $themed:ident)?]) => {
        Some(Command {
            action: $action,
            group: CommandGroup::$group,
            label: Msg::$label,
            theme_name: key_actions!(@theme $label $($themed)?),
            menu: $menu,
        })
    };
    (@theme $label:ident) => {
        None
    };
    (@theme $label:ident themed) => {
        Some(FuturamaName::$label)
    };
}

/// Short for the rows below.
const fn at(section: u8) -> MenuPlace {
    MenuPlace::section(section)
}

key_actions! {
    // Not a bare Q: that letter belongs to type-ahead. F10 is the classic
    // dual-panel convention.
    Quit, "quit", Both, [File, at(5), ActionQuit], ["primary+q", "f10"];
    GoUp, "go_up", PanelOnly, [Go, at(0), ActionGoUp], ["backspace"];
    Open, "open", PanelOnly, [File, at(0), ActionOpen], ["enter"];
    SwitchPanel, "switch_panel", Both, [Go, at(0), ActionSwitchPanel], ["tab"];
    // Tab (and Shift+Tab, which falls back to it) stays inside the shown
    // tab; Ctrl+Tab walks the open tabs: panels, then the pages. Ctrl, not
    // Cmd: Cmd+Tab is the application switcher on a Mac.
    NextTab, "next_tab", Both, [Go, at(1), ActionNextTab], ["ctrl+tab"];
    PreviousTab, "previous_tab", Both, [Go, at(1), ActionPreviousTab], ["ctrl+shift+tab"];
    // The arrows pick a panel when the panels have the keys; the text
    // fields keep them for the caret.
    ActivateLeftPanel, "activate_left_panel", PanelOnly, [Go, at(1), ActionActivateLeftPanel], ["left"];
    ActivateRightPanel, "activate_right_panel", PanelOnly, [Go, at(1), ActionActivateRightPanel], ["right"];
    SwitchLanguage, "switch_language", Both, [View, at(2), ActionSwitchLanguage], ["f9"];
    ToggleTag, "toggle_tag", Both, [Edit, at(0), ActionToggleTag, themed], ["insert", "space"];
    TagDown, "tag_down", Both, [], ["shift+down"];
    TagUp, "tag_up", Both, [], ["shift+up"];
    TagAll, "tag_all", Both, [Edit, at(0), ActionTagAll, themed], ["*", "primary+a"];
    ClearTags, "clear_tags", Both, [Edit, at(0), ActionClearTags, themed], ["ctrl+*"];
    AbortJob, "abort_job", Both, [File, at(4), ActionAbortJob], [];
    ShowProgress, "show_progress", PanelOnly, [File, at(4), ActionShowProgress], [];
    // J for jobs. Cmd+Shift+J belongs to the Git and Repos tabs.
    ShowQueue, "show_queue", PanelOnly, [File, at(4).dialog(), ActionShowQueue], ["primary+alt+j"];
    // In the copy dialog, the conflict question and the progress mask.
    TransferNextPolicy, "transfer_next_policy", PanelOnly, [File, at(4), ActionTransferNextPolicy], ["alt+p"];
    TransferToggleLists, "transfer_toggle_lists", PanelOnly, [File, at(4), ActionTransferToggleLists], ["alt+l"];
    // Option+Cmd+C on a Mac, Ctrl+Alt+C elsewhere.
    CopyPath, "copy_path", PanelOnly, [Edit, at(1), ActionCopyPath], ["primary+alt+c"];
    // Ctrl+Cmd+C on a Mac, Ctrl+Shift+C elsewhere (below).
    CopyName, "copy_name", PanelOnly, [Edit, at(1), ActionCopyName], [];
    // Cmd+C on a Mac, Ctrl+C elsewhere, as in the Finder and Explorer. A
    // Mac keeps Ctrl+C for stopping a job (`abort_job`); elsewhere Escape
    // stops it where free, else the cancel button in the progress line.
    CopyFiles, "copy_files", PanelOnly, [Edit, at(1), ActionCopyFiles], ["primary+c"];
    // The files, picture or text of the system clipboard go into the active
    // panel.
    Paste, "paste", PanelOnly, [Edit, at(1), ActionPaste], ["primary+v"];
    View, "view", Both, [File, at(0), ActionView], ["f3"];
    Edit, "edit", Both, [File, at(0), ActionEdit], ["f4"];
    // Cmd+Option+T (Ctrl+Alt+T elsewhere, the usual "open a terminal" key
    // of Linux desktops). Not advertised: the header has no room.
    OpenTerminal, "open_terminal", PanelOnly, [File, at(0), ActionOpenTerminal], ["primary+alt+t"];
    Copy, "copy", Both, [File, at(1), ActionCopy], ["f5"];
    Move, "move", Both, [File, at(1), ActionMove], ["f6"];
    Rename, "rename", PanelOnly, [File, at(1).dialog(), ActionRename], ["shift+f6"];
    Delete, "delete", Both, [File, at(3), ActionDelete, themed], ["f8"];
    // Not advertised: the header has no room, and a key that deletes for
    // good should be found in the help, not stumbled over.
    DeletePermanently, "delete_permanently", Both, [File, at(3), ActionDeletePermanently], ["shift+f8"];
    Trash, "trash", PanelOnly, [File, at(3), ActionTrash, themed], [];
    // Puts back what F8 just moved to the trash, as the Finder and Explorer
    // undo a delete.
    RestoreLastDeletion, "restore_last_deletion", PanelOnly, [Edit, at(2), ActionRestoreLastDeletion, themed], ["primary+z"];
    UndoRename, "undo_rename", PanelOnly, [Edit, at(2), ActionUndoRename], [];
    CompareFolders, "compare_folders", PanelOnly, [View, at(1).dialog(), ActionCompareFolders], [];
    OpenTrashInFinder, "open_trash_in_finder", PanelOnly, [File, at(3), ActionOpenTrashInFinder], [];
    Mkdir, "mkdir", PanelOnly, [File, at(1).dialog(), ActionMkdir], ["f7"];
    // The classic Shift+F4: edit a new file.
    NewFile, "new_file", PanelOnly, [File, at(1).dialog(), ActionNewFile], ["shift+f4"];
    // Alt+F5 packs into an archive, as in classic dual-panel file managers.
    Pack, "pack", PanelOnly, [File, at(2).dialog(), ActionPack, themed], ["alt+f5"];
    ExtractHere, "extract_here", PanelOnly, [File, at(2), ActionExtractHere], [];
    // Not bare Alt+R: that is the regex toggle of the search.
    Permissions, "permissions", PanelOnly, [File, at(2).dialog(), ActionPermissions], ["primary+alt+r"];
    // Alt (Option on macOS) with F1 or F2 picks the drive of the left or
    // right panel, as in classic dual-panel file managers. Not advertised:
    // the bar shows bare keys only.
    DriveMenuLeft, "drive_menu_left", PanelOnly, [Go, at(3).within(Places), ActionDriveMenuLeft, themed], ["alt+f1"];
    DriveMenuRight, "drive_menu_right", PanelOnly, [Go, at(3).within(Places), ActionDriveMenuRight, themed], ["alt+f2"];
    // Alt+Left and Alt+Right walk the panel's folders back and forward, as
    // in a browser.
    HistoryBack, "history_back", PanelOnly, [Go, at(0), ActionHistoryBack], ["alt+left"];
    HistoryForward, "history_forward", PanelOnly, [Go, at(0), ActionHistoryForward], ["alt+right"];
    // Bookmarks the folder, as in a browser.
    AddFavourite, "add_favourite", PanelOnly, [Go, at(3).within(Favourites), ActionAddFavourite], ["primary+d"];
    RemoveFavourite, "remove_favourite", PanelOnly, [Go, at(3).within(Favourites), ActionRemoveFavourite], [];
    Favourites, "favourites", PanelOnly, [Go, at(3).dialog().within(Favourites), ActionFavourites], [];
    OpenFavourite1, "open_favourite_1", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite1], ["primary+1"];
    OpenFavourite2, "open_favourite_2", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite2], ["primary+2"];
    OpenFavourite3, "open_favourite_3", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite3], ["primary+3"];
    OpenFavourite4, "open_favourite_4", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite4], ["primary+4"];
    OpenFavourite5, "open_favourite_5", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite5], ["primary+5"];
    OpenFavourite6, "open_favourite_6", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite6], ["primary+6"];
    OpenFavourite7, "open_favourite_7", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite7], ["primary+7"];
    OpenFavourite8, "open_favourite_8", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite8], ["primary+8"];
    OpenFavourite9, "open_favourite_9", PanelOnly, [Go, at(3).within(Favourites), ActionOpenFavourite9], ["primary+9"];
    // Total Commander's numpad keys; the dialog starts with `*.*`.
    TagByPattern, "tag_by_pattern", PanelOnly, [Edit, at(0).dialog(), ActionTagByPattern], ["plus"];
    UntagByPattern, "untag_by_pattern", PanelOnly, [Edit, at(0).dialog(), ActionUntagByPattern], ["-"];
    GoToPath, "go_to_path", PanelOnly, [Go, at(0), ActionGoToPath], ["primary+g"];
    // The sort keys differ per platform (`sort_binding`).
    SortByName, "sort_by_name", PanelOnly, [View, at(0), ActionSortByName], [];
    SortByModified, "sort_by_modified", PanelOnly, [View, at(0), ActionSortByModified], [];
    SortBySize, "sort_by_size", PanelOnly, [View, at(0), ActionSortBySize], [];
    ComputeFolderSizes, "compute_folder_sizes", PanelOnly, [View, at(0), ActionComputeFolderSizes], [];
    // Shift+F10 is the context menu key on Windows and Linux. Registered so
    // the exact chord wins over the fall-back to bare F10, which quits. The
    // menu key of a PC keyboard does what Shift+F10 does.
    ContextMenu, "context_menu", PanelOnly, [Edit, at(2), ActionContextMenu], ["shift+f10", "contextmenu"];
    CursorUp, "cursor_up", PanelOnly, [], ["up"];
    CursorDown, "cursor_down", PanelOnly, [], ["down"];
    // Cmd+Up/Down page on a Mac, where there is no PageUp key; `primary` is
    // Ctrl elsewhere.
    PageUp, "page_up", PanelOnly, [], ["pageup", "primary+up"];
    PageDown, "page_down", PanelOnly, [], ["pagedown", "primary+down"];
    First, "first", PanelOnly, [], ["home"];
    Last, "last", PanelOnly, [], ["end"];
    // Alt+F7 is the classic file search key; Cmd+Shift+F (Ctrl+Shift+F
    // elsewhere) is VS Code's search in files.
    Search, "search", Both, [Search, at(0), ActionSearch, themed], ["alt+f7", "primary+shift+f"];
    // VS Code's Go to File.
    QuickOpen, "quick_open", PanelOnly, [Go, at(2), ActionQuickOpen, themed], ["primary+p"];
    CommandLine, "command_line", PanelOnly, [Go, at(2), ActionCommandLine], ["shift+f2"];
    // VS Code's Command Palette; F1 opens it there too.
    CommandPalette, "command_palette", Both, [Help, at(1).dialog(), ActionCommandPalette, themed], ["primary+shift+p", "f1"];
    FilingStatus, "filing_status", PanelOnly, [Hermes, at(1).within(HermesReview), ActionFilingStatus, themed], ["primary+shift+d"];
    // B for bureaucratic regulations.
    Rules, "rules", PanelOnly, [Hermes, at(1), ActionRules, themed], ["primary+shift+b"];
    // H for Hermes.
    HermesProcessAgain, "hermes_process_again", PanelOnly, [Hermes, at(0), ActionHermesProcessAgain], ["primary+shift+h"];
    HermesFileOnce, "hermes_file_once", PanelOnly, [Hermes, at(0), ActionHermesFileOnce], [];
    WatchSource, "watch_source", PanelOnly, [Hermes, at(0), ActionWatchSource], [];
    AddTarget, "add_target", PanelOnly, [Hermes, at(0), ActionAddTarget], [];
    HermesExclude, "hermes_exclude", PanelOnly, [Hermes, at(0), ActionHermesExclude], [];
    HermesInspect, "hermes_inspect", PanelOnly, [Hermes, at(1).within(HermesReview), ActionHermesInspect], [];
    // A for abfragen.
    SavedQueries, "saved_queries", PanelOnly, [Hermes, at(1).within(HermesReview), ActionSavedQueries, themed], ["primary+shift+a"];
    Notes, "notes", PanelOnly, [Go, at(2), ActionNotes], [];
    // N for note.
    NoteOnFile, "note_on_file", PanelOnly, [File, at(2), ActionNoteOnFile], ["primary+shift+n"];
    // M for mail.
    SendByMail, "send_by_mail", PanelOnly, [File, at(1).dialog(), ActionSendByMail], ["primary+shift+m"];
    // G for Git.
    GitView, "git_view", PanelOnly, [File, at(2), ActionGitView], ["primary+shift+g"];
    // The history and the blame of the file under the cursor; the Git tab
    // has the same keys for the file it shows.
    GitFileHistory, "git_file_history", PanelOnly, [File, at(2), ActionGitFileHistory], ["primary+y"];
    GitFileBlame, "git_file_blame", PanelOnly, [File, at(2), ActionGitFileBlame], ["primary+i"];
    // K for the keep of projects.
    Repos, "repos", PanelOnly, [Go, at(2), ActionRepos], ["primary+shift+k"];
    // P for the place that is freed.
    Space, "space", PanelOnly, [Go, at(2), ActionSpace], ["primary+alt+p"];
    Mail, "mail", PanelOnly, [Go, at(2), ActionMail], ["primary+alt+m"];
    SearchDocuments, "search_documents", PanelOnly, [Hermes, at(0), ActionSearchDocuments, themed], [];
    FetchTheme, "fetch_theme", PanelOnly, [View, at(2).dialog(), ActionFetchTheme], [];
    // The usual key for preferences.
    Settings, "settings", PanelOnly, [View, at(3), ActionSettings], ["primary+,"];
    SystemMonitor, "system_monitor", Both, [View, at(3), ActionSystemMonitor], ["f12"];
    // K for keys.
    KeyBindings, "key_bindings", PanelOnly, [View, at(3).dialog(), ActionKeyBindings], ["primary+k"];
    About, "about", PanelOnly, [Help, at(0), ActionAbout, themed], [];
    DownloadOcrModels, "download_ocr_models", PanelOnly, [Hermes, at(1).dialog().within(HermesSetup), ActionDownloadOcrModels], [];
    DownloadAiModel, "download_ai_model", PanelOnly, [Hermes, at(1).dialog().within(HermesSetup), ActionDownloadAiModel, themed], [];
    GrantFolderAccess, "grant_folder_access", PanelOnly, [File, at(4).dialog(), ActionGrantFolderAccess], [];
    OpenPrivacySettings, "open_privacy_settings", PanelOnly, [File, at(4), ActionOpenPrivacySettings], [];
    ConnectServer, "connect_server", PanelOnly, [Go, at(3).dialog().within(Places), ActionConnectServer, themed], [];
    DisconnectServer, "disconnect_server", PanelOnly, [Go, at(3).within(Places), ActionDisconnectServer, themed], [];
    // The toggles of the search fields, as in VS Code. On a Mac Option types
    // other characters, so these are only found through the physical key.
    SearchCase, "search_case", SearchOnly, [Search, at(1).toggle(), ActionSearchCase], ["alt+c"];
    SearchWholeWord, "search_whole_word", SearchOnly, [Search, at(1).toggle(), ActionSearchWholeWord], ["alt+w"];
    SearchRegex, "search_regex", SearchOnly, [Search, at(1).toggle(), ActionSearchRegex], ["alt+r"];
    SearchMoreFilters, "search_more_filters", SearchOnly, [Search, at(1).toggle(), ActionSearchMoreFilters], ["alt+f"];
    OpenHitsLeft, "open_hits_left", SearchOnly, [Search, at(2), ActionOpenHitsLeft], [];
    OpenHitsRight, "open_hits_right", SearchOnly, [Search, at(2), ActionOpenHitsRight], [];
    FileListTagsToggle, "file_list_tags_toggle", PanelOnly, [View, at(1).toggle(), ActionFileListTagsToggle], [];
    FileListTagsChoose, "file_list_tags_choose", PanelOnly, [View, at(1).dialog(), ActionFileListTagsChoose], [];
}

/// An area of the window with its own keys: the panels, or the search view
/// that hides them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyScope {
    Panel,
    Search,
}

/// Where an action can be triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    PanelOnly,
    SearchOnly,
    Both,
}

/// Two actions may share a key only when they have no area in common, so one
/// press never triggers two actions that are active at the same time.
pub fn shares_a_scope(first: KeyAction, second: KeyAction) -> bool {
    [KeyScope::Panel, KeyScope::Search]
        .into_iter()
        .any(|scope| first.works_in(scope) && second.works_in(scope))
}

/// Keys of the search view that no configured chord can take: the search
/// handles them itself, and a search-only action on one would steal it.
pub fn is_fixed_in_search(binding: &Binding) -> bool {
    use key::Named::*;
    let Key::Named(named) = &binding.key else {
        return false;
    };
    (binding.modifiers - Modifiers::SHIFT).is_empty()
        && matches!(
            named,
            Enter | ArrowUp | ArrowDown | ArrowLeft | ArrowRight | PageUp | PageDown | Home | End
        )
}

impl KeyAction {
    /// Whether the action can be triggered in `scope`.
    pub fn works_in(self, scope: KeyScope) -> bool {
        match self.reach() {
            Reach::Both => true,
            Reach::PanelOnly => scope == KeyScope::Panel,
            Reach::SearchOnly => scope == KeyScope::Search,
        }
    }

    /// Keys that became defaults after a config could already have given them
    /// to another action: bare F2 in 0.6, Shift+F4, the history keys and
    /// primary+D in 0.7, primary+K in 0.8, primary+C (`copy_files`) and primary+Z
    /// (`restore_last_deletion`) after 1.0, Shift+F6 (`rename`) after 1.2, F12 (`system_monitor`) after the 0.7.0 example config, Ctrl+Tab and the left and right arrows (`next_tab`, `previous_tab`, `activate_left_panel`, `activate_right_panel`) after 1.2.
    /// Such a config keeps working: its binding wins over the built-in one,
    /// and the action keeps its other keys.
    pub fn yields_its_built_in_key(self) -> bool {
        matches!(
            self,
            Self::CommandLine
                | Self::CommandPalette
                | Self::NewFile
                | Self::Rename
                | Self::HistoryBack
                | Self::HistoryForward
                | Self::AddFavourite
                | Self::KeyBindings
                | Self::CopyFiles
                | Self::RestoreLastDeletion
                | Self::SystemMonitor
                | Self::NextTab
                | Self::PreviousTab
                | Self::ActivateLeftPanel
                | Self::ActivateRightPanel
        )
    }

    /// The action works on the file under the cursor and only means something
    /// while the Hermes column is up.
    pub fn acts_on_hermes_file(self) -> bool {
        matches!(
            self,
            Self::HermesProcessAgain
                | Self::HermesFileOnce
                | Self::WatchSource
                | Self::AddTarget
                | Self::HermesExclude
                | Self::HermesInspect
        )
    }

    /// The action sets up where files come from or go to, which works before
    /// any folder is configured.
    pub fn sets_up_sorting(self) -> bool {
        matches!(self, Self::WatchSource | Self::AddTarget)
    }

    /// Whether this build offers the action. A build that can open every
    /// folder has nothing to grant, and macOS reads scans with its own text
    /// recognition, so the command list and the shortcuts dialog do not show
    /// either. The action itself stays, so a config that binds it still loads.
    pub fn is_offered(self) -> bool {
        self.is_offered_where(system_reads_scans())
    }

    fn is_offered_where(self, system_reads_scans: bool) -> bool {
        match self {
            Self::GrantFolderAccess => ncrs_fs::sandbox_active(),
            // Full Disk Access does not reach into the sandbox.
            Self::OpenPrivacySettings => cfg!(target_os = "macos") && !ncrs_fs::sandbox_active(),
            Self::DownloadOcrModels => !system_reads_scans,
            Self::OpenTrashInFinder => cfg!(target_os = "macos"),
            Self::SearchDocuments => false,
            _ => true,
        }
    }

    /// Whether the action may run while the trash hides the active panel: it takes neither the
    /// hidden rows nor changes what the panel shows unseen. A new action is refused until it is
    /// listed here.
    pub fn allowed_over_trash(self) -> bool {
        matches!(
            self,
            Self::Quit
                | Self::SwitchPanel
                | Self::NextTab
                | Self::PreviousTab
                | Self::ActivateLeftPanel
                | Self::ActivateRightPanel
                | Self::SwitchLanguage
                | Self::AbortJob
                | Self::ShowProgress
                | Self::ShowQueue
                | Self::TransferNextPolicy
                | Self::TransferToggleLists
                | Self::Trash
                | Self::RestoreLastDeletion
                | Self::UndoRename
                | Self::CompareFolders
                | Self::OpenTrashInFinder
                | Self::DriveMenuLeft
                | Self::DriveMenuRight
                | Self::Favourites
                | Self::OpenFavourite1
                | Self::OpenFavourite2
                | Self::OpenFavourite3
                | Self::OpenFavourite4
                | Self::OpenFavourite5
                | Self::OpenFavourite6
                | Self::OpenFavourite7
                | Self::OpenFavourite8
                | Self::OpenFavourite9
                | Self::Search
                | Self::SearchDocuments
                | Self::QuickOpen
                | Self::CommandLine
                | Self::CommandPalette
                | Self::FilingStatus
                | Self::Rules
                | Self::SavedQueries
                | Self::Notes
                | Self::Repos
                | Self::Space
                | Self::Mail
                | Self::FetchTheme
                | Self::Settings
                | Self::SystemMonitor
                | Self::KeyBindings
                | Self::About
                | Self::DownloadOcrModels
                | Self::DownloadAiModel
                | Self::GrantFolderAccess
                | Self::OpenPrivacySettings
                | Self::ConnectServer
                | Self::DisconnectServer
                | Self::SearchCase
                | Self::SearchWholeWord
                | Self::SearchRegex
                | Self::SearchMoreFilters
                | Self::OpenHitsLeft
                | Self::OpenHitsRight
                | Self::FileListTagsToggle
                | Self::FileListTagsChoose
        )
    }

    /// Whether a panel inside an archive may run the action. Only what takes
    /// neither the panel's path nor its selection as input for writing,
    /// launching, the config or Hermes; viewing is the exception, as it works
    /// on a copy, and so are copying in and deleting, which rewrite the
    /// archive. No catch-all arm: a new action has to be decided.
    #[cfg(any(test, feature = "test-support"))]
    pub fn allowed_in_archive(self) -> bool {
        match self {
            Self::Quit
            | Self::GoUp
            | Self::Open
            | Self::SwitchPanel
            | Self::NextTab
            | Self::PreviousTab
            | Self::ActivateLeftPanel
            | Self::ActivateRightPanel
            | Self::SwitchLanguage
            | Self::SystemMonitor
            | Self::ToggleTag
            | Self::TagDown
            | Self::TagUp
            | Self::TagAll
            | Self::ClearTags
            | Self::AbortJob
            | Self::ShowProgress
            | Self::ShowQueue
            | Self::TransferNextPolicy
            | Self::TransferToggleLists
            | Self::CopyPath
            | Self::CopyName
            | Self::CopyFiles
            | Self::Trash
            | Self::RestoreLastDeletion
            | Self::UndoRename
            | Self::CompareFolders
            | Self::OpenTrashInFinder
            | Self::Paste
            | Self::Copy
            | Self::DriveMenuLeft
            | Self::DriveMenuRight
            | Self::HistoryBack
            | Self::HistoryForward
            | Self::Favourites
            | Self::OpenFavourite1
            | Self::OpenFavourite2
            | Self::OpenFavourite3
            | Self::OpenFavourite4
            | Self::OpenFavourite5
            | Self::OpenFavourite6
            | Self::OpenFavourite7
            | Self::OpenFavourite8
            | Self::OpenFavourite9
            | Self::TagByPattern
            | Self::UntagByPattern
            | Self::GoToPath
            | Self::SortByName
            | Self::SortByModified
            | Self::SortBySize
            | Self::ContextMenu
            | Self::CursorUp
            | Self::CursorDown
            | Self::PageUp
            | Self::PageDown
            | Self::First
            | Self::Last
            | Self::CommandLine
            | Self::CommandPalette
            | Self::FilingStatus
            | Self::Rules
            | Self::SavedQueries
            | Self::Notes
            | Self::Repos
            | Self::Space
            | Self::Mail
            | Self::FileListTagsToggle
            | Self::FileListTagsChoose
            | Self::FetchTheme
            | Self::Settings
            | Self::KeyBindings
            | Self::About
            | Self::DownloadOcrModels
            | Self::DownloadAiModel
            | Self::GrantFolderAccess
            | Self::OpenPrivacySettings
            | Self::ConnectServer
            | Self::DisconnectServer
            | Self::SearchCase
            | Self::SearchWholeWord
            | Self::SearchRegex
            | Self::SearchMoreFilters
            | Self::OpenHitsLeft
            | Self::OpenHitsRight
            | Self::Delete
            | Self::DeletePermanently
            | Self::View => true,
            Self::Edit
            | Self::OpenTerminal
            | Self::Move
            | Self::Rename
            | Self::Mkdir
            | Self::NewFile
            | Self::Pack
            | Self::ExtractHere
            | Self::Permissions
            | Self::ComputeFolderSizes
            | Self::AddFavourite
            | Self::NoteOnFile
            | Self::SendByMail
            | Self::GitView
            | Self::GitFileHistory
            | Self::GitFileBlame
            | Self::RemoveFavourite
            | Self::Search
            | Self::SearchDocuments
            | Self::QuickOpen
            | Self::HermesProcessAgain
            | Self::HermesFileOnce
            | Self::WatchSource
            | Self::AddTarget
            | Self::HermesExclude
            | Self::HermesInspect => false,
        }
    }

    /// Whether a panel on an SFTP server may run the action. It is what an
    /// archive allows, less the command line, which runs on this computer, and
    /// plus the actions that connect and disconnect and renaming, which SFTP does itself. No catch-all arm: a new
    /// action has to be decided.
    #[cfg(any(test, feature = "test-support"))]
    pub fn allowed_on_server(self) -> bool {
        match self {
            Self::CommandLine => false,
            Self::Quit
            | Self::SystemMonitor
            | Self::GoUp
            | Self::Open
            | Self::SwitchPanel
            | Self::NextTab
            | Self::PreviousTab
            | Self::ActivateLeftPanel
            | Self::ActivateRightPanel
            | Self::SwitchLanguage
            | Self::ToggleTag
            | Self::TagDown
            | Self::TagUp
            | Self::TagAll
            | Self::ClearTags
            | Self::AbortJob
            | Self::ShowProgress
            | Self::ShowQueue
            | Self::TransferNextPolicy
            | Self::TransferToggleLists
            | Self::CopyPath
            | Self::CopyName
            | Self::CopyFiles
            | Self::Trash
            | Self::RestoreLastDeletion
            | Self::UndoRename
            | Self::CompareFolders
            | Self::OpenTrashInFinder
            | Self::Paste
            | Self::DriveMenuLeft
            | Self::DriveMenuRight
            | Self::HistoryBack
            | Self::HistoryForward
            | Self::Favourites
            | Self::OpenFavourite1
            | Self::OpenFavourite2
            | Self::OpenFavourite3
            | Self::OpenFavourite4
            | Self::OpenFavourite5
            | Self::OpenFavourite6
            | Self::OpenFavourite7
            | Self::OpenFavourite8
            | Self::OpenFavourite9
            | Self::TagByPattern
            | Self::UntagByPattern
            | Self::GoToPath
            | Self::SortByName
            | Self::SortByModified
            | Self::SortBySize
            | Self::ContextMenu
            | Self::CursorUp
            | Self::CursorDown
            | Self::PageUp
            | Self::PageDown
            | Self::First
            | Self::Last
            | Self::CommandPalette
            | Self::FilingStatus
            | Self::Rules
            | Self::SavedQueries
            | Self::Notes
            | Self::Repos
            | Self::Space
            | Self::Mail
            | Self::FileListTagsToggle
            | Self::FileListTagsChoose
            | Self::FetchTheme
            | Self::Settings
            | Self::KeyBindings
            | Self::About
            | Self::DownloadOcrModels
            | Self::DownloadAiModel
            | Self::GrantFolderAccess
            | Self::OpenPrivacySettings
            | Self::ConnectServer
            | Self::DisconnectServer
            | Self::SearchCase
            | Self::SearchWholeWord
            | Self::SearchRegex
            | Self::SearchMoreFilters
            | Self::OpenHitsLeft
            | Self::OpenHitsRight
            | Self::Rename
            | Self::View
            | Self::Copy => true,
            Self::Edit
            | Self::OpenTerminal
            | Self::Move
            | Self::Delete
            | Self::DeletePermanently
            | Self::Mkdir
            | Self::NewFile
            | Self::Pack
            | Self::ExtractHere
            | Self::Permissions
            | Self::ComputeFolderSizes
            | Self::AddFavourite
            | Self::NoteOnFile
            | Self::SendByMail
            | Self::GitView
            | Self::GitFileHistory
            | Self::GitFileBlame
            | Self::RemoveFavourite
            | Self::Search
            | Self::SearchDocuments
            | Self::QuickOpen
            | Self::HermesProcessAgain
            | Self::HermesFileOnce
            | Self::WatchSource
            | Self::AddTarget
            | Self::HermesExclude
            | Self::HermesInspect => false,
        }
    }

    /// The translated hint the header shows. `None` for actions that are bound
    /// but not advertised, like the arrow keys: the header has room for five
    /// or six hints, not twenty.
    pub fn hint(self) -> Option<Msg> {
        match self {
            Self::CommandPalette => Some(Msg::ShortcutCommands),
            Self::Quit => Some(Msg::ShortcutQuit),
            Self::SwitchLanguage => Some(Msg::ShortcutSwitchLanguage),
            Self::View => Some(Msg::ShortcutView),
            Self::Edit => Some(Msg::ShortcutEdit),
            Self::Copy => Some(Msg::ShortcutCopy),
            Self::Move => Some(Msg::ShortcutMove),
            Self::Delete => Some(Msg::ShortcutDelete),
            Self::Mkdir => Some(Msg::ShortcutMkdir),
            _ => None,
        }
    }
}

/// macOS reads scans with its own text recognition, so there is nothing to
/// download there. Tests behave like the other systems, so that snapshots do
/// not depend on the machine they run on.
pub const fn system_reads_scans() -> bool {
    cfg!(target_os = "macos") && !cfg!(any(test, feature = "test-support"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ocr_download_is_offered_only_where_the_system_does_not_read_scans() {
        assert!(KeyAction::DownloadOcrModels.is_offered_where(false));
        assert!(!KeyAction::DownloadOcrModels.is_offered_where(true));
        assert!(KeyAction::Quit.is_offered_where(true));
    }

    #[test]
    fn the_platz_tab_opens_on_command_alt_p_and_no_other_action_has_that_key() {
        for platform in KeyPlatform::ALL {
            let command = if platform.is_mac() {
                Modifiers::LOGO
            } else {
                Modifiers::CTRL
            };
            let taken: Vec<KeyAction> = default_bindings_for(platform)
                .into_iter()
                .filter(|(_, binding)| {
                    *binding
                        == Binding::with_modifiers(
                            Key::Character("p".into()),
                            Modifiers::ALT | command,
                        )
                })
                .map(|(action, _)| action)
                .collect();
            assert_eq!(taken, vec![KeyAction::Space]);
        }
    }
}
