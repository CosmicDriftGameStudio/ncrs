//! The two masks of a copy or move: the confirmation before it starts, and the
//! progress while it runs.

use std::path::Path;
use std::rc::Rc;

use iced::widget::{column, container, row, Column, Row};
use iced::{alignment, Element, Length, Size};

use ncrs_core::TransferKind;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{self, DialogSize, Frame};
use ncrs_ui_kit::key_intercept::key_intercept;
use ncrs_ui_kit::kit::{self, FactsColumn, Figure, Tone};
use ncrs_ui_kit::numbered_hint::numbered_hint;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{size, spacing};

use super::pace::ALMOST_DONE_SECONDS;
use super::{Policy, Refusal, TransferDialog, FIRST_NAMES, LISTED_NAMES};
use crate::decisions::{Decisions, Outcome};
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

/// Shown in place of a number that is still being counted.
const COUNTING: &str = "…";

/// The width the policy label takes, so the control starts at one place.
const LABEL_WIDTH: f32 = size::FORM_LABEL;

/// The height of the list of all names, which scrolls inside the dialog.
const LIST_HEIGHT: f32 = size::LIST_BOX_HEIGHT;

fn send(message: TransferDialogMessage) -> OpsMessage {
    OpsMessage::TransferDialog(message)
}

fn title(kind: TransferKind, lang: Language) -> &'static str {
    lang.text(match kind {
        TransferKind::Copy => Msg::TransferTitleCopy,
        TransferKind::Move => Msg::TransferTitleMove,
    })
}

pub fn refusal_text(refusal: Refusal, lang: Language) -> &'static str {
    lang.text(match refusal {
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
        Refusal::NoSpace { .. } => Msg::TransferErrorNoSpace,
        Refusal::FileTooLarge { .. } => Msg::TransferErrorFileTooLarge,
    })
}

/// The refusal as shown: a template gets its numbers.
pub fn refusal_message(refusal: Refusal, lang: Language) -> String {
    match refusal {
        Refusal::NoSpace { needed, free } => fill_template(
            refusal_text(refusal, lang),
            &[
                ("{needed}", &format::size_shown(needed, lang)),
                ("{free}", &format::size_shown(free, lang)),
            ],
        ),
        Refusal::FileTooLarge { largest } => fill_template(
            refusal_text(refusal, lang),
            &[("{size}", &format::size_shown(largest, lang))],
        ),
        other => refusal_text(other, lang).to_owned(),
    }
}

fn policy_text(policy: Policy, lang: Language) -> &'static str {
    lang.text(match policy {
        Policy::Ask => Msg::TransferPolicyAsk,
        Policy::Overwrite => Msg::TransferPolicyOverwrite,
        Policy::OverwriteIfNewer => Msg::TransferPolicyNewer,
        Policy::Skip => Msg::TransferPolicySkip,
        Policy::KeepBoth => Msg::TransferPolicyKeepBoth,
    })
}

/// What the chosen policy does, in a sentence.
fn policy_note(policy: Policy, lang: Language) -> &'static str {
    lang.text(match policy {
        Policy::Ask => Msg::TransferNoteAsk,
        Policy::Overwrite => Msg::TransferNoteOverwrite,
        Policy::OverwriteIfNewer => Msg::TransferNoteNewer,
        Policy::Skip => Msg::TransferNoteSkip,
        Policy::KeepBoth => Msg::TransferNoteKeepBoth,
    })
}

/// "{count} entries · {size}" under the title, the size an ellipsis until the
/// scan has it.
fn summary(dialog: &TransferDialog, lang: Language) -> String {
    let missing = if dialog.counts_unknown() {
        "–"
    } else {
        COUNTING
    };
    let scan = dialog.scan();
    let size = scan.map_or_else(
        || missing.to_string(),
        |found| format::size_shown(found.bytes, lang),
    );
    let files = scan.map_or_else(|| missing.to_string(), |found| found.files.to_string());
    let folders = scan.map_or_else(|| missing.to_string(), |found| found.folders.to_string());
    let count = dialog.sources().len();
    let template = lang.text(if count == 1 {
        Msg::TransferSummaryOne
    } else {
        Msg::TransferSummary
    });
    fill_template(
        template,
        &[
            ("{count}", &count.to_string()),
            ("{files}", &files),
            ("{folders}", &folders),
            ("{size}", &size),
        ],
    )
}

