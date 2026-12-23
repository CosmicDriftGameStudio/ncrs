//! The two masks of a copy or move: the confirmation before it starts, and the
//! progress while it runs.

use std::fmt::Display;
use std::path::Path;
use std::rc::Rc;

use iced::widget::{column, container, row, Column, Row};
use iced::{alignment, Element, Length, Size};

use ncrs_core::TransferKind;
use ncrs_fs::transfer::OnConflict;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{self, DialogSize, Frame};
use ncrs_ui_kit::key_intercept::key_intercept;
use ncrs_ui_kit::kit::{self, FactsCell, FactsColumn, FactsRow, Figure, Tone};
use ncrs_ui_kit::numbered_hint::numbered_hint;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{size, spacing};

use super::pace::{Meter, ALMOST_DONE_SECONDS};
use super::{Refusal, TransferDialog, FIRST_NAMES, LISTED_NAMES, NAMES_DIRECTLY};
use crate::decisions::Decisions;
use crate::keys::TransferKeys;
use crate::message::{OpsMessage, TransferDialogMessage};

const SIZE: DialogSize = DialogSize::Medium;

/// The confirmation shows a table of names, so it is as wide in both states.
const CONFIRM_SIZE: DialogSize = DialogSize::ConfirmList;

/// The default keys of the two kinds, shown beside their names in the switch.
const KEY_COPY: &str = "F5";
const KEY_MOVE: &str = "F6";

/// Lets the app focus the target field when the dialog opens.
pub const TARGET_FIELD_ID: &str = "transfer-target";

/// The width the policy label takes, so the control starts at one place.
const LABEL_WIDTH: f32 = size::FORM_LABEL;

/// The height of the list of all names, which scrolls inside the dialog.
const LIST_HEIGHT: f32 = size::LIST_BOX_HEIGHT;

/// What the masks of a copy are drawn with.
#[derive(Debug, Clone, Copy)]
pub struct MaskCtx<'a> {
    pub window: Size,
    /// The button Enter would press.
    pub focus: usize,
    pub keys: &'a TransferKeys,
    pub home: &'a Path,
    pub lang: Language,
    pub palette: &'a Palette,
}

const fn send(message: TransferDialogMessage) -> OpsMessage {
    OpsMessage::TransferDialog(message)
}

fn title(kind: TransferKind, lang: Language) -> &'static str {
    lang.text(match kind {
        TransferKind::Copy => Msg::TransferTitleCopy,
        TransferKind::Move => Msg::TransferTitleMove,
    })
}

/// The refusal in the user's language.
pub fn refusal_message(refusal: Refusal, lang: Language) -> String {
    let size = |bytes| format::size_shown(bytes, lang);
    let message = match refusal {
        Refusal::Missing => Msg::TransferErrorMissing,
        Refusal::NotAFolder => Msg::TransferErrorNotFolder,
        Refusal::SameFolder => Msg::TransferErrorSameFolder,
        Refusal::InsideSource => Msg::TransferErrorInside,
        Refusal::Unreadable => Msg::TransferErrorUnreadable,
        Refusal::SourceGone => Msg::TransferErrorSourceGone,
        Refusal::IntoArchive => Msg::TransferErrorIntoArchive,
        Refusal::ArchiveInArchive => Msg::TransferErrorArchiveNested,
        Refusal::ServerToArchive => Msg::TransferErrorServerToArchive,
        Refusal::MoveFromArchive => Msg::TransferErrorMoveFromArchive,
        Refusal::MoveToServer | Refusal::MoveFromServer => Msg::TransferErrorMoveRemote,
        Refusal::ServerToServer => Msg::TransferErrorServerToServer,
        Refusal::BadAddress => Msg::ErrorRemoteUrlInvalid,
        Refusal::NoSpace { needed, free } => {
            let values: [(&str, &dyn Display); 2] =
                [("needed", &size(needed)), ("free", &size(free))];
            return lang.fill(Msg::TransferErrorNoSpace, &values);
        }
        Refusal::FileTooLarge { largest } => {
            return lang.fill(Msg::TransferErrorFileTooLarge, &[("size", &size(largest))]);
        }
    };
    lang.text(message).to_owned()
}

