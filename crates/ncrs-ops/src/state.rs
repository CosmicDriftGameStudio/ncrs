//! What the flows of the file operations keep between two messages.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ncrs_core::{PanelSide, TransferKind};
use ncrs_fs::archive::ViewCopies;
use ncrs_fs::transfer::OnConflict;
use ncrs_fs::TrashedItem;
use ncrs_ui_kit::conflict_dialog::ConflictEntry;
use tokio::sync::watch;

use crate::batch_rename::state::{ApplyFailure, BatchRename};
use crate::clipboard_paste::PastedContent;
use crate::message::{ConflictChoice, OpsMessage, TransferDialogMessage};
use crate::permissions::PermissionsDialog;
use crate::prompt::Prompt;
use crate::transfer::TransferDialog;
use crate::trash::TrashView;

/// What a transfer does, and to which rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub kind: TransferKind,
    /// The rows the user tagged, or the single row under the cursor when nothing
    /// is tagged. Resolved once at F5, because by the time a conflict dialog is
    /// up the selection may have moved.
    pub sources: Vec<PathBuf>,
    pub target: PathBuf,
    /// The name each source gets in the target, by position; empty when every
    /// source keeps its own. Differs only where sources from several folders
    /// share a name.
    pub names: Vec<OsString>,
    /// The folder each source goes into, by position; empty when all go into
    /// `target`. Set by a sync, whose files belong in different folders.
    pub targets: Vec<PathBuf>,
}

impl Transfer {
    /// The folder the source at `index` is put into.
    pub fn target_of(&self, index: usize) -> &Path {
        self.targets.get(index).unwrap_or(&self.target)
    }

    /// The name the source at `index` gets in the target, when it is not its own.
    pub fn name_in_target(&self, index: usize) -> Option<OsString> {
        let name = self.names.get(index).filter(|name| !name.is_empty())?;
        let source = self.sources.get(index)?;
        (source.file_name() != Some(name.as_os_str())).then(|| name.clone())
    }
}

/// One file waiting for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConflict {
    pub transfer: Transfer,
    /// Which of `sources` is in the way.
    pub index: usize,
}

/// The archive file F3 is unpacking, and the folder it goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracting {
    pub archive: PathBuf,
    /// The path the file is shown under, the key of its copy.
    pub shown: PathBuf,
    pub slot: PathBuf,
}

/// A pack, a copy into an archive or a delete from one, while its job runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveWrite {
    /// The panel the entries came from, which is cleared and reloaded at the
    /// end even if the user switches panels meanwhile.
    pub side: PanelSide,
    /// The archive that is written.
    pub archive: PathBuf,
    pub what: ArchiveWriteKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveWriteKind {
    /// A new archive of this name in `folder`, by default the other panel's.
    Pack {
        name: String,
        folder: PathBuf,
    },
    CopyIn,
    Delete,
    /// Each archive unpacked next to itself.
    ExtractHere {
        archives: usize,
    },
}

/// What a delete works on, resolved once when F8 is pressed: by the time the
/// user has answered the dialog the cursor may have moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deletion {
    pub sources: Vec<PathBuf>,
    /// The permanent-delete key (Shift+F8 by default): no trash.
    pub permanent: bool,
    /// The panel the entries came from, which is cleared and reloaded at the
    /// end even if the user switches panels meanwhile.
    pub side: PanelSide,
}

/// A put-back from the trash, resolved when Enter is pressed: by the time a
/// name turns out to be taken the cursor may have moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restoration {
    pub items: Vec<TrashedItem>,
    pub restored: usize,
    pub skipped: usize,
    /// An "all" answer to the dialog, applied to the rows after it.
    pub rule: Option<OnConflict>,
}

