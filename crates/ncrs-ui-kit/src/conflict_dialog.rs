//! The dialog shown when a copy or move runs into a name that is taken.
//!
//! The "for all remaining conflicts" answer is the point of the dialog. Without it, copying
//! fifty files into a directory that has some of them means fifty identical
//! questions; with it, the user answers once and the rest follow.

use std::time::{SystemTime, UNIX_EPOCH};

use iced::widget::{checkbox, column, scrollable, Row};
use iced::{alignment, Element, Length, Size};

use ncrs_i18n::{fill_template, Language, Msg};

use crate::format::{self, DateFormat};
use crate::frame::{self, DialogSize, Frame, KeyHints};
use crate::kit::{self, one_line, paragraph, FactsCell, FactsColumn, FactsRow, Tone};
use crate::layout::ROW_HEIGHT;
use crate::palette::Palette;
use crate::theme::{self, spacing};

const SIZE: DialogSize = DialogSize::Large;

/// The buttons from left to right, the focus numbers they have.
pub const CANCEL_FOCUS: usize = 0;
pub const KEEP_FOCUS: usize = 1;
pub const OVERWRITE_FOCUS: usize = 2;

/// With the button "keep both" between keep and overwrite, overwrite moves one
/// place to the right.
pub const KEEP_BOTH_FOCUS: usize = 2;
pub const OVERWRITE_AFTER_BOTH_FOCUS: usize = 3;

/// The answer "keep both" and the numbered name the new entry would get.
#[derive(Debug, Clone)]
pub struct KeepBoth<M> {
    pub answer: M,
    pub name: String,
}

/// What the dialog says about one of the two entries that fight over the name:
/// the size (a file; a folder has none) and when it was last changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConflictEntry {
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    /// A folder: how many files it holds and how many bytes they are, when counted.
    pub contents: Option<(usize, u64)>,
}

impl ConflictEntry {
    /// The size of a file, or what a folder holds.
    fn weight(self, lang: Language) -> String {
        match (self.contents, self.size) {
            (Some((files, bytes)), _) => fill_template(
                lang.text(Msg::ConflictFolderContents),
                &[
                    ("{files}", &files.to_string()),
                    ("{size}", &format::size_shown(bytes, lang)),
                ],
            ),
            (None, Some(bytes)) => format::size_shown(bytes, lang),
            (None, None) => String::new(),
        }
    }

    fn date(self, lang: Language) -> String {
        format::time_in(self.modified, DateFormat::Iso, lang)
    }

    /// The date by whole seconds, the way the marks compare it.
    fn seconds(self) -> Option<u64> {
        self.modified?
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|since| since.as_secs())
    }
}

/// One file that two merging folders both hold, for the list "Which?".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhichRow {
    pub name: String,
    pub new_date: String,
    pub target_date: String,
    /// "▲ in target newer" and the like.
    pub mark: String,
    pub target_newer: bool,
}

/// The list "Which?" of two folders that meet, folded or open.
#[derive(Debug, Clone)]
pub struct WhichList<M> {
    pub open: bool,
    pub on_toggle: M,
    /// The key that does the same as the toggle, as it is bound.
    pub key: Option<String>,
    pub rows: Vec<WhichRow>,
}

/// How many rows of the list "Which?" show before it scrolls.
const WHICH_ROWS_SHOWN: f32 = 6.0;

/// What the dialog shows and the messages its buttons send.
///
/// `name` is the file that is in the way. `existing` and `incoming` are what is
/// known of the entry at the target and of the one coming, so that the choice is
/// not made blind. `all` is whether "for all remaining conflicts" is
/// ticked; the app holds it so the tick survives the dialog being rebuilt every
/// frame. `folder` is whether a folder is copied onto a folder: the last button
/// then merges instead of overwriting. `focus` is the button Enter would press.
///
/// The keys are routed by the app: Esc answers "keep", the abort key
/// (Ctrl+C on a Mac) answers "cancel the whole operation", Space ticks
/// "for all remaining conflicts".
#[derive(Debug, Clone)]
pub struct ConflictDialog<'a, M> {
    pub name: &'a str,
    pub existing: Option<ConflictEntry>,
    pub incoming: Option<ConflictEntry>,
    pub all: bool,
    pub folder: bool,
    pub focus: usize,
    pub keep_both: Option<KeepBoth<M>>,
    /// Which conflict this is of how many, when that is known.
    pub position: Option<(usize, usize)>,
    /// How many conflicts are still ahead after this one.
    pub left: Option<usize>,
    /// What two folders that meet have in common, as a sentence.
    pub overlap_note: Option<String>,
    pub which: Option<WhichList<M>>,
    /// The keys of the dialog in a line under the buttons, with the abort key
    /// as it is bound.
    pub abort_key: Option<String>,
    pub on_cancel: M,
    pub on_keep: M,
    pub on_overwrite: M,
    pub on_toggle_all: M,
}