/// The answers to a name the target has that can be chosen before the copy, in
/// the order of the switch.
const POLICIES: [OnConflict; 5] = [
    OnConflict::Fail,
    OnConflict::Overwrite,
    OnConflict::OverwriteIfNewer,
    OnConflict::Skip,
    OnConflict::KeepBoth,
];

/// What a policy is called on the switch, and what it does.
const fn policy_texts(policy: OnConflict) -> (Msg, Msg) {
    match policy {
        OnConflict::Fail => (Msg::TransferPolicyAsk, Msg::TransferNoteAsk),
        OnConflict::Overwrite => (Msg::TransferPolicyOverwrite, Msg::TransferNoteOverwrite),
        OnConflict::OverwriteIfNewer => (Msg::TransferPolicyNewer, Msg::TransferNoteNewer),
        OnConflict::Skip => (Msg::TransferPolicySkip, Msg::TransferNoteSkip),
        OnConflict::KeepBoth => (Msg::TransferPolicyKeepBoth, Msg::TransferNoteKeepBoth),
    }
}

fn place_of(policy: OnConflict) -> usize {
    let place = POLICIES.iter().position(|known| *known == policy);
    place.unwrap_or_default()
}

/// The next one in the order of the switch, the last one back to the first.
pub fn next_policy(policy: OnConflict) -> OnConflict {
    let next = POLICIES.iter().cycle().nth(place_of(policy) + 1);
    next.copied().unwrap_or(OnConflict::Fail)
}

/// The number of files and folders and the size of the selection: a dash where
/// nothing is counted, as on a server, an ellipsis until the scan has it.
fn counts(dialog: &TransferDialog, lang: Language) -> Result<[String; 3], &'static str> {
    let missing = if dialog.counts_unknown() {
        "–"
    } else {
        "…"
    };
    let found = dialog.job.scan.ok_or(missing)?;
    let size = format::size_shown(found.bytes, lang);
    Ok([found.files.to_string(), found.folders.to_string(), size])
}

/// "{count} entries · {size}" under the title.
fn summary(dialog: &TransferDialog, lang: Language) -> String {
    let [files, folders, size] =
        counts(dialog, lang).unwrap_or_else(|missing| [missing; 3].map(str::to_owned));
    let count = dialog.job.sources.len();
    let message = if count == 1 {
        Msg::TransferSummaryOne
    } else {
        Msg::TransferSummary
    };
    let values: [(&str, &dyn Display); 4] = [
        ("count", &count),
        ("files", &files),
        ("folders", &folders),
        ("size", &size),
    ];
    lang.fill(message, &values)
}

/// The numbers of a large selection, in the box of the kit.
fn figures<'a>(
    dialog: &TransferDialog,
    line_chars: usize,
    on: MaskCtx<'_>,
) -> Element<'a, OpsMessage> {
    let text = |message| on.lang.text(message);
    let values = match counts(dialog, on.lang) {
        Ok(values) => values.map(Figure::Value),
        Err(missing) => [missing; 3].map(|note| Figure::Note(note.to_owned())),
    };
    let labels = [
        Msg::TransferFigureFiles,
        Msg::TransferFigureFolders,
        Msg::TransferFigureSize,
    ];
    let mut numbers: Vec<(&str, Figure)> = labels.map(text).into_iter().zip(values).collect();
    let unreadable = dialog.job.scan.map_or(0, |found| found.unreadable);
    if unreadable > 0 {
        let figure = Figure::Value(unreadable.to_string());
        numbers.push((text(Msg::TransferFigureUnreadable), figure));
    }
    kit::count_summary(
        &numbers,
        Some(first_names(dialog, line_chars, on)),
        dialog.list_open,
        OpsMessage::ToggleLists,
        (text(Msg::TransferShowList), text(Msg::TransferHideList)),
        on.keys.toggle_lists.as_deref(),
        on.palette,
    )
}

