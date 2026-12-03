//! The dialog shown when a copy or move runs into a name that is taken.
//!
//! The "for all remaining conflicts" answer is the point of the dialog. Without it, copying
//! fifty files into a directory that has some of them means fifty identical
//! questions; with it, the user answers once and the rest follow.

use std::time::SystemTime;

use iced::widget::{checkbox, column, Row};
use iced::{alignment, Element, Size};

use ncrs_i18n::{Language, Msg};

use crate::format::{self, DateFormat};
use crate::frame::{self, DialogSize, Frame, KeyHints};
use crate::kit::{self, one_line, paragraph, Tone};
use crate::palette::Palette;
use crate::theme::{self, spacing};

const SIZE: DialogSize = DialogSize::Large;

/// The buttons from left to right, the focus numbers they have.
pub const CANCEL_FOCUS: usize = 0;
pub const KEEP_FOCUS: usize = 1;
pub const OVERWRITE_FOCUS: usize = 2;

/// What the dialog says about one of the two entries that fight over the name:
/// the size (a file; a folder has none) and when it was last changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConflictEntry {
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

impl ConflictEntry {
    fn details(self, lang: Language) -> String {
        let size = self.size.map(|bytes| format::size_shown(bytes, lang));
        let date = self
            .modified
            .map(|time| format::time_in(Some(time), DateFormat::Iso, lang))
            .filter(|date| !date.is_empty());
        [size, date]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    }
}

/// What the dialog shows and the messages its buttons send.
///
/// `name` is the file that is in the way. `existing` and `incoming` are what is
/// known of the entry at the target and of the one coming, so that the choice is
/// not made blind. `all` is whether "for all remaining conflicts" is
/// ticked; the app holds it so the tick survives the dialog being rebuilt every
/// frame. `folder` is whether a folder is copied onto a folder: the third button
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
    pub on_cancel: M,
    pub on_keep: M,
    pub on_overwrite: M,
    pub on_toggle_all: M,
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

    let mut body = column![subject].spacing(spacing::LINE_GAP);
    for (entry, label) in [
        (dialog.existing, Msg::ConflictExistingLine),
        (dialog.incoming, Msg::ConflictIncomingLine),
    ] {
        let details = entry.map(|side| side.details(lang)).unwrap_or_default();
        if !details.is_empty() {
            body = body.push(kit::dim(
                lang.text(label).replace("{details}", &details),
                palette,
            ));
        }
    }
    let button_note = if dialog.folder {
        Msg::ConflictMergeNote
    } else {
        Msg::ConflictOverwriteNote
    };
    body = body.push(kit::dim(lang.text(button_note), palette));
    body = body.push(kit::dim(lang.text(Msg::ConflictChoicesNote), palette));

    // The checkbox state comes from the app, not from here: the view is pure.
    let toggle_all = dialog.on_toggle_all.clone();
    let all_row = Row::with_children([
        checkbox(dialog.all)
            .on_toggle(move |_| toggle_all.clone())
            .style(theme::dialog_checkbox(palette))
            .into(),
        paragraph(lang.text(Msg::ConflictApplyAll), palette),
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
    .buttons(vec![
        choice_button(Msg::ConflictCancel, dialog.on_cancel, CANCEL_FOCUS),
        choice_button(Msg::ConflictKeep, dialog.on_keep.clone(), KEEP_FOCUS),
        choice_button(
            if dialog.folder {
                Msg::ConflictMerge
            } else {
                Msg::ConflictOverwrite
            },
            dialog.on_overwrite,
            OVERWRITE_FOCUS,
        ),
    ])
    // Esc answers "keep", the no that loses no data; the cross does the same.
    .on_close(dialog.on_keep)
    .escape_verb(Msg::DialogHintEscapeKeep)
    .hints(KeyHints {
        enter: true,
        tab: true,
    })
    .into_element()
}
