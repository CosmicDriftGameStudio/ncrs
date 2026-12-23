//! The question before something is deleted: what goes, in a list, and two
//! buttons. It opens on Cancel, so Enter alone never deletes anything.

use iced::widget::{column, row};
use iced::{Element, Length, Size};
use ncrs_i18n::Language;

use crate::frame::{DialogSize, Frame, KeyHints};
use crate::kit::{self, Tone};
use crate::palette::Palette;
use crate::theme::spacing;
use crate::theme::{self, focus_border};
use iced::widget::container;

/// Which of the two buttons has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConfirmFocus {
    #[default]
    Cancel,
    Confirm,
}

/// A button with its label and, when it has one, the key shown on it.
#[derive(Debug, Clone)]
pub struct ConfirmButton {
    pub label: String,
    pub key: Option<String>,
}

impl ConfirmButton {
    pub fn new(label: impl Into<String>, key: Option<&str>) -> Self {
        Self {
            label: label.into(),
            key: key.map(str::to_owned),
        }
    }
}

pub struct Confirm<'a, M> {
    pub title: String,
    /// Empty where the list says it all.
    pub body: String,
    /// The consequence in a line of its own, in bold, under the body.
    pub note: Option<String>,
    /// What goes: the names, a count, the sizes.
    pub list: Option<Element<'a, M>>,
    pub cancel: ConfirmButton,
    pub confirm: ConfirmButton,
    /// The look of the confirm button; `Tone::Danger` for a delete.
    pub tone: Tone,
    pub focus: ConfirmFocus,
    pub on_cancel: M,
    pub on_confirm: M,
    pub window: Size,
    pub lang: Language,
    pub size: DialogSize,
    /// Under the buttons instead of the keys the frame names.
    pub hint: Option<String>,
}

impl<M> std::fmt::Debug for Confirm<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Confirm")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

pub fn dialog_button<'a, M: Clone + 'a>(
    button: ConfirmButton,
    on_press: M,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    match button.key {
        Some(key) => kit::key_button(&button.label, &key, Some(on_press), tone, palette),
        None => kit::button(&button.label, Some(on_press), tone, palette),
    }
}

/// The 1 px focus outline around the button that has the keys; the other keeps the
/// room of the outline, so the buttons do not move.
pub fn focus_ring<'a, M: 'a>(
    button: Element<'a, M>,
    focused: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let ring = focus_border(palette);
    container(button)
        .padding(theme::spacing::BORDER_WIDTH)
        .style(move |_theme: &iced::Theme| container::Style {
            border: if focused {
                ring
            } else {
                iced::Border {
                    color: iced::Color::TRANSPARENT,
                    ..ring
                }
            },
            ..container::Style::default()
        })
        .into()
}

/// The confirm of the design boards: a header band with "Esc", the buttons right-aligned at the
/// bottom of the content and the hint right-aligned under them.
pub fn confirm_dialog_banded<'a, M: Clone + 'a>(
    confirm: Confirm<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut content = column![kit::paragraph(confirm.body, palette)].spacing(spacing::M);
    if let Some(note) = confirm.note {
        content = content.push(kit::paragraph_with_bold(
            String::new(),
            note,
            String::new(),
            palette,
        ));
    }
    if let Some(list) = confirm.list {
        content = content.push(list);
    }
    let cancel = focus_ring(
        dialog_button(
            confirm.cancel,
            confirm.on_cancel.clone(),
            Tone::Secondary,
            palette,
        ),
        confirm.focus == ConfirmFocus::Cancel,
        palette,
    );
    let accept = focus_ring(
        dialog_button(confirm.confirm, confirm.on_confirm, confirm.tone, palette),
        confirm.focus == ConfirmFocus::Confirm,
        palette,
    );
    let mut bottom = column![row![cancel, accept].spacing(spacing::M)]
        .spacing(spacing::XS)
        .align_x(iced::Alignment::End);
    if let Some(hint) = confirm.hint {
        bottom = bottom.push(kit::dim_line(hint, palette));
    }
    content = content.push(
        container(bottom)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right),
    );
    Frame::new(
        confirm.title,
        content,
        confirm.size,
        confirm.window,
        confirm.lang,
        palette,
    )
    .banded()
    .on_close(confirm.on_cancel)
    .into_element()
}

pub fn confirm_dialog<'a, M: Clone + 'a>(
    confirm: Confirm<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut content = column![].spacing(spacing::LINE_GAP);
    if !confirm.body.is_empty() {
        content = content.push(kit::paragraph(confirm.body, palette));
    }
    if let Some(note) = confirm.note {
        content = content.push(kit::paragraph_with_bold(
            String::new(),
            note,
            String::new(),
            palette,
        ));
    }
    if let Some(list) = confirm.list {
        content = content.push(list);
    }
    let cancel = focus_ring(
        dialog_button(
            confirm.cancel,
            confirm.on_cancel.clone(),
            Tone::Secondary,
            palette,
        ),
        confirm.focus == ConfirmFocus::Cancel,
        palette,
    );
    let accept = focus_ring(
        dialog_button(confirm.confirm, confirm.on_confirm, confirm.tone, palette),
        confirm.focus == ConfirmFocus::Confirm,
        palette,
    );
    let mut frame = Frame::new(
        confirm.title,
        content,
        confirm.size,
        confirm.window,
        confirm.lang,
        palette,
    )
    .buttons(vec![cancel, accept])
    .on_close(confirm.on_cancel)
    .hints(KeyHints {
        enter: false,
        tab: true,
    });
    if let Some(hint) = confirm.hint {
        frame = frame.footer_note(hint);
    }
    frame.into_element()
}