/// "a, b, c and 9 997 more": the names in the monospace font, the words around
/// them where the language puts them.
fn first_names<'a>(
    dialog: &TransferDialog,
    line_chars: usize,
    on: MaskCtx<'_>,
) -> Element<'a, OpsMessage> {
    let names: Vec<String> = dialog.names().take(FIRST_NAMES).collect();
    let left_out = dialog.job.sources.len().saturating_sub(names.len());
    let filled = on
        .lang
        .fill(Msg::TransferFirstNames, &[("count", &left_out)]);
    let (before, after) = filled.split_once("{names}").unwrap_or(("", &filled));
    let room = line_chars.saturating_sub(before.chars().count() + after.chars().count());
    let joined = format::ellipsize_end(&names.join(", "), room);
    Row::with_children([
        kit::dim_line(before.to_owned(), on.palette),
        kit::file_name(joined, on.palette),
        kit::dim_line(after.to_owned(), on.palette),
    ])
    .into()
}

/// Every selected name with its size and date, and what the target holds of
/// it, in a box that scrolls. The names the target has come first.
fn name_list<'a>(dialog: &TransferDialog, on: MaskCtx<'_>) -> Element<'a, OpsMessage> {
    let columns = [
        FactsColumn::left(on.lang.text(Msg::ColumnName), 5),
        FactsColumn::right(on.lang.text(Msg::ColumnSize), 2),
        FactsColumn::left(on.lang.text(Msg::ColumnModified), 3),
        FactsColumn::left(on.lang.text(Msg::TransferColTarget), 5),
    ];
    let left_out = dialog.job.sources.len().saturating_sub(LISTED_NAMES);
    let more = (left_out > 0).then(|| on.lang.fill(Msg::TransferListMore, &[("count", &left_out)]));
    let rows = super::same_view::list_rows(dialog, on.lang, on.palette);
    kit::facts_list(&columns, rows, more, LIST_HEIGHT, on.palette)
}

/// What is copied: all the names of a short selection, one under the other,
/// else the numbers.
fn selection<'a>(dialog: &TransferDialog, on: MaskCtx<'_>) -> Element<'a, OpsMessage> {
    let line_chars = frame::content_chars(CONFIRM_SIZE, on.window, 0.0);
    if dialog.job.sources.len() <= NAMES_DIRECTLY {
        let room = line_chars.saturating_sub(4);
        let shown = |name: String| format::ellipsize_middle(&format::shown_name(&name), room);
        return kit::name_list(dialog.names().map(shown).collect(), None, None, on.palette);
    }
    let numbers = figures(dialog, line_chars, on);
    if !dialog.list_open {
        return numbers;
    }
    column![numbers, name_list(dialog, on)]
        .spacing(spacing::M)
        .into()
}

/// The names the target has already, or only how many where they are not known.
fn taken_names<'a>(dialog: &TransferDialog, on: MaskCtx<'_>) -> Option<Element<'a, OpsMessage>> {
    let heading = match dialog.taken? {
        0 => return None,
        1 => on.lang.text(Msg::TransferConflictsOne).to_owned(),
        count => on.lang.fill(Msg::TransferConflicts, &[("count", &count)]),
    };
    Some(if dialog.same_names.is_empty() {
        kit::warning_line(heading, on.palette)
    } else {
        super::same_view::same_names_box(&dialog.same_names, heading, on.lang, on.palette)
    })
}

/// The field with the target, and why it was refused.
fn target_field<'a>(dialog: &'a TransferDialog, on: MaskCtx<'_>) -> Element<'a, OpsMessage> {
    let label = on.lang.text(Msg::TransferTarget);
    let field = kit::mono_text_field(
        label,
        &dialog.typed,
        TARGET_FIELD_ID,
        Some(|typed| send(TransferDialogMessage::TargetInput(typed))),
        send(TransferDialogMessage::Confirm),
        on.palette,
    );
    let claim = Rc::clone(&on.keys.claim);
    let claimed = key_intercept(field, move |key, physical, modifiers| {
        claim(key.clone(), physical, modifiers)
    });
    let refused = dialog
        .refusal
        .map(|refusal| kit::error_line(refusal_message(refusal, on.lang), on.palette));
    column![kit::dim(label, on.palette), claimed]
        .push(refused)
        .spacing(spacing::XS)
        .into()
}