/// The numbers of a large selection, in the box of the kit.
fn figures<'a>(
    dialog: &TransferDialog,
    line_chars: usize,
    keys: &TransferKeys,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let scan = dialog.scan();
    // Nothing is counted on a server: the figures are not coming.
    let missing = if dialog.counts_unknown() {
        "–"
    } else {
        COUNTING
    };
    let counted = |value: Option<String>| {
        value.map_or_else(|| Figure::Note(missing.to_string()), Figure::Value)
    };
    let mut numbers = vec![
        (
            lang.text(Msg::TransferFigureFiles),
            counted(scan.map(|found| found.files.to_string())),
        ),
        (
            lang.text(Msg::TransferFigureFolders),
            counted(scan.map(|found| found.folders.to_string())),
        ),
        (
            lang.text(Msg::TransferFigureSize),
            counted(scan.map(|found| format::size_shown(found.bytes, lang))),
        ),
    ];
    if let Some(found) = scan.filter(|found| found.unreadable > 0) {
        numbers.push((
            lang.text(Msg::TransferFigureUnreadable),
            Figure::Value(found.unreadable.to_string()),
        ));
    }
    let names: Vec<String> = dialog.names().take(FIRST_NAMES).collect();
    let left_out = dialog.sources().len().saturating_sub(names.len());
    kit::count_summary(
        &numbers,
        Some(first_names(&names, left_out, line_chars, lang, palette)),
        dialog.list_open(),
        send(TransferDialogMessage::ToggleList),
        (
            lang.text(Msg::TransferShowList),
            lang.text(Msg::TransferHideList),
        ),
        keys.toggle_lists.as_deref(),
        palette,
    )
}

/// "a, b, c and 9 997 more": the names in the monospace font, the words around
/// them where the language puts them.
fn first_names<'a>(
    names: &[String],
    left_out: usize,
    line_chars: usize,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let template = lang.text(Msg::TransferFirstNames);
    let (head, tail) = template.split_once("{names}").unwrap_or(("", template));
    let count = left_out.to_string();
    let before = fill_template(head, &[("{count}", &count)]);
    let after = fill_template(tail, &[("{count}", &count)]);
    let room = line_chars.saturating_sub(before.chars().count() + after.chars().count());
    let joined = format::ellipsize_end(&names.join(", "), room);
    Row::with_children([
        kit::dim_line(before, palette),
        kit::file_name(joined, palette),
        kit::dim_line(after, palette),
    ])
    .into()
}

/// Every selected name with its size and date, and what the target holds of
/// it, in a box that scrolls. The names the target has come first.
fn name_list<'a>(
    dialog: &TransferDialog,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let columns = [
        FactsColumn::left(lang.text(Msg::ColumnName), 5),
        FactsColumn::right(lang.text(Msg::ColumnSize), 2),
        FactsColumn::left(lang.text(Msg::ColumnModified), 3),
        FactsColumn::left(lang.text(Msg::TransferColTarget), 5),
    ];
    let left_out = dialog.sources().len().saturating_sub(LISTED_NAMES);
    let more = (left_out > 0).then(|| {
        fill_template(
            lang.text(Msg::TransferListMore),
            &[("{count}", &left_out.to_string())],
        )
    });
    kit::facts_list(
        &columns,
        super::same_view::list_rows(dialog, lang, palette),
        more,
        LIST_HEIGHT,
        palette,
    )
}

/// A short selection: all the names, one under the other.
fn names_directly<'a>(
    dialog: &TransferDialog,
    line_chars: usize,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let names = dialog
        .names()
        .map(|name| {
            format::ellipsize_middle(&format::shown_name(&name), line_chars.saturating_sub(4))
        })
        .collect();
    kit::name_list(names, None, None, palette)
}

fn conflict_heading(count: usize, lang: Language) -> String {
    if count == 1 {
        lang.text(Msg::TransferConflictsOne).to_string()
    } else {
        fill_template(
            lang.text(Msg::TransferConflicts),
            &[("{count}", &count.to_string())],
        )
    }
}

