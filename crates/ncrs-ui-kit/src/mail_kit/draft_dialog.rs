//! The question when a mail that is not sent is left: keep it as a draft, throw it away, or
//! stay in the form.

use iced::{Element, Size};
use ncrs_i18n::Language;

use crate::confirm::{dialog_button, focus_ring, ConfirmButton};
use crate::frame::{DialogSize, Frame, KeyHints};
use crate::kit::{self, Tone};
use crate::palette::Palette;
use crate::theme::spacing;

/// The button that has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftFocus {
    Keep,
    Discard,
    Cancel,
}

pub struct DraftDialog<'a, M> {
    pub title: String,
    pub body: String,
    /// Without it the dialog only asks whether to throw the mail away.
    pub keep: Option<ConfirmButton<'a>>,
    pub discard: ConfirmButton<'a>,
    pub cancel: ConfirmButton<'a>,
    pub focus: DraftFocus,
    pub on_keep: M,
    pub on_discard: M,
    pub on_cancel: M,
    pub window: Size,
    pub lang: Language,
    pub hint: Option<String>,
}

impl<M> std::fmt::Debug for DraftDialog<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DraftDialog")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

pub fn draft_dialog<'a, M: Clone + 'a>(
    dialog: DraftDialog<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut buttons: Vec<Element<'a, M>> = Vec::new();
    if let Some(keep) = dialog.keep {
        buttons.push(focus_ring(
            dialog_button(keep, dialog.on_keep, Tone::Primary, palette),
            dialog.focus == DraftFocus::Keep,
            palette,
        ));
    }
    buttons.push(focus_ring(
        dialog_button(
            dialog.discard,
            dialog.on_discard,
            Tone::DangerOutline,
            palette,
        ),
        dialog.focus == DraftFocus::Discard,
        palette,
    ));
    buttons.push(focus_ring(
        dialog_button(
            dialog.cancel,
            dialog.on_cancel.clone(),
            Tone::Secondary,
            palette,
        ),
        dialog.focus == DraftFocus::Cancel,
        palette,
    ));
    let mut frame = Frame::new(
        dialog.title,
        iced::widget::column![kit::paragraph(dialog.body, palette)].spacing(spacing::LINE_GAP),
        DialogSize::Large,
        dialog.window,
        dialog.lang,
        palette,
    )
    .buttons(buttons)
    .on_close(dialog.on_cancel)
    .hints(KeyHints {
        enter: false,
        tab: true,
    });
    if let Some(hint) = dialog.hint {
        frame = frame.footer_note(hint);
    }
    frame.into_element()
}
