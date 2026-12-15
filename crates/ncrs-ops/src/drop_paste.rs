//! Files that come from outside the panels: dropped from another app, or
//! pasted from the clipboard. And the prompts that ask for a name.

use std::path::PathBuf;
use std::time::Duration;

use iced::Task;
use ncrs_core::{PanelSide, TransferKind};
use ncrs_i18n::{Language, Msg};

use crate::clipboard_paste::{pasted_name, PastedContent, PastedKind};
use crate::prompt::Prompt;
use crate::prompt_view::FIELD_ID;
use crate::state::{ArchiveWriteKind, Ops};
use crate::transfer::view::Progress;

/// How long after the last dropped file the drop counts as complete.
const DROP_SETTLE: Duration = Duration::from_millis(100);

impl Ops {
    /// Opens `prompt` for the panel on `side`. The field has to be focused or
    /// the prompt swallows every keystroke: `TextInput` only takes keys while
    /// focused, and giving it an Id does not focus it.
    pub fn open_prompt<T: Send + 'static>(&mut self, prompt: Prompt, side: PanelSide) -> Task<T> {
        self.prompt = Some(prompt.on_side(side));
        iced::widget::operation::focus(FIELD_ID)
    }

    /// A dropped file arrived. The task answers with the count that was
    /// current then, once the burst is over.
    pub fn queue_dropped_file(&mut self, path: PathBuf) -> Task<u64> {
        self.drop_hover = false;
        self.dropped_files.push(path);
        self.drop_generation = self.drop_generation.wrapping_add(1);
        let generation = self.drop_generation;
        Task::perform(async { tokio::time::sleep(DROP_SETTLE).await }, move |()| {
            generation
        })
    }

    /// The files of a drop that is over, if `generation` is still the latest.
    pub fn settled_drop(&mut self, generation: u64) -> Option<Vec<PathBuf>> {
        if generation != self.drop_generation || self.dropped_files.is_empty() {
            return None;
        }
        Some(std::mem::take(&mut self.dropped_files))
    }

    /// A dialog is open, so nothing may start a transfer into the active
    /// panel. A running job is no reason: the transfer waits behind it.
    pub fn transfer_into_panel_is_blocked(&self, transfer_dialog_open: bool) -> bool {
        self.prompt.is_some()
            || self.conflict_is_open()
            || self.delete_dialog.is_some()
            || transfer_dialog_open
    }

    /// Asks for the name of the file a pasted picture or text becomes in the
    /// folder `parent`, which `taken` knows the entries of.
    pub fn ask_for_pasted_file_name<T: Send + 'static>(
        &mut self,
        pasted: PastedContent,
        kind: PastedKind,
        lang: Language,
        (parent, side): (PathBuf, PanelSide),
        taken: impl Fn(&str) -> bool,
    ) -> Task<T> {
        let name = pasted_name(kind, chrono::Local::now().naive_local(), lang, taken);
        self.pending_paste = Some(pasted);
        self.open_prompt(Prompt::paste(parent, name), side)
    }

    /// What the progress mask shows: how far, counted in rows when there are
    /// several (the tick only knows the row it is in) and in the tick's items
    /// when a single entry, maybe a whole folder, is the transfer.
    pub fn progress_mask(&self) -> Option<Progress<'_>> {
        self.running_progress()
            .filter(|_| self.transfer_mask_visible)
    }

    /// How far the running transfer is, with the mask up or not: the status
    /// bar tells it when the mask is closed.
    pub fn running_progress(&self) -> Option<Progress<'_>> {
        let tick_counts = || {
            self.transfer_tick
                .as_ref()
                .map_or((0, 0), |tick| (tick.done, tick.total))
        };
        let (title, target, (done, total)) = if let Some(transfer) = self.transfer.as_ref() {
            let counts = if transfer.sources.len() > 1 {
                (self.transfer_rows_done, transfer.sources.len())
            } else {
                tick_counts()
            };
            let title = match transfer.kind {
                TransferKind::Copy => Msg::JobCopy,
                TransferKind::Move => Msg::JobMove,
            };
            (title, transfer.target.as_path(), counts)
        } else {
            let write = self.archive_write.as_ref()?;
            let (title, target) = match &write.what {
                ArchiveWriteKind::Pack { folder, .. } => (Msg::JobPack, folder.as_path()),
                ArchiveWriteKind::CopyIn => (Msg::JobCopy, write.archive.as_path()),
                ArchiveWriteKind::ExtractHere { .. } => (Msg::JobExtract, write.archive.as_path()),
                ArchiveWriteKind::Delete => return None,
            };
            (title, target, tick_counts())
        };
        let one_archive = self
            .archive_write
            .as_ref()
            .is_some_and(|write| !matches!(write.what, ArchiveWriteKind::ExtractHere { .. }));
        Some(Progress {
            title,
            abort_hint: if one_archive {
                Msg::TransferProgressHintArchive
            } else {
                Msg::TransferProgressHint
            },
            target,
            done,
            total,
            bytes_done: self.transfer_bytes_done(),
            bytes_total: self.transfer_bytes_total(),
            bytes_per_second: self.transfer_pace.and_then(|pace| pace.bytes_per_second()),
            seconds_left: self.transfer_bytes_total().and_then(|all_bytes| {
                let pace = self.transfer_pace?;
                pace.seconds_left(all_bytes.saturating_sub(self.transfer_bytes_done()))
            }),
            current: self
                .transfer_tick
                .as_ref()
                .and_then(|tick| tick.current.as_ref())
                .map(|(name, _)| name.as_str()),
            left_out: self.transfer_tick.as_ref().map_or(0, |tick| tick.left_out),
            decisions: &self.decisions,
        })
    }
}

#[cfg(test)]
mod progress_tests {
    use crate::state::{ArchiveWrite, ArchiveWriteKind, Ops};
    use ncrs_core::PanelSide;
    use ncrs_i18n::Msg;
    use std::path::PathBuf;

    #[test]
    fn a_running_pack_reports_its_title_and_bytes() {
        let mut ops = Ops {
            archive_write: Some(ArchiveWrite {
                side: PanelSide::Left,
                archive: PathBuf::from("/out/a.zip"),
                what: ArchiveWriteKind::Pack {
                    name: "a.zip".into(),
                    folder: PathBuf::from("/out"),
                },
            }),
            transfer_mask_visible: true,
            ..Ops::default()
        };

        ops.note_tick(
            &ncrs_fs::transfer::Tick {
                done: 1,
                total: 4,
                bytes_done: 50,
                bytes_total: 200,
                current: None,
                left_out: 0,
            },
            std::time::Instant::now(),
        );

        let shown = ops.running_progress().expect("a pack shows progress");

        assert_eq!(shown.title, Msg::JobPack);
        assert_eq!(shown.abort_hint, Msg::TransferProgressHintArchive);
        assert_eq!((shown.done, shown.total), (1, 4));
        assert_eq!(shown.bytes_done, 50);
        assert_eq!(shown.bytes_total, Some(200));
        assert!(ops.progress_mask_is_open());
    }
}