/// The switch between the answers to a name the target has, with its key.
fn policy_switch<'a>(chosen: OnConflict, on: MaskCtx<'_>) -> Element<'a, OpsMessage> {
    let options = POLICIES.map(|policy| {
        (
            on.lang.text(policy_texts(policy).0),
            send(TransferDialogMessage::SetPolicy(policy)),
        )
    });
    let cap = on
        .keys
        .next_policy
        .as_deref()
        .map(|chord| kit::key_cap(chord, on.palette));
    let label = column![kit::dim(on.lang.text(Msg::TransferPolicy), on.palette)]
        .push(cap)
        .spacing(spacing::XS);
    row![
        container(label).width(LABEL_WIDTH),
        kit::segmented(&options, place_of(chosen), true, on.palette),
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The confirmation before F5 or F6 starts anything.
pub fn confirm<'a>(dialog: &'a TransferDialog, on: MaskCtx<'_>) -> Element<'a, OpsMessage> {
    let (lang, palette) = (on.lang, on.palette);
    let kind = dialog.job.kind;
    let copy = format!("{} {KEY_COPY}", title(TransferKind::Copy, lang));
    let moved = format!("{} {KEY_MOVE}", title(TransferKind::Move, lang));
    let set_kind = |chosen| send(TransferDialogMessage::SetKind(chosen));
    let kinds = [
        (copy.as_str(), set_kind(TransferKind::Copy)),
        (moved.as_str(), set_kind(TransferKind::Move)),
    ];
    let hint = numbered_hint(
        lang.text(Msg::HintNumberedInTarget),
        &dialog.numbered,
        dialog.hit_scope.as_deref(),
        lang,
        palette,
    );
    let numbered =
        (!hint.is_empty()).then(|| Column::with_children(hint).spacing(spacing::LINE_GAP));
    let note = kit::dim(lang.text(policy_texts(dialog.job.on_conflict).1), palette);
    let is_move = usize::from(kind == TransferKind::Move);
    let content = column![
        row![kit::segmented(&kinds, is_move, true, palette)],
        selection(dialog, on)
    ]
    .push(taken_names(dialog, on))
    .push(numbered)
    .push(target_field(dialog, on))
    .push(policy_switch(dialog.job.on_conflict, on))
    .push(note)
    .spacing(spacing::L);

    let start = if dialog.lacks_space() {
        lang.text(Msg::TransferStartAnyway)
    } else {
        title(kind, lang)
    };
    let cancel = send(TransferDialogMessage::Cancel);
    let confirm = Some(send(TransferDialogMessage::Confirm));
    let cancel_label = lang.text(Msg::DialogCancel);
    Frame::new(
        title(kind, lang),
        content,
        CONFIRM_SIZE,
        on.window,
        lang,
        palette,
    )
    .subtitle(summary(dialog, lang))
    .footer_note(lang.text(Msg::TransferSwitchHint))
    .buttons(vec![
        kit::button(cancel_label, Some(cancel.clone()), Tone::Secondary, palette),
        kit::enter_button(start, confirm, Tone::Primary, palette),
    ])
    .on_close(cancel)
    .into_element()
}

/// What the progress mask shows of the running transfer.
#[derive(Debug)]
pub struct Progress<'a> {
    /// What the mask is called: the job it shows.
    pub title: Msg,
    /// What Escape leaves behind.
    pub abort_hint: Msg,
    pub target: &'a Path,
    pub done: usize,
    pub total: usize,
    /// How many bytes are written in all, when that is known: from the scan of
    /// the dialog, or from the one row there is.
    pub bytes_total: Option<u64>,
    pub meter: &'a Meter,
    pub decisions: Option<&'a Decisions>,
}

/// The buttons of the progress mask as the numbers the dialog focus takes.
pub const BACKGROUND_FOCUS: usize = 0;
pub const ABORT_FOCUS: usize = 1;

