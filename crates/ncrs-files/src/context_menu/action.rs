//! The entries of the context menu and which groups they sit in.

use ncrs_i18n::Msg;

/// What an entry does. Each one is exactly the message its key sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextAction {
    Open,
    /// Only on an app bundle in a local folder: enters it as a folder.
    ShowPackageContents,
    View,
    Edit,
    /// Not in the menu of a list of hits or of the search results: they have
    /// no folder of their own.
    OpenTerminal,
    Copy,
    Move,
    Rename,
    /// Not in the menu of a hit list or of the search results.
    Permissions,
    NewFolder,
    CopyPath,
    CopyName,
    ComputeFolderSizes,
    CompareFolders,
    /// Only for a file inside a Git repository: the commits that changed it.
    GitHistory,
    /// Only for a file inside a Git repository: the commit of each line.
    GitBlame,
    /// Only inside a Git repository.
    GitView,
    /// Only for a folder that is not a favourite yet.
    AddFavourite,
    /// Only for a folder that is a favourite.
    RemoveFavourite,
    Trash,
    DeletePermanently,
    /// Only in the menu of a search-hit list.
    ShowOnOtherSide,
    /// Only in the menu of a search-hit list.
    RemoveFromList,
    /// Only for a file: the note that belongs to it.
    NoteOnFile,
    /// Only on archive files: unpacks them next to themselves.
    ExtractHere,
    Pack,
    /// Only for a file that came from a mail: shows that mail.
    MailForFile,
    /// Sends the marked files by mail.
    SendByMail,
}

impl ContextAction {
    #[cfg(any(test, feature = "test-support"))]
    pub const ALL: [ContextAction; 28] = [
        ContextAction::Open,
        ContextAction::ShowPackageContents,
        ContextAction::View,
        ContextAction::Edit,
        ContextAction::OpenTerminal,
        ContextAction::Copy,
        ContextAction::Move,
        ContextAction::Rename,
        ContextAction::Permissions,
        ContextAction::NewFolder,
        ContextAction::CopyPath,
        ContextAction::CopyName,
        ContextAction::ComputeFolderSizes,
        ContextAction::CompareFolders,
        ContextAction::GitView,
        ContextAction::GitHistory,
        ContextAction::GitBlame,
        ContextAction::AddFavourite,
        ContextAction::RemoveFavourite,
        ContextAction::Trash,
        ContextAction::DeletePermanently,
        ContextAction::ShowOnOtherSide,
        ContextAction::RemoveFromList,
        ContextAction::NoteOnFile,
        ContextAction::ExtractHere,
        ContextAction::Pack,
        ContextAction::MailForFile,
        ContextAction::SendByMail,
    ];

    /// Whether a panel inside an archive may run the entry; see
    /// `KeyAction::allowed_in_archive`.
    pub fn allowed_in_archive(self) -> bool {
        match self {
            ContextAction::Open
            | ContextAction::Copy
            | ContextAction::CopyPath
            | ContextAction::CopyName
            | ContextAction::Trash
            | ContextAction::DeletePermanently
            | ContextAction::View
            | ContextAction::CompareFolders
            // Only a hit list offers these, and that is neither.
            | ContextAction::ShowOnOtherSide
            | ContextAction::RemoveFromList => true,
            ContextAction::Edit
            | ContextAction::ShowPackageContents
            | ContextAction::OpenTerminal
            | ContextAction::Move
            | ContextAction::Rename
            | ContextAction::Permissions
            | ContextAction::NewFolder
            | ContextAction::AddFavourite
            | ContextAction::RemoveFavourite
            | ContextAction::NoteOnFile
            | ContextAction::ExtractHere
            | ContextAction::Pack
            | ContextAction::MailForFile
            | ContextAction::SendByMail
            | ContextAction::GitView
            | ContextAction::GitHistory
            | ContextAction::GitBlame
            | ContextAction::ComputeFolderSizes => false,
        }
    }

    /// Whether a panel on an SFTP server may run the entry. See
    /// `KeyAction::allowed_on_server`.
    pub fn allowed_on_server(self) -> bool {
        match self {
            ContextAction::Open
            | ContextAction::Copy
            | ContextAction::CopyPath
            | ContextAction::CopyName
            | ContextAction::View
            | ContextAction::CompareFolders
            | ContextAction::Rename
            | ContextAction::ShowOnOtherSide
            | ContextAction::RemoveFromList => true,
            ContextAction::Edit
            | ContextAction::ShowPackageContents
            | ContextAction::OpenTerminal
            | ContextAction::Move
            | ContextAction::Permissions
            | ContextAction::NewFolder
            | ContextAction::ComputeFolderSizes
            | ContextAction::AddFavourite
            | ContextAction::RemoveFavourite
            | ContextAction::Trash
            | ContextAction::NoteOnFile
            | ContextAction::ExtractHere
            | ContextAction::Pack
            | ContextAction::MailForFile
            | ContextAction::SendByMail
            | ContextAction::GitView
            | ContextAction::GitHistory
            | ContextAction::GitBlame
            | ContextAction::DeletePermanently => false,
        }
    }