/// The confirmation before F5 or F6 starts anything.
pub fn confirm<'a>(
    dialog: &'a TransferDialog,
    window: Size,
    keys: &TransferKeys,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let kind = dialog.kind();
    let line_chars = frame::content_chars(CONFIRM_SIZE, window, 0.0);

    let kinds = [
        (
            format!("{} {}", title(TransferKind::Copy, lang), KEY_COPY),
            send(TransferDialogMessage::SetKind(TransferKind::Copy)),
        ),
        (
            format!("{} {}", title(TransferKind::Move, lang), KEY_MOVE),
            send(TransferDialogMessage::SetKind(TransferKind::Move)),
        ),
    ];
    let kind_options: Vec<(&str, OpsMessage)> = kinds
        .iter()
        .map(|(label, message)| (label.as_str(), message.clone()))
        .collect();
    let switch = row![kit::segmented(
        &kind_options,
        match kind {
            TransferKind::Copy => 0,
            TransferKind::Move => 1,
        },
        true,
        palette,
    )];

    let mut content = column![switch].spacing(spacing::L);
    content = content.push(if dialog.names_directly() {
        names_directly(dialog, line_chars, palette)
    } else if dialog.list_open() {
        column![
            figures(dialog, line_chars, keys, lang, palette),
            name_list(dialog, lang, palette)
        ]
        .spacing(spacing::M)
        .into()
    } else {
        figures(dialog, line_chars, keys, lang, palette)
    });
    if let Some(count) = dialog.conflicts().filter(|count| *count > 0) {
        let heading = conflict_heading(count, lang);
        content = content.push(if dialog.same_names().is_empty() {
            kit::warning_line(heading, palette)
        } else {
            super::same_view::same_names_box(dialog.same_names(), heading, lang, palette)
        });
    }
    let hint = numbered_hint(
        lang.text(Msg::HintNumberedInTarget),
        dialog.numbered(),
        dialog.hit_scope(),
        lang,
        palette,
    );
    if !hint.is_empty() {
        content = content.push(Column::with_children(hint).spacing(spacing::LINE_GAP));
    }

    let label = lang.text(Msg::TransferTarget);
    let mut target = column![
        kit::dim(label, palette),
        key_intercept(
            kit::mono_text_field(
                label,
                dialog.target_text(),
                TARGET_FIELD_ID,
                Some(|typed| send(TransferDialogMessage::TargetInput(typed))),
                send(TransferDialogMessage::Confirm),
                palette,
            ),
            {
                let claim = Rc::clone(&keys.claim);
                move |key, physical, modifiers| claim(key.clone(), physical, modifiers)
            },
        ),
    ]
    .spacing(spacing::XS);
    if let Some(refusal) = dialog.refusal() {
        target = target.push(kit::error_line(refusal_message(refusal, lang), palette));
    }
    content = content.push(target);

    let policy_labels: Vec<&str> = Policy::ALL
        .iter()
        .map(|policy| policy_text(*policy, lang))
        .collect();
    let policy_options: Vec<(&str, OpsMessage)> = Policy::ALL
        .iter()
        .zip(&policy_labels)
        .map(|(policy, text)| (*text, send(TransferDialogMessage::SetPolicy(*policy))))
        .collect();
    let selected_policy = Policy::ALL
        .iter()
        .position(|policy| *policy == dialog.policy())
        .unwrap_or_default();
    content = content.push(
        row![
            container(
                keys.next_policy
                    .as_deref()
                    .into_iter()
                    .fold(
                        column![kit::dim(lang.text(Msg::TransferPolicy), palette)],
                        |stack, chord| stack.push(kit::key_cap(chord, palette)),
                    )
                    .spacing(spacing::XS)
            )
            .width(LABEL_WIDTH),
            kit::segmented(&policy_options, selected_policy, true, palette),
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center),
    );
    content = content.push(kit::dim(policy_note(dialog.policy(), lang), palette));

    Frame::new(
        title(kind, lang),
        content,
        CONFIRM_SIZE,
        window,
        lang,
        palette,
    )
    .subtitle(summary(dialog, lang))
    .footer_note(lang.text(Msg::TransferSwitchHint))
    .buttons(vec![
        kit::button(
            lang.text(Msg::DialogCancel),
            Some(send(TransferDialogMessage::Cancel)),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            if matches!(dialog.refusal(), Some(Refusal::NoSpace { .. })) {
                lang.text(Msg::TransferStartAnyway)
            } else {
                title(kind, lang)
            },
            Some(send(TransferDialogMessage::Confirm)),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(send(TransferDialogMessage::Cancel))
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
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub bytes_per_second: Option<u64>,
    pub seconds_left: Option<u64>,
    pub current: Option<&'a str>,
    pub left_out: usize,
    pub decisions: &'a Decisions,
}

/// The buttons of the progress mask as the numbers the dialog focus takes.
pub const BACKGROUND_FOCUS: usize = 0;
pub const ABORT_FOCUS: usize = 1;

/// "25 seconds", "3 min", "1.5 h": the time left, in the unit that fits.
fn time_text(seconds: u64, lang: Language) -> String {
    let (message, count) = if seconds < 60 {
        (Msg::TransferTimeSeconds, seconds.to_string())
    } else if seconds < 3600 {
        (Msg::TransferTimeMinutes, seconds.div_ceil(60).to_string())
    } else {
        (
            Msg::TransferTimeHours,
            format!("{:.1}", seconds as f64 / 3600.0),
        )
    };
    fill_template(lang.text(message), &[("{count}", &count)])
}

/// The right end of the big line: the percentage and the estimate.
fn percent_text(shown: &Progress<'_>, fraction: f32, lang: Language) -> String {
    let percent = ((fraction * 100.0) as u32).min(100).to_string();
    let (message, left) = match shown.seconds_left {
        Some(seconds) if seconds < ALMOST_DONE_SECONDS => (Msg::TransferProgressAlmost, None),
        Some(seconds) => (Msg::TransferProgressLeft, Some(time_text(seconds, lang))),
        None => (Msg::TransferProgressPercent, None),
    };
    let mut values = vec![("{percent}", percent)];
    if let Some(span) = left {
        values.push(("{time}", span));
    }
    let pairs: Vec<(&str, &str)> = values.iter().map(|(k, v)| (*k, v.as_str())).collect();
    fill_template(lang.text(message), &pairs)
}

pub fn fraction_done(shown: &Progress<'_>) -> f32 {
    match shown.bytes_total {
        Some(total) => (shown.bytes_done as f64 / total as f64) as f32,
        None if shown.total == 0 => 0.0,
        None => shown.done as f32 / shown.total as f32,
    }
}

/// "1.12 GB of 1.84 GB · 61 % · about 25 seconds left", for the status bar.
pub fn status_detail(shown: &Progress<'_>, lang: Language) -> Option<String> {
    let total = shown.bytes_total?;
    let bytes = fill_template(
        lang.text(Msg::TransferProgressBytes),
        &[
            ("{done}", &format::size_shown(shown.bytes_done, lang)),
            ("{total}", &format::size_shown(total, lang)),
        ],
    );
    Some(format!(
        "{bytes} · {}",
        percent_text(shown, fraction_done(shown), lang)
    ))
}

/// "Decided so far: files overwritten: 2 · kept both: 1", empty before any answer.
fn decided_text(decisions: &Decisions, lang: Language) -> Option<String> {
    let parts: Vec<String> = [
        (false, Outcome::Kept, Msg::TransferDecidedKeptFiles),
        (true, Outcome::Kept, Msg::TransferDecidedKeptFolders),
        (false, Outcome::Replaced, Msg::TransferDecidedReplacedFiles),
        (true, Outcome::Replaced, Msg::TransferDecidedMergedFolders),
        (false, Outcome::KeptBoth, Msg::TransferDecidedKeptBoth),
    ]
    .into_iter()
    .filter_map(|(folder, outcome, message)| {
        let count = decisions.count(folder, outcome);
        (count > 0).then(|| fill_template(lang.text(message), &[("{count}", &count.to_string())]))
    })
    .collect();
    (!parts.is_empty()).then(|| {
        format!(
            "{}: {}",
            lang.text(Msg::TransferDecidedHead),
            parts.join(" · ")
        )
    })
}

/// The names answered so far, each with what became of it.
fn decision_list<'a>(
    decisions: &Decisions,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let columns = [
        FactsColumn::left(lang.text(Msg::ColumnName), 3),
        FactsColumn::left("", 2),
    ];
    let rows = decisions
        .rows
        .iter()
        .map(|decision| {
            let outcome = match (decision.folder, decision.outcome) {
                (false, Outcome::Kept) => Msg::TransferDecisionKept,
                (true, Outcome::Kept) => Msg::TransferDecisionKeptFolder,
                (false, Outcome::Replaced) => Msg::TransferDecisionReplaced,
                (true, Outcome::Replaced) => Msg::TransferDecisionMerged,
                (_, Outcome::KeptBoth) => Msg::TransferDecisionKeptBoth,
            };
            kit::FactsRow {
                cells: vec![
                    kit::FactsCell::cut(decision.name.clone()),
                    kit::FactsCell::plain(lang.text(outcome)),
                ],
                rule_below: false,
            }
        })
        .collect();
    kit::facts_list(&columns, rows, None, LIST_HEIGHT, palette)
}

/// The mask over a running copy or move. Closing it leaves the job running.
pub fn progress<'a>(
    shown: &Progress<'a>,
    focus: usize,
    window: Size,
    keys: &TransferKeys,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let line_chars = frame::content_chars(SIZE, window, 0.0);
    let target = format::ellipsize_middle(
        &shown.target.display().to_string(),
        line_chars.saturating_sub(24),
    );
    let fraction = fraction_done(shown);
    let files = if shown.total == 0 {
        lang.text(Msg::TransferProgressCounting).to_owned()
    } else {
        fill_template(
            lang.text(Msg::TransferProgressCount),
            &[
                ("{done}", &shown.done.to_string()),
                ("{total}", &shown.total.to_string()),
            ],
        )
    };
    let files_line = match shown.bytes_per_second.filter(|_| shown.total > 0) {
        Some(speed) => fill_template(
            lang.text(Msg::TransferProgressSpeed),
            &[
                ("{done}", &shown.done.to_string()),
                ("{total}", &shown.total.to_string()),
                ("{speed}", &format::size_shown(speed, lang)),
            ],
        ),
        None => files,
    };
    let mut content = Column::new().spacing(spacing::LINE_GAP);
    if let Some(total) = shown.bytes_total {
        let big = fill_template(
            lang.text(Msg::TransferProgressBytes),
            &[
                ("{done}", &format::size_shown(shown.bytes_done, lang)),
                ("{total}", &format::size_shown(total, lang)),
            ],
        );
        content = content.push(row![
            kit::file_name(big, palette),
            container(kit::dim(percent_text(shown, fraction, lang), palette))
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Right),
        ]);
    }
    content = content
        .push(kit::progress_bar(fraction, palette))
        .push(kit::dim(files_line, palette));
    if let Some(name) = shown.current {
        content = content.push(kit::dim_line(
            format!(
                "{}: {}",
                lang.text(Msg::TransferProgressNow),
                format::ellipsize_middle(name, line_chars.saturating_sub(12))
            ),
            palette,
        ));
    }
    if let Some(decided) = decided_text(shown.decisions, lang) {
        content = content.push(kit::disclosure_with_key(
            &decided,
            keys.toggle_lists.as_deref(),
            shown.decisions.list_open,
            OpsMessage::ToggleDecisionList,
            palette,
        ));
        if shown.decisions.list_open {
            content = content.push(decision_list(shown.decisions, lang, palette));
        }
    }
    if shown.left_out > 0 {
        content = content.push(kit::dim_line(
            fill_template(
                lang.text(Msg::TransferLeftOut),
                &[("{count}", &shown.left_out.to_string())],
            ),
            palette,
        ));
    }

    let choice = |label: &str, message: OpsMessage, own_focus: usize| {
        let tone = Tone::filled_if(focus == own_focus);
        if focus == own_focus {
            kit::enter_button(label, Some(message), tone, palette)
        } else {
            kit::button(label, Some(message), tone, palette)
        }
    };
    Frame::new(lang.text(shown.title), content, SIZE, window, lang, palette)
        .subtitle(fill_template(
            lang.text(Msg::TransferProgressTo),
            &[("{target}", &target)],
        ))
        .under_line(lang.text(shown.abort_hint))
        .buttons(vec![
            choice(
                lang.text(Msg::TransferBackground),
                send(TransferDialogMessage::Background),
                BACKGROUND_FOCUS,
            ),
            choice(
                lang.text(Msg::TransferAbort),
                OpsMessage::AbortJob,
                ABORT_FOCUS,
            ),
        ])
        .on_close(send(TransferDialogMessage::Background))
        .into_element()
}