/// Tells a running batch rename to stop between two renames and put back what
/// it did: an abort that dropped it in the middle would leave a name that is
/// only a temporary one.
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn raise(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_raised(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl PartialEq for StopFlag {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for StopFlag {}

/// How a batch rename ended, kept apart from the job's future: an abort drops
/// that future while the renames are still being put back, and the app waits
/// for the end here instead.
#[derive(Debug, Clone)]
pub struct RunOutcome(Arc<watch::Sender<Option<Result<(), ApplyFailure>>>>);

impl Default for RunOutcome {
    fn default() -> Self {
        Self(Arc::new(watch::channel(None).0))
    }
}

impl RunOutcome {
    pub fn report(&self, result: Result<(), ApplyFailure>) {
        self.0.send_replace(Some(result));
    }

    pub async fn arrived(&self) -> Result<(), ApplyFailure> {
        let mut receiver = self.0.subscribe();
        let Ok(seen) = receiver.wait_for(Option::is_some).await else {
            return Err(ApplyFailure::Stopped);
        };
        seen.clone().unwrap_or(Err(ApplyFailure::Stopped))
    }
}

impl PartialEq for RunOutcome {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for RunOutcome {}

/// A batch rename while its job runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchRun {
    /// Old and new path of each renamed entry.
    pub pairs: Vec<(PathBuf, PathBuf)>,
    /// Taking the last batch back.
    pub undo: bool,
    pub side: PanelSide,
    pub stop: StopFlag,
    pub outcome: RunOutcome,
}

/// The state of the transfer, delete, restore and archive flows and the count that tells a
/// late result from a current one. Every operation of the app bumps `generation` when it starts or
/// ends, so a result that arrives after that is dropped.
#[derive(Debug, Default)]
pub struct Ops {
    /// The open modal prompt, if any.
    pub prompt: Option<Prompt>,
    /// Id of the running prompt operation, so a late result cannot land on a
    /// prompt the user already dismissed.
    pub prompt_request_id: u64,
    /// The entry the running create of the name prompt makes; the panels
    /// reload and select it once the create has reported.
    pub pending_create: Option<PathBuf>,
    /// Id of the latest rename, so the answer of one the user has since
    /// replaced is dropped.
    pub rename_request_id: u64,
    /// The delete confirmation dialog, while it is up.
    pub delete_dialog: Option<Deletion>,
    /// The file the open-file question is about, while it is up.
    pub open_file_dialog: Option<PathBuf>,
    /// The permissions dialog, while it is up.
    pub permissions_dialog: Option<PermissionsDialog>,
    /// A permissions change, while its job runs.
    pub permissions_running: bool,
    /// The batch rename dialog, while it is up.
    pub batch_rename: Option<BatchRename>,
    /// Counts the batch rename dialogs opened, so a late read of the files
    /// can tell if its dialog is still the one on screen.
    pub batch_dialogs_opened: u64,
    /// Old and new path of each entry the latest batch renamed, for the undo.
    pub last_batch: Vec<(PathBuf, PathBuf)>,
    /// A batch rename or its undo, while its job runs.
    pub batch_running: Option<BatchRun>,
    /// The delete that is running.
    pub deleting: Option<Deletion>,
    /// What the latest F8 run moved to the trash, for the restore key.
    pub last_deletion: Vec<PathBuf>,
    /// The delete that was stopped, with the generation it ran under, so the
    /// entry still in flight when it stopped can be noted if it succeeds.
    pub stopped_delete: Option<(u64, Deletion)>,
    /// A restore from the trash, while it runs.
    pub restoring: Option<Restoration>,
    /// The restore paused on a name that is taken: the index of its row.
    pub restore_conflict: Option<usize>,
    /// What a transfer works on and where to. Kept so a conflict can resume
    /// without asking the user to mark the rows again.
    pub transfer: Option<Transfer>,
    /// A transfer paused on a name that is already taken.
    pub pending_conflict: Option<PendingConflict>,
    /// The same, not yet asked because another dialog is up.
    pub held_conflict: Option<PendingConflict>,
    /// Whether "for all files" is ticked in the conflict dialog. Lives here so
    /// the tick survives the dialog being rebuilt every frame.
    pub conflict_all: bool,
    /// Whether the latest transfer went through all its rows, as opposed to
    /// being cancelled or stopped by an error.
    pub transfer_completed: bool,
    /// What the rows of the running transfer left out, for the report at its end.
    pub transfer_skipped: Vec<ncrs_fs::transfer::Skipped>,
    /// The question whether to stop the running job and quit, while it is up.
    pub quit_dialog: bool,
    /// The user chose to stop the job and quit, so the quit that follows goes through.
    pub quit_confirmed: bool,
    /// Whether the open transfer conflict is a folder onto a folder.
    pub conflict_folder: bool,
    /// The conflict rule from a previous "for all" answer, applied to the rest
    /// without asking again.
    pub conflict_rule: Option<OnConflict>,
    /// Whether the progress mask of the running transfer is up. "In the
    /// background" closes it; the status bar brings it back.
    pub transfer_mask_visible: bool,
    /// How many rows (top-level entries) of the running transfer are done.
    pub transfer_rows_done: usize,
    /// What the user answered during the running transfer.
    pub decisions: crate::decisions::Decisions,
    /// What the open conflict dialog knows beyond the name.
    pub conflict_context: crate::decisions::ConflictContext,
    /// How many names the target had of the selection when it was confirmed.
    pub same_names_total: usize,
    /// The bytes the dialog counted for the whole selection, if it did.
    pub transfer_scan_bytes: Option<u64>,
    /// Bytes of the rows that are done, and of the row that runs.
    pub transfer_bytes_before: u64,
    pub transfer_row_bytes: u64,
    /// The latest tick of the running transfer.
    pub transfer_tick: Option<ncrs_fs::transfer::Tick>,
    /// The pace of the running transfer.
    pub transfer_pace: Option<crate::transfer::pace::Pace>,
    /// The folders F3 unpacks archive files into. `None` when there is no
    /// cache folder to put them in.
    pub view_copies: Option<ViewCopies>,
    /// Why `view_copies` is `None` when the folder was configured but could
    /// not be opened.
    pub view_copies_problem: Option<(std::io::ErrorKind, String)>,
    /// The file F3 is unpacking, while its job runs.
    pub extracting: Option<Extracting>,
    /// The pack, copy into an archive or delete from one that is running.
    pub archive_write: Option<ArchiveWrite>,
    /// Files from another app are held over the window.
    pub drop_hover: bool,
    /// The files of the drop still arriving.
    pub dropped_files: Vec<PathBuf>,
    /// Counts the dropped files, so the settle timer knows the burst is over.
    pub drop_generation: u64,
    /// The picture or text of a paste while its file name is being asked for.
    pub pending_paste: Option<PastedContent>,
    /// Where a pasted picture or text is written before it is copied into the
    /// panel. Kept until the next paste so the running copy keeps its source.
    pub paste_staging: Option<tempfile::TempDir>,
    /// The copy or move confirmation, while it is up.
    pub transfer_dialog: Option<TransferDialog>,
    /// Counts the confirmations opened, so a result of the background scan can
    /// tell if its dialog is still the one on screen.
    pub transfer_dialogs_opened: u64,
    /// The trash view, in place of the panel on `trash_side`.
    pub trash_view: Option<TrashView>,
    pub trash_side: PanelSide,
    /// Counts the listings of the trash, so a late one is dropped.
    pub trash_generation: u64,
    pub generation: u64,
    /// Confirmed jobs that wait for the running one, in the order of asking.
    pub waiting: std::collections::VecDeque<crate::waiting::Waiting>,
    /// The mask that lists them, while it is up.
    pub queue_mask: Option<crate::queue::QueueMask>,
    /// The job taken from `waiting` whose target and space are being checked
    /// before it starts.
    pub starting: Option<crate::waiting::Waiting>,
    /// A job failed or was stopped while others wait: they stay until the user
    /// continues in the queue mask, since a later one may delete files.
    pub queue_paused: bool,
    /// The folder a pasted file was just written to, until the copy that
    /// reads it has started or been queued.
    pub staged_paste: Option<tempfile::TempDir>,
}

impl Ops {
    pub fn bump_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// Takes in the latest tick of the running transfer: the bytes of the row
    /// it belongs to and the pace over all rows.
    pub fn note_tick(&mut self, tick: &ncrs_fs::transfer::Tick, now: std::time::Instant) {
        self.transfer_row_bytes = tick.bytes_done;
        if let Some(pace) = self.transfer_pace.as_mut() {
            pace.observe(self.transfer_bytes_before + tick.bytes_done, now);
        }
        self.transfer_tick = Some(tick.clone());
    }

    /// How many bytes the running transfer has written, in all rows.
    pub fn transfer_bytes_done(&self) -> u64 {
        self.transfer_bytes_before + self.transfer_row_bytes
    }

    /// How many bytes the running transfer writes in all, when that is known:
    /// from the scan of the dialog, or from the one row it has.
    pub fn transfer_bytes_total(&self) -> Option<u64> {
        let single_row = self.archive_write.is_some()
            || self
                .transfer
                .as_ref()
                .is_some_and(|transfer| transfer.sources.len() == 1);
        let own = single_row
            .then(|| self.transfer_tick.as_ref().map(|tick| tick.bytes_total))
            .flatten();
        self.transfer_scan_bytes
            .or(own)
            .filter(|total| *total > 0)
            .map(|total| total.max(self.transfer_bytes_done()))
    }

    /// The folder a pasted file was written to, when `paths` come from it. A
    /// drop whose check comes back first must not take the folder of a paste.
    pub fn take_staging_of(&mut self, paths: &[std::path::PathBuf]) -> Option<tempfile::TempDir> {
        let is_theirs = self
            .staged_paste
            .as_ref()
            .is_some_and(|folder| paths.iter().any(|path| path.starts_with(folder.path())));
        is_theirs.then(|| self.staged_paste.take()).flatten()
    }

    /// Whether a name that is taken waits for an answer, in a transfer or in
    /// a restore from the trash.
    pub fn conflict_is_open(&self) -> bool {
        self.pending_conflict.is_some() || self.restore_conflict.is_some()
    }

    /// Whether a dialog of the file operations other than a conflict is up.
    pub fn dialog_is_open(&self) -> bool {
        self.prompt.is_some()
            || self.transfer_dialog.is_some()
            || self.delete_dialog.is_some()
            || self.open_file_dialog.is_some()
            || self.permissions_dialog.is_some()
            || self.batch_rename.is_some()
            || self.quit_dialog
    }

    /// Whether quitting now would drop work nothing runs for at the moment:
    /// jobs that wait, or a transfer whose question is still to be asked.
    pub fn has_work_left(&self) -> bool {
        !self.waiting.is_empty() || self.starting.is_some() || self.held_conflict.is_some()
    }

    /// Whether a flow is up or running that a new operation must not start over.
    pub fn is_busy(&self) -> bool {
        self.prompt.is_some()
            || self.conflict_is_open()
            || self.permissions_dialog.is_some()
            || self.batch_rename.is_some()
            || self.batch_running.is_some()
    }

    /// The file the open conflict dialog asks about.
    pub fn conflict_name(&self) -> String {
        let path = match (self.pending_conflict.as_ref(), self.restore_conflict) {
            (Some(pending), _) => pending.transfer.sources.get(pending.index),
            (None, Some(index)) => self
                .restoring
                .as_ref()
                .and_then(|restoring| restoring.items.get(index))
                .map(|item| &item.original),
            (None, None) => None,
        };
        let renamed = self
            .pending_conflict
            .as_ref()
            .and_then(|pending| pending.transfer.name_in_target(pending.index));
        renamed
            .as_deref()
            .or_else(|| path?.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The folder the open conflict dialog's entry is going to; a restore from the trash has none
    /// to name.
    pub fn conflict_target(&self) -> Option<&Path> {
        let pending = self.pending_conflict.as_ref()?;
        Some(pending.transfer.target_of(pending.index))
    }

    /// What the open conflict dialog knows of the entry at the target and of
    /// the one that comes, read from the disk when the dialog is drawn. A
    /// restore from the trash knows only the entry in the way.
    pub fn conflict_entries(&self) -> (Option<ConflictEntry>, Option<ConflictEntry>) {
        let entry_at = |path: &Path| {
            std::fs::symlink_metadata(path)
                .ok()
                .map(|meta| ConflictEntry {
                    size: meta.is_file().then_some(meta.len()),
                    modified: meta.modified().ok(),
                    contents: None,
                })
        };
        if let Some(pending) = self.pending_conflict.as_ref() {
            let transfer = &pending.transfer;
            let name = self.conflict_name();
            let existing = entry_at(&transfer.target_of(pending.index).join(name));
            let incoming = transfer
                .sources
                .get(pending.index)
                .and_then(|path| entry_at(path));
            return (existing, incoming);
        }
        let restored = self
            .restore_conflict
            .zip(self.restoring.as_ref())
            .and_then(|(index, restoring)| restoring.items.get(index))
            .and_then(|item| entry_at(&item.original));
        (restored, None)
    }

    /// What the dialog's button means: the tick belonged to the question just
    /// answered, so it goes with it.
    pub fn conflict_answer(&mut self, clicked: ConflictChoice) -> ConflictChoice {
        let choice = if self.conflict_all {
            clicked.for_all()
        } else {
            clicked
        };
        self.conflict_all = false;
        choice
    }

    /// What the list key does now: the overlay on top owns the list.
    pub fn list_toggle_message(&self) -> OpsMessage {
        if self.transfer_dialog.is_some() {
            OpsMessage::TransferDialog(TransferDialogMessage::ToggleList)
        } else if self.pending_conflict.is_some() {
            OpsMessage::ToggleConflictList
        } else {
            OpsMessage::ToggleDecisionList
        }
    }

    /// Whether the progress mask is up over a running transfer.
    pub fn progress_mask_is_open(&self) -> bool {
        self.transfer_mask_visible && (self.transfer.is_some() || self.archive_write.is_some())
    }
}

impl Ops {
    /// Whether the last batch rename can still be taken back.
    pub fn can_undo_rename(&self) -> bool {
        !self.last_batch.is_empty()
    }
}
