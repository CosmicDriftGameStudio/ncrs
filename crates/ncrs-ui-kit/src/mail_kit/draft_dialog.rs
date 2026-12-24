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

#[derive(Debug)]
pub struct DraftDialog<M> {
    pub title: String,
    pub body: String,
    /// Without it the dialog only asks whether to throw the mail away.
    pub keep: Option<ConfirmButton>,
    pub discard: ConfirmButton,
    pub cancel: ConfirmButton,
    pub focus: DraftFocus,
    pub on_keep: M,
    pub on_discard: M,
    pub on_cancel: M,
    pub window: Size,
    pub lang: Language,
    pub hint: Option<String>,
}

pub fn draft_dialog<'a, M: Clone + 'a>(
    dialog: DraftDialog<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut buttons: Vec<Element<'a, M>> = Vec::new();
    if let Some(keep) = dialog.keep {
        buttons.push(focus_ring(
            dialog_button(
                keep.with_enter_on(dialog.focus == DraftFocus::Keep),
                dialog.on_keep,
                Tone::Primary,
                palette,
            ),
            dialog.focus == DraftFocus::Keep,
            palette,
        ));
    }
    buttons.push(focus_ring(
        dialog_button(
            dialog
                .discard
                .with_enter_on(dialog.focus == DraftFocus::Discard),
            dialog.on_discard,
            Tone::DangerOutline,
            palette,
        ),
        dialog.focus == DraftFocus::Discard,
        palette,
    ));
    buttons.push(focus_ring(
        dialog_button(
            dialog
                .cancel
                .with_enter_on(dialog.focus == DraftFocus::Cancel),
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
    .hints(KeyHints { tab: true });
    if let Some(hint) = dialog.hint {
        frame = frame.footer_note(hint);
    }
    frame.into_element()
}
