//! The question before something is deleted: what goes, in a list, and two
//! buttons. It opens on Cancel, so Enter alone never deletes anything.

use iced::widget::{column, row};
use iced::{Element, Length, Size};
use ncrs_i18n::{Language, Msg};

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

    /// The button with the ring names Enter, whatever key it has besides.
    pub fn with_enter_on(mut self, focused: bool) -> Self {
        if focused {
            self.key = Some(kit::ENTER_KEY.to_owned());
        }
        self
    }
}

/// The button with the ring shows Enter; Cancel shows Esc while the ring is on the other one.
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

crate::opaque_debug!(Confirm<'a, M>, title);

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

/// The 1 px focus outline around the button that has the keys, with a gap, so it can be told from
/// the fill of a green or red button; the other keeps the room, so the buttons do not move.
pub fn focus_ring<'a, M: 'a>(
    button: Element<'a, M>,
    focused: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let ring = focus_border(palette);
    container(button)
        .padding(2.0 * theme::spacing::BORDER_WIDTH)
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

/// Cancel and the button that does it, with the ring and the keys of the focus.
pub fn confirm_buttons<'a, M: Clone + 'a>(
    (cancel, on_cancel): (ConfirmButton, M),
    (accept, on_accept, tone): (ConfirmButton, M, Tone),
    focus: ConfirmFocus,
    lang: Language,
    palette: &Palette,
) -> [Element<'a, M>; 2] {
    let cancels = focus == ConfirmFocus::Cancel;
    let escape = lang.text(Msg::SpaceKeyNameEscape);
    let cancel_keyed = ConfirmButton::new(cancel.label, Some(escape)).with_enter_on(cancels);
    let accept_keyed = accept.with_enter_on(!cancels);
    [
        focus_ring(
            dialog_button(cancel_keyed, on_cancel, Tone::Secondary, palette),
            cancels,
            palette,
        ),
        focus_ring(
            dialog_button(accept_keyed, on_accept, tone, palette),
            !cancels,
            palette,
        ),
    ]
}

/// The confirm of the design boards: a header band with "Esc", the buttons right-aligned at the
/// bottom of the content and the hint right-aligned under them.
pub fn confirm_dialog_banded<'a, M: Clone + 'a>(
    confirm: Confirm<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    framed(confirm, true, palette)
}

pub fn confirm_dialog<'a, M: Clone + 'a>(
    confirm: Confirm<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    framed(confirm, false, palette)
}

fn framed<'a, M: Clone + 'a>(
    confirm: Confirm<'a, M>,
    banded: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let mut content = column![].spacing(if banded {
        spacing::M
    } else {
        spacing::LINE_GAP
    });
    // The banded form keeps the room of an empty body.
    if banded || !confirm.body.is_empty() {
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
    let [cancel, accept] = confirm_buttons(
        (confirm.cancel, confirm.on_cancel.clone()),
        (confirm.confirm, confirm.on_confirm, confirm.tone),
        confirm.focus,
        confirm.lang,
        palette,
    );
    let mut buttons = vec![cancel, accept];
    let mut hint = confirm.hint;
    if banded {
        let mut bottom = column![row(std::mem::take(&mut buttons)).spacing(spacing::M)]
            .spacing(spacing::XS)
            .align_x(iced::Alignment::End);
        if let Some(line) = hint.take() {
            bottom = bottom.push(kit::dim_line(line, palette));
        }
        content = content.push(
            container(bottom)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right),
        );
    }
    let dialog = Frame::new(
        confirm.title,
        content,
        confirm.size,
        confirm.window,
        confirm.lang,
        palette,
    )
    .on_close(confirm.on_cancel);
    if banded {
        return dialog.banded().into_element();
    }
    let mut frame = dialog
        .buttons(buttons)
        .hints(KeyHints { tab: true })
        .tab_between_buttons();
    if let Some(line) = hint {
        frame = frame.footer_note(line);
    }
    frame.into_element()
}