/// The line under the entries: what the focused button would do.
fn explanation<M>(dialog: &ConflictDialog<'_, M>, lang: Language) -> (Msg, String) {
    let overwrite = if dialog.folder {
        Msg::ConflictMerge
    } else {
        Msg::ConflictOverwrite
    };
    let both_focused = dialog.keep_both.is_some() && dialog.focus == KEEP_BOTH_FOCUS;
    if dialog.focus == CANCEL_FOCUS {
        (
            Msg::ConflictCancel,
            lang.text(Msg::ConflictExplainCancel).to_owned(),
        )
    } else if dialog.focus == KEEP_FOCUS {
        let line = if dialog.folder {
            Msg::ConflictExplainKeepFolder
        } else {
            Msg::ConflictExplainKeep
        };
        (Msg::ConflictKeep, lang.text(line).to_owned())
    } else if let (Some(both), true) = (&dialog.keep_both, both_focused) {
        (
            Msg::ConflictKeepBoth,
            lang.text(Msg::ConflictExplainKeepBoth)
                .replace("{name}", &both.name),
        )
    } else {
        let line = if dialog.folder {
            Msg::ConflictExplainMerge
        } else {
            Msg::ConflictExplainOverwrite
        };
        (overwrite, lang.text(line).to_owned())
    }
}

/// The two entries side by side: size or contents, date, and what sets them apart.
fn entries_table<'a, 'b, M: Clone + 'a>(
    dialog: &ConflictDialog<'b, M>,
    (existing_newer, incoming_newer): (bool, bool),
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let weight_title = if dialog.folder {
        Msg::ConflictColContents
    } else {
        Msg::ColumnSize
    };
    let columns = [
        FactsColumn::left("", 2),
        FactsColumn::right(lang.text(weight_title), 3),
        FactsColumn::left(lang.text(Msg::ColumnModified), 4),
        FactsColumn::left("", 4),
    ];
    let newer_note = |is_newer: bool, extra: Option<String>| {
        let mark = is_newer.then(|| lang.text(Msg::ConflictMarkNewer).to_owned());
        let text = [mark, extra]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        FactsCell {
            text,
            color: Some(kit::mark_ink(is_newer, palette)),
            cut: true,
        }
    };
    let row_of = |label: Msg, entry: Option<ConflictEntry>, note: FactsCell| FactsRow {
        cells: vec![
            FactsCell::plain(lang.text(label)),
            FactsCell::plain(entry.map(|side| side.weight(lang)).unwrap_or_default()),
            FactsCell::plain(entry.map(|side| side.date(lang)).unwrap_or_default()),
            note,
        ],
        rule_below: false,
    };
    let kept_both = dialog.keep_both.as_ref().map(|both| {
        fill_template(
            lang.text(Msg::ConflictKeepBothName),
            &[("{name}", &both.name)],
        )
    });
    kit::facts_table(
        &columns,
        vec![
            row_of(
                Msg::ConflictRowExisting,
                dialog.existing,
                newer_note(existing_newer, None),
            ),
            row_of(
                Msg::ConflictRowIncoming,
                dialog.incoming,
                newer_note(incoming_newer, kept_both),
            ),
        ],
        palette,
    )
}

/// What two folders that meet have in common, and the list of the files.
fn overlap_box<'a, M: Clone + 'a>(
    note: String,
    which: Option<&WhichList<M>>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let mut parts = column![paragraph(note, palette)].spacing(spacing::XS);
    if let Some(list) = which.filter(|list| !list.rows.is_empty()) {
        parts = parts.push(kit::disclosure_with_key(
            lang.text(Msg::ConflictWhich),
            list.key.as_deref(),
            list.open,
            list.on_toggle.clone(),
            palette,
        ));
        if list.open {
            let columns = [
                FactsColumn::left(lang.text(Msg::ColumnName), 4),
                FactsColumn::left(lang.text(Msg::ConflictColNewDate), 4),
                FactsColumn::left(lang.text(Msg::ConflictColTargetDate), 4),
                FactsColumn::left("", 4),
            ];
            let rows = list
                .rows
                .iter()
                .map(|row| FactsRow {
                    cells: vec![
                        FactsCell::cut(row.name.clone()),
                        FactsCell::plain(row.new_date.clone()),
                        FactsCell::plain(row.target_date.clone()),
                        FactsCell::colored(
                            row.mark.clone(),
                            kit::mark_ink(row.target_newer, palette),
                        ),
                    ],
                    rule_below: false,
                })
                .collect();
            parts = parts.push(
                scrollable(kit::facts_table(&columns, rows, palette))
                    .height(Length::Fixed(ROW_HEIGHT * (WHICH_ROWS_SHOWN + 1.0))),
            );
        }
    }
    kit::note_box_of(parts, palette)
}

