//! The messages of the file operations.

use ncrs_fs::permissions::{ForFiles, ForFolders, Outcome as PermissionChanges};
use ncrs_fs::{RestoreError, TrashedItem};

use crate::prompt::PromptKind;
use crate::row_failure::RowFailure;
use crate::state::Transfer;
use crate::transfer::{Policy, Scan};
use ncrs_core::TransferKind;

/// What the dialog and its background work send the app.
#[derive(Debug, Clone, PartialEq)]
pub enum TransferDialogMessage {
    /// The scan of the selection is done. `None`: the thread died.
    Scanned {
        dialog: u64,
        scan: Option<Scan>,
    },
    /// The names the target already has, for the target as it was typed at
    /// edit number `edit`; a count for an older edit is dropped.
    ConflictsCounted {
        dialog: u64,
        edit: u64,
        count: usize,
    },
    /// As `ConflictsCounted`, with the names themselves and what each side holds.
    SameNamesFound {
        dialog: u64,
        edit: u64,
        names: Vec<crate::transfer::same_names::SameName>,
    },
    TargetInput(String),
    SetKind(TransferKind),
    /// Tab: the other one of copy and move.
    ToggleKind,
    SetPolicy(Policy),
    /// The key that turns through the policies.
    NextPolicy,
    ToggleList,
    Confirm,
    Cancel,
    /// Closes the progress mask; the job goes on.
    Background,
    /// Opens the progress mask again, from the status bar.
    ShowProgress,
}

/// Everything the trash view and putting entries back send.
#[derive(Debug, Clone, PartialEq)]
pub enum TrashMessage {
    /// Show the trash in place of the active panel.
    Open,
    /// What reading the trash gave. Dropped when `generation` is not the
    /// latest read's.
    Listed {
        generation: u64,
        result: Result<Vec<TrashedItem>, String>,
    },
    Close,
    Move(isize),
    Page(isize),
    First,
    Last,
    ToggleTag,
    TagMove(isize),
    TagAll,
    ClearTags,
    RowClicked(usize),
    Scrolled(iced::mouse::ScrollDelta),
    /// Put back the tagged rows, else the cursor row.
    Restore,
    RestoreRowDone {
        result: Result<(), RestoreError>,
        index: usize,
        generation: u64,
    },
    /// Put back what the latest F8 moved to the trash.
    RestoreLast,
    /// The entries of the trash that the latest deletion put there.
    LastListed {
        generation: u64,
        result: Result<Vec<TrashedItem>, String>,
    },
    OpenInFinder,
}

/// What the permissions dialog sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionsMessage {
    /// A box: 0 to 8 the grid by rows, 9 to 11 setuid, setgid, sticky, 12 the
    /// read-only attribute.
    Toggle(usize),
    OctalInput(String),
    ToggleAdvanced,
    ToggleContents,
    SetForFiles(ForFiles),
    SetForFolders(ForFolders),
    /// A ready-made choice: the octal number it sets.
    Preset(u32),
    /// Enter in the octal field: applies, unless the change goes into folders.
    Submit,
    ToggleForeign,
    /// The count of a recursive change is ready; `None` when it was stopped.
    Counted {
        generation: u64,
        count: Option<ncrs_fs::permissions::WorkCount>,
    },
    /// The running count has seen this many entries so far.
    CountProgress {
        generation: u64,
        seen: usize,
    },
    Confirm,
    Cancel,
}

/// What to do about a name that is already taken.
///
/// The "All" options are the point: answering the same question per file turns
/// five files into five dialogs and fifty thousand into an afternoon.
///
/// The two `All` variants are what the single-file answers become when "for all
/// files" is ticked; see `answer_conflict`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    AllOverwrite,
    AllKeep,
    AllKeepBoth,
    ThisOverwrite,
    ThisKeep,
    ThisKeepBoth,
    Cancel,
}

impl ConflictChoice {
    /// What to do with this one file.
    pub fn conflict(self) -> ncrs_fs::transfer::OnConflict {
        match self {
            ConflictChoice::AllOverwrite | ConflictChoice::ThisOverwrite => {
                ncrs_fs::transfer::OnConflict::Overwrite
            }
            // Cancel never reaches the filesystem; `Fail` is the rule that
            // would refuse rather than touch anything.
            ConflictChoice::AllKeep | ConflictChoice::ThisKeep => {
                ncrs_fs::transfer::OnConflict::Skip
            }
            ConflictChoice::AllKeepBoth | ConflictChoice::ThisKeepBoth => {
                ncrs_fs::transfer::OnConflict::KeepBoth
            }
            ConflictChoice::Cancel => ncrs_fs::transfer::OnConflict::Fail,
        }
    }

    /// The same answer, applied to every later conflict too.
    pub fn for_all(self) -> Self {
        match self {
            ConflictChoice::ThisOverwrite => ConflictChoice::AllOverwrite,
            ConflictChoice::ThisKeep => ConflictChoice::AllKeep,
            ConflictChoice::ThisKeepBoth => ConflictChoice::AllKeepBoth,
            other => other,
        }
    }

    /// Whether the answer also settles every later one.
    pub fn applies_to_all(self) -> bool {
        matches!(
            self,
            ConflictChoice::AllOverwrite | ConflictChoice::AllKeep | ConflictChoice::AllKeepBoth
        )
    }
}

