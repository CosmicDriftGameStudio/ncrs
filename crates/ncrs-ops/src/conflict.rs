//! The question about a name that is taken: what it knows, and the dialog, which
//! the kit draws and this binds to the answers of the operation.

use iced::Element;

use ncrs_core::DateFormat;
use ncrs_fs::transfer::OnConflict;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::conflict_dialog::{
    conflict_dialog, ConflictDialog, ConflictEntry, KeepBoth, WhichList, WhichRow,
};
use ncrs_ui_kit::format;

pub use ncrs_ui_kit::conflict_dialog::{
    CANCEL_FOCUS, KEEP_BOTH_FOCUS, KEEP_FOCUS, OVERWRITE_AFTER_BOTH_FOCUS, OVERWRITE_FOCUS,
};

use crate::message::OpsMessage;
use crate::state::Ops;
use crate::transfer::same_names::{Facts, Mark, Overlap};
use crate::transfer::same_view::mark_text;
use crate::transfer::view::MaskCtx;
use crate::transfer::StopOnDrop;

/// The open question. It is about the row the transfer or the restore is at.
#[derive(Debug, Default)]
pub struct Conflict {
    /// A folder onto a folder, which an overwrite merges.
    pub folder: bool,
    /// Whether "for all files" is ticked.
    pub for_all: bool,
    /// What the folders that meet have in common, once they are walked; `None`
    /// also when that took too long.
    pub overlap: Option<Overlap>,
    pub walking: StopOnDrop,
    pub list_open: bool,
    /// The numbered name the coming entry would get when both are kept; only
    /// where the target is a local folder.
    pub keep_both_name: Option<String>,
}

impl Conflict {
    /// The answers the dialog offers, in the order of its buttons; `None`
    /// cancels.
    pub fn answers(&self) -> Vec<Option<OnConflict>> {
        let keep_both = self
            .keep_both_name
            .as_ref()
            .map(|_| Some(OnConflict::KeepBoth));
        let mut answers = vec![None, Some(OnConflict::Skip)];
        answers.extend(keep_both);
        answers.push(Some(OnConflict::Overwrite));
        answers
    }
}

fn entry(facts: Facts, contents: Option<(usize, u64)>) -> ConflictEntry {
    ConflictEntry {
        size: facts.size,
        modified: facts.modified,
        contents,
    }
}

/// Renders the dialog for the name `ops` waits on.
pub fn view<'a>(ops: &Ops, on: MaskCtx<'_>) -> Option<Element<'a, OpsMessage>> {
    let lang = on.lang;
    let conflict = ops.conflict.as_ref()?;
    let shown_name = |path: &std::path::Path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let overlap = conflict.overlap.as_ref();
    let (name, there, coming, position) = if let Some(transfer) = ops.transfer.as_ref() {
        let landing = transfer.landing(transfer.rows_done);
        let source = transfer.sources.get(transfer.rows_done);
        let folder = format::home_relative(transfer.target_of(transfer.rows_done), on.home);
        let asked = transfer.decisions.rows.len() + 1;
        (
            lang.fill(
                Msg::ConflictNameIn,
                &[("name", &shown_name(&landing)), ("folder", &folder)],
            ),
            Facts::of(&landing),
            source.and_then(|path| Facts::of(path)),
            (transfer.same_names >= asked).then_some((asked, transfer.same_names)),
        )
    } else {
        // A restore from the trash knows only the entry in the way.
        let restoring = ops.restoring.as_ref()?;
        let original = &restoring.items.get(restoring.row())?.original;
        (shown_name(original), Facts::of(original), None, None)
    };
    let answer = |answer| OpsMessage::TransferConflict(Some(answer));
    let dialog = ConflictDialog {
        name: &name,
        existing: there.map(|facts| {
            entry(
                facts,
                overlap.map(|found| (found.target_files, found.target_bytes)),
            )
        }),
        incoming: coming.map(|facts| {
            entry(
                facts,
                overlap.map(|found| (found.source_files, found.source_bytes)),
            )
        }),
        all: conflict.for_all,
        folder: conflict.folder,
        focus: on.focus,
        keep_both: conflict.keep_both_name.clone().map(|numbered| KeepBoth {
            answer: answer(OnConflict::KeepBoth),
            name: numbered,
        }),
        position,
        left: position.map(|(asked, total)| total - asked),
        overlap_note: conflict.folder.then(|| overlap_note(overlap, lang)),
        which: overlap.map(|found| WhichList {
            open: conflict.list_open,
            on_toggle: OpsMessage::ToggleLists,
            key: on.keys.toggle_lists.clone(),
            rows: which_rows(found, lang),
        }),
        abort_key: on.keys.abort.clone(),
        on_cancel: OpsMessage::TransferConflict(None),
        on_keep: answer(OnConflict::Skip),
        on_overwrite: answer(OnConflict::Overwrite),
        on_toggle_all: OpsMessage::ToggleConflictAll,
    };
    Some(conflict_dialog(dialog, lang, on.palette, on.window))
}

/// The sentence about what two folders that meet have in common.
fn overlap_note(overlap: Option<&Overlap>, lang: Language) -> String {
    let Some(found) = overlap else {
        return lang.text(Msg::ConflictFolderOverlapUnknown).to_owned();
    };
    lang.fill(
        Msg::ConflictFolderOverlap,
        &[
            ("both", &found.both),
            ("newer", &found.target_newer),
            ("older", &found.target_older),
            ("same", &found.same),
            ("only", &found.only_target),
        ],
    )
}

/// The files two merging folders both have, for the list "Which?".
fn which_rows(overlap: &Overlap, lang: Language) -> Vec<WhichRow> {
    let date = |time| format::time_in(time, DateFormat::Iso, lang);
    let rows = overlap.rows.iter().map(|row| WhichRow {
        name: row.name.clone(),
        new_date: date(row.source),
        target_date: date(row.target),
        mark: mark_text(row.mark, lang).to_owned(),
        target_newer: row.mark == Mark::TargetNewer,
    });
    rows.collect()
}