pub fn conflict_dialog<'a, M: Clone + 'a>(
    dialog: ConflictDialog<'_, M>,
    lang: Language,
    palette: &Palette,
    window: Size,
) -> Element<'a, M> {
    let subject = one_line(
        format::ellipsize_end(
            &lang.text(Msg::ConflictName).replace("{name}", dialog.name),
            frame::content_chars(SIZE, window, 0.0),
        ),
        palette,
    );

    let mut body = column![].spacing(spacing::LINE_GAP);
    body = body.push(subject);
    let newer = match (dialog.existing, dialog.incoming) {
        (Some(existing), Some(incoming)) => existing.seconds().zip(incoming.seconds()),
        _ => None,
    }
    .filter(|(old, new)| old != new);
    let target_is_newer = newer.is_some_and(|(existing, incoming)| existing > incoming);
    let incoming_is_newer = newer.is_some_and(|(existing, incoming)| incoming > existing);
    if dialog.existing.is_some() || dialog.incoming.is_some() {
        body = body.push(entries_table(
            &dialog,
            (target_is_newer, incoming_is_newer),
            lang,
            palette,
        ));
    }
    if let Some(note) = dialog.overlap_note.clone() {
        body = body.push(overlap_box(note, dialog.which.as_ref(), lang, palette));
    }
    if target_is_newer && !dialog.folder {
        body = body.push(kit::warning_line(
            lang.text(Msg::ConflictTargetNewerNote).to_owned(),
            palette,
        ));
    }
    let (focused_label, explain) = explanation(&dialog, lang);
    body = body.push(kit::dim(explain, palette));

    let chosen = lang.text(focused_label);
    let all_label = match dialog.left {
        Some(left) => fill_template(
            lang.text(Msg::ConflictApplyAllAnswerLeft),
            &[("{answer}", chosen), ("{left}", &left.to_string())],
        ),
        None => fill_template(
            lang.text(Msg::ConflictApplyAllAnswer),
            &[("{answer}", chosen)],
        ),
    };
    // The checkbox state comes from the app, not from here: the view is pure.
    let toggle_all = dialog.on_toggle_all.clone();
    let all_row = Row::with_children([
        checkbox(dialog.all)
            .on_toggle(move |_| toggle_all.clone())
            .style(theme::dialog_checkbox(palette))
            .into(),
        paragraph(all_label, palette),
    ])
    .spacing(spacing::CELL_PADDING_X)
    .align_y(alignment::Vertical::Center);

    let focus = dialog.focus;
    let choice_button = |label: Msg, answer: M, button_focus: usize| {
        let tone = Tone::filled_if(focus == button_focus);
        if focus == button_focus {
            kit::enter_button(lang.text(label), Some(answer), tone, palette)
        } else {
            kit::button(lang.text(label), Some(answer), tone, palette)
        }
    };
    let overwrite_focus = if dialog.keep_both.is_some() {
        OVERWRITE_AFTER_BOTH_FOCUS
    } else {
        OVERWRITE_FOCUS
    };
    let cancel = choice_button(Msg::ConflictCancel, dialog.on_cancel, CANCEL_FOCUS);
    let mut buttons = vec![choice_button(
        Msg::ConflictKeep,
        dialog.on_keep.clone(),
        KEEP_FOCUS,
    )];
    if let Some(both) = dialog.keep_both {
        buttons.push(choice_button(
            Msg::ConflictKeepBoth,
            both.answer,
            KEEP_BOTH_FOCUS,
        ));
    }
    buttons.push(choice_button(
        if dialog.folder {
            Msg::ConflictMerge
        } else {
            Msg::ConflictOverwrite
        },
        dialog.on_overwrite,
        overwrite_focus,
    ));

    let position_text = dialog.position.map(|(n, total)| {
        fill_template(
            lang.text(Msg::ConflictPosition),
            &[("{n}", &n.to_string()), ("{total}", &total.to_string())],
        )
    });
    Frame::new(
        lang.text(if dialog.folder {
            Msg::ConflictSubtitleFolder
        } else {
            Msg::ConflictSubtitle
        }),
        body.push(all_row),
        SIZE,
        window,
        lang,
        palette,
    )
    .subtitle(lang.text(Msg::ConflictTitle))
    .header_aside(position_text)
    .start_buttons(vec![cancel])
    .buttons(buttons)
    .under_line_maybe(
        dialog
            .abort_key
            .as_deref()
            .map(|abort| fill_template(lang.text(Msg::ConflictKeysLine), &[("{abort}", abort)])),
    )
    // Esc answers "keep", the no that loses no data; the cross does the same.
    .on_close(dialog.on_keep)
    .escape_verb(Msg::DialogHintEscapeKeep)
    .hints(KeyHints {
        enter: true,
        tab: true,
    })
    .into_element()
}