/// Everything the dialogs and the trash view of the file operations send, in
/// one enum: the app maps each into its own message.
#[derive(Debug, Clone, PartialEq)]
pub enum OpsMessage {
    /// The user confirmed the name prompt of a new folder or file.
    PromptSubmit,
    /// The user dismissed the prompt.
    PromptCancel,
    /// A keystroke went to the open prompt.
    PromptInput(String),
    /// The "Keep folders" box of the pack prompt for a hit list was clicked.
    PromptToggleKeepFolders,
    /// A format of the pack dialog was chosen.
    PromptFormat(ncrs_fs::archive::ArchiveFormat),
    /// The create of the name prompt has reported. Dropped when `request_id`
    /// is not the latest one.
    PromptFinished {
        kind: PromptKind,
        request_id: u64,
        result: Result<(), ncrs_fs::CreateDirError>,
    },
    /// The copy or move dialog, and the progress mask after it.
    TransferDialog(TransferDialogMessage),
    /// The user answered the conflict dialog.
    TransferConflict(ConflictChoice),
    /// Ticks or unticks "for all files" in the conflict dialog.
    ToggleConflictAll,
    /// The key that opens or folds the list of whichever overlay is up: the
    /// names of the copy dialog, the files of the conflict, the answers so far.
    ToggleLists,
    /// Opens or closes the list of files two merging folders have in common.
    ToggleConflictList,
    /// Opens or closes the names of the answers so far, in the progress mask.
    ToggleDecisionList,
    /// What the folders of the open conflict have in common. Dropped when
    /// `generation` is not the current one.
    ConflictOverlap {
        generation: u64,
        index: usize,
        overlap: Option<crate::transfer::same_names::Overlap>,
    },
    DeleteCancel,
    OpenFileCancel,
    OpenFileConfirm,
    QuitCancel,
    QuitConfirm,
    DeleteConfirm,
    Permissions(PermissionsMessage),
    BatchRename(crate::batch_rename::state::BatchRenameMessage),
    /// The permissions change is over. Dropped when `generation` is not the
    /// current one.
    PermissionsDone {
        generation: u64,
        result: Result<PermissionChanges, String>,
    },
    /// One entry of a delete is gone or failed. Dropped when `generation` is
    /// not the current one.
    DeleteRowDone {
        result: Result<(), String>,
        index: usize,
        generation: u64,
    },
    /// One row of a transfer is done or failed. Dropped when `generation` is
    /// not the current one.
    TransferRowDone {
        result: Result<Transfer, RowFailure>,
        /// What the row left out while the rest went on.
        skipped: Vec<ncrs_fs::transfer::Skipped>,
        index: usize,
        generation: u64,
    },
    /// The copy for the viewer is there, or unpacking it failed.
    ViewExtracted {
        generation: u64,
        slot: std::path::PathBuf,
        result: Result<ncrs_fs::archive::ViewCopy, RowFailure>,
    },
    /// A pack, a copy into an archive or a delete from one is over.
    ArchiveWritten {
        result: Result<ncrs_fs::archive::WriteReport, RowFailure>,
        generation: u64,
    },
    /// The target of the copy and move dialog was checked on the blocking
    /// pool. Dropped when the dialog is gone or was edited since.
    TransferChecked {
        dialog: u64,
        edit: u64,
        kind: ncrs_core::TransferKind,
        result: Result<std::path::PathBuf, crate::transfer::Refusal>,
    },
    /// Files from outside the panels were checked as a copy source.
    ExternalChecked {
        paths: Vec<std::path::PathBuf>,
        /// The folder they go to, as asked.
        target: std::path::PathBuf,
        result: Result<std::path::PathBuf, crate::transfer::Refusal>,
    },
    /// The archive a pack prompt would write was checked. Dropped when
    /// `request_id` is not the prompt's current one.
    PackChecked {
        request_id: u64,
        result: Result<(), crate::prompt::PromptProblem>,
    },
    /// The target and the space of the job at the front of the queue were
    /// checked once more before it starts.
    QueuedChecked {
        result: Result<std::path::PathBuf, crate::transfer::Refusal>,
    },
    /// The archive a queued pack would write was checked once more before it
    /// starts.
    QueuedPackChecked {
        result: Result<(), crate::prompt::PromptProblem>,
    },
    /// For each source of the queued delete at the front, by position, whether it is still the
    /// one the user confirmed.
    QueuedDeleteChecked {
        unchanged: Vec<bool>,
    },
    /// For each archive of the queued unpack at the front, by position, whether it is still the
    /// one that was queued.
    QueuedExtractChecked {
        unchanged: Vec<bool>,
    },
    /// The pasted picture or text was written to its staging folder.
    PasteStaged {
        request_id: u64,
        result: Result<std::path::PathBuf, String>,
    },
    /// The mask with the running and the waiting jobs.
    Queue(crate::queue::QueueMessage),
    /// The progress mask's abort button.
    AbortJob,
    /// Files from another app are held over the window.
    FilesHovered,
    /// The files held over the window were taken away again.
    FilesHoverLeft,
    /// One file of a drop; a drop sends one of these per file.
    FileDropped(std::path::PathBuf),
    /// The drop with this generation has had all its files delivered.
    DropSettled(u64),
    Trash(TrashMessage),
    /// The rename of the entry at `from` has finished, with its new path.
    Renamed {
        request_id: u64,
        side: ncrs_core::PanelSide,
        from: std::path::PathBuf,
        result: Result<std::path::PathBuf, RowFailure>,
    },
}