/// "25 seconds", "3 min", "1.5 h": the time left, in the unit that fits.
fn time_text(seconds: u64, lang: Language) -> String {
    if seconds < 60 {
        lang.fill(Msg::TransferTimeSeconds, &[("count", &seconds)])
    } else if seconds < 3600 {
        let minutes = seconds.div_ceil(60);
        lang.fill(Msg::TransferTimeMinutes, &[("count", &minutes)])
    } else {
        let hours = format!("{:.1}", seconds as f64 / 3600.0);
        lang.fill(Msg::TransferTimeHours, &[("count", &hours)])
    }
}

impl Progress<'_> {
    pub fn fraction_done(&self) -> f32 {
        match self.bytes_total {
            Some(total) => (self.meter.bytes_done() as f64 / total as f64) as f32,
            None if self.total == 0 => 0.0,
            None => self.done as f32 / self.total as f32,
        }
    }

    /// "1.12 GB of 1.84 GB", and "61 % · about 25 seconds left".
    fn bytes_and_percent(&self, lang: Language) -> Option<(String, String)> {
        let total = self.bytes_total?;
        let done = self.meter.bytes_done();
        let (shown_done, shown_total) = (
            format::size_shown(done, lang),
            format::size_shown(total, lang),
        );
        let bytes = lang.fill(
            Msg::TransferProgressBytes,
            &[("done", &shown_done), ("total", &shown_total)],
        );
        let percent = ((self.fraction_done() * 100.0) as u32).min(100);
        let text = match self.meter.pace.seconds_left(total.saturating_sub(done)) {
            None => lang.fill(Msg::TransferProgressPercent, &[("percent", &percent)]),
            Some(seconds) if seconds < ALMOST_DONE_SECONDS => {
                lang.fill(Msg::TransferProgressAlmost, &[("percent", &percent)])
            }
            Some(seconds) => lang.fill(
                Msg::TransferProgressLeft,
                &[("percent", &percent), ("time", &time_text(seconds, lang))],
            ),
        };
        Some((bytes, text))
    }

    /// Both in one line, for the status bar.
    pub fn status_detail(&self, lang: Language) -> Option<String> {
        let (bytes, percent) = self.bytes_and_percent(lang)?;
        Some(format!("{bytes} · {percent}"))
    }

    /// "3 of 12 files · 40 MB/s".
    fn files_line(&self, lang: Language) -> String {
        let (done, total) = (self.done, self.total);
        if total == 0 {
            return lang.text(Msg::TransferProgressCounting).to_owned();
        }
        let Some(speed) = self.meter.pace.bytes_per_second() else {
            return lang.fill(
                Msg::TransferProgressCount,
                &[("done", &done), ("total", &total)],
            );
        };
        lang.fill(
            Msg::TransferProgressSpeed,
            &[
                ("done", &done),
                ("total", &total),
                ("speed", &format::size_shown(speed, lang)),
            ],
        )
    }
}

/// The answers counted in the line "Decided so far", in its order, and whether
/// they were about a folder.
const DECIDED: [(OnConflict, bool); 5] = [
    (OnConflict::Skip, false),
    (OnConflict::Skip, true),
    (OnConflict::Overwrite, false),
    (OnConflict::Overwrite, true),
    (OnConflict::KeepBoth, false),
];

/// How many there were of an answer, and what one of them is called in the list.
const fn decided_texts(answer: OnConflict, folder: bool) -> (Msg, Msg) {
    match (answer, folder) {
        (OnConflict::Skip, false) => (Msg::TransferDecidedKeptFiles, Msg::TransferDecisionKept),
        (OnConflict::Skip, true) => (
            Msg::TransferDecidedKeptFolders,
            Msg::TransferDecisionKeptFolder,
        ),
        (OnConflict::KeepBoth, _) => (Msg::TransferDecidedKeptBoth, Msg::TransferDecisionKeptBoth),
        (_, false) => (
            Msg::TransferDecidedReplacedFiles,
            Msg::TransferDecisionReplaced,
        ),
        (_, true) => (
            Msg::TransferDecidedMergedFolders,
            Msg::TransferDecisionMerged,
        ),
    }
}