    /// The grey line beside the entry inside a submenu that says what it is for.
    pub fn note(self) -> Option<Msg> {
        match self {
            ContextAction::GitHistory => Some(Msg::ContextMenuNoteGitHistory),
            ContextAction::GitBlame => Some(Msg::ContextMenuNoteGitBlame),
            ContextAction::Permissions => Some(Msg::ContextMenuNotePermissions),
            ContextAction::ComputeFolderSizes => Some(Msg::ContextMenuNoteFolderSizes),
            ContextAction::Open
            | ContextAction::ShowPackageContents
            | ContextAction::View
            | ContextAction::Edit
            | ContextAction::OpenTerminal
            | ContextAction::Copy
            | ContextAction::Move
            | ContextAction::Rename
            | ContextAction::NewFolder
            | ContextAction::CopyPath
            | ContextAction::CopyName
            | ContextAction::CompareFolders
            | ContextAction::GitView
            | ContextAction::AddFavourite
            | ContextAction::RemoveFavourite
            | ContextAction::Trash
            | ContextAction::DeletePermanently
            | ContextAction::ShowOnOtherSide
            | ContextAction::RemoveFromList
            | ContextAction::NoteOnFile
            | ContextAction::ExtractHere
            | ContextAction::Pack
            | ContextAction::MailForFile
            | ContextAction::SendByMail => None,
        }
    }

    pub fn label(self) -> Msg {
        match self {
            ContextAction::Open => Msg::ContextMenuOpen,
            ContextAction::ShowPackageContents => Msg::ContextMenuShowPackageContents,
            ContextAction::View => Msg::ContextMenuView,
            ContextAction::Edit => Msg::ContextMenuEdit,
            ContextAction::OpenTerminal => Msg::ContextMenuOpenTerminal,
            ContextAction::Copy => Msg::ContextMenuCopy,
            ContextAction::Move => Msg::ContextMenuMove,
            ContextAction::Rename => Msg::ContextMenuRename,
            ContextAction::Permissions => Msg::ActionPermissions,
            ContextAction::NewFolder => Msg::ContextMenuNewFolder,
            ContextAction::CopyPath => Msg::ContextMenuCopyPath,
            ContextAction::CopyName => Msg::ContextMenuCopyName,
            ContextAction::ComputeFolderSizes => Msg::ContextMenuComputeFolderSizes,
            ContextAction::CompareFolders => Msg::ActionCompareFolders,
            ContextAction::GitView => Msg::ActionGitView,
            ContextAction::GitHistory => Msg::ContextMenuGitHistory,
            ContextAction::GitBlame => Msg::ContextMenuGitBlame,
            ContextAction::AddFavourite => Msg::ContextMenuAddFavourite,
            ContextAction::RemoveFavourite => Msg::ContextMenuRemoveFavourite,
            ContextAction::Trash if cfg!(target_os = "windows") => Msg::ContextMenuTrashWindows,
            ContextAction::Trash => Msg::ContextMenuTrash,
            ContextAction::DeletePermanently => Msg::ContextMenuDeletePermanently,
            ContextAction::ShowOnOtherSide => Msg::ContextMenuShowOnOtherSide,
            ContextAction::RemoveFromList => Msg::ContextMenuRemoveFromList,
            ContextAction::NoteOnFile => Msg::ActionNoteOnFile,
            ContextAction::ExtractHere => Msg::ContextMenuExtractHere,
            ContextAction::Pack => Msg::ContextMenuPack,
            ContextAction::MailForFile => Msg::ContextMenuMailForFile,
            ContextAction::SendByMail => Msg::ActionSendByMail,
        }
    }
}

/// The groups of the menu itself. The submenus (Git, Hermes, More) sit between
/// the last-but-one group and the group of the trash.
pub const GROUPS: [&[ContextAction]; 6] = [
    &[
        ContextAction::Open,
        ContextAction::ShowPackageContents,
        ContextAction::View,
        ContextAction::Edit,
        ContextAction::OpenTerminal,
    ],
    &[
        ContextAction::Copy,
        ContextAction::Move,
        ContextAction::Rename,
        ContextAction::NewFolder,
    ],
    &[
        ContextAction::MailForFile,
        ContextAction::SendByMail,
        ContextAction::ExtractHere,
        ContextAction::Pack,
        ContextAction::CopyPath,
        ContextAction::CopyName,
    ],
    &[
        ContextAction::CompareFolders,
        ContextAction::AddFavourite,
        ContextAction::RemoveFavourite,
    ],
    &[ContextAction::Trash],
    &[ContextAction::DeletePermanently],
];

/// The entries of the submenu "Git": only inside a Git repository.
pub const GIT_ENTRIES: &[ContextAction] = &[
    ContextAction::GitView,
    ContextAction::GitHistory,
    ContextAction::GitBlame,
];

/// The entries of the submenu "More": the rarely used ones.
pub const MORE_ENTRIES: &[ContextAction] = &[
    ContextAction::Permissions,
    ContextAction::NoteOnFile,
    ContextAction::ComputeFolderSizes,
];

/// The entries of the menu of a search-hit list: no new folder and no folder
/// sizes, but showing the file in its folder and taking it off the list.
pub const HIT_LIST_GROUPS: [&[ContextAction]; 6] = [
    &[
        ContextAction::Open,
        ContextAction::View,
        ContextAction::Edit,
    ],
    &[
        ContextAction::Copy,
        ContextAction::Move,
        ContextAction::Rename,
    ],
    &[
        ContextAction::ShowOnOtherSide,
        ContextAction::RemoveFromList,
    ],
    &[ContextAction::CopyPath, ContextAction::CopyName],
    &[ContextAction::Trash],
    &[ContextAction::DeletePermanently],
];

pub fn is_left_out_unless_enabled(action: ContextAction) -> bool {
    matches!(
        action,
        ContextAction::ShowPackageContents
            | ContextAction::ExtractHere
            | ContextAction::MailForFile
            | ContextAction::ComputeFolderSizes
            | ContextAction::GitView
            | ContextAction::GitHistory
            | ContextAction::GitBlame
    )
}