/// "Decided so far: files overwritten: 2 · kept both: 1", with the names under
/// it when opened; nothing before any answer.
fn decided<'a>(decisions: &Decisions, on: MaskCtx<'_>) -> Option<Element<'a, OpsMessage>> {
    let counted = DECIDED.iter().filter_map(|(answer, folder)| {
        let count = decisions.count(*folder, *answer);
        let message = decided_texts(*answer, *folder).0;
        (count > 0).then(|| on.lang.fill(message, &[("count", &count)]))
    });
    let parts: Vec<String> = counted.collect();
    if parts.is_empty() {
        return None;
    }
    let head = on.lang.text(Msg::TransferDecidedHead);
    let mut lines = column![kit::disclosure_with_key(
        &format!("{head}: {}", parts.join(" · ")),
        on.keys.toggle_lists.as_deref(),
        decisions.list_open,
        OpsMessage::ToggleLists,
        on.palette,
    )]
    .spacing(spacing::LINE_GAP);
    if decisions.list_open {
        let rows = decisions.rows.iter().map(|decision| {
            let answer = decided_texts(decision.answer, decision.folder).1;
            FactsRow {
                cells: vec![
                    FactsCell::cut(decision.name.clone()),
                    FactsCell::plain(on.lang.text(answer)),
                ],
                rule_below: false,
            }
        });
        let columns = [
            FactsColumn::left(on.lang.text(Msg::ColumnName), 3),
            FactsColumn::left("", 2),
        ];
        let list = kit::facts_list(&columns, rows.collect(), None, LIST_HEIGHT, on.palette);
        lines = lines.push(list);
    }
    Some(lines.into())
}

/// The mask over a running copy or move. Closing it leaves the job running.
pub fn progress<'a>(shown: &Progress<'_>, on: MaskCtx<'_>) -> Element<'a, OpsMessage> {
    let (lang, palette) = (on.lang, on.palette);
    let line_chars = frame::content_chars(SIZE, on.window, 0.0);
    let bytes_line = shown.bytes_and_percent(lang).map(|(bytes, percent)| {
        let right = container(kit::dim(percent, palette))
            .width(Length::Fill)
            .align_x(alignment::Horizontal::Right);
        row![kit::file_name(bytes, palette), right]
    });
    let tick = &shown.meter.tick;
    let current = tick.current.as_ref().map(|(full, _)| {
        let now = lang.text(Msg::TransferProgressNow);
        let name = format::ellipsize_middle(full, line_chars.saturating_sub(12));
        kit::dim_line(format!("{now}: {name}"), palette)
    });
    let left_out = (tick.left_out > 0).then(|| {
        let line = lang.fill(Msg::TransferLeftOut, &[("count", &tick.left_out)]);
        kit::dim_line(line, palette)
    });
    let content = Column::new()
        .push(bytes_line)
        .push(kit::progress_bar(shown.fraction_done(), palette))
        .push(kit::dim(shown.files_line(lang), palette))
        .push(current)
        .push(shown.decisions.and_then(|decisions| decided(decisions, on)))
        .push(left_out)
        .spacing(spacing::LINE_GAP);

    let choice = |label, message, own_focus| {
        let tone = Tone::filled_if(on.focus == own_focus);
        if on.focus == own_focus {
            kit::enter_button(lang.text(label), Some(message), tone, palette)
        } else {
            kit::button(lang.text(label), Some(message), tone, palette)
        }
    };
    let hide = OpsMessage::ShowProgress(false);
    let path = shown.target.display().to_string();
    let target = format::ellipsize_middle(&path, line_chars.saturating_sub(24));
    Frame::new(
        lang.text(shown.title),
        content,
        SIZE,
        on.window,
        lang,
        palette,
    )
    .subtitle(lang.fill(Msg::TransferProgressTo, &[("target", &target)]))
    .under_line(lang.text(shown.abort_hint))
    .buttons(vec![
        choice(Msg::TransferBackground, hide.clone(), BACKGROUND_FOCUS),
        choice(Msg::TransferAbort, OpsMessage::AbortJob, ABORT_FOCUS),
    ])
    .on_close(hide)
    .into_element()
}
