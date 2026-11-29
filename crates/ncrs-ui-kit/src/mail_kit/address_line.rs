//! A recipient input with a link at its right end, the proposals and their key hint below it.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, text_input, Space};
use iced::{alignment, Element, Length};

use super::address_field::{proposals_list, Suggestion};
use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

pub struct AddressLine<'a, M> {
    pub label: &'a str,
    pub value: &'a str,
    pub id: iced::widget::Id,
    /// The recipients already taken: a removable chip each, before the input; the message
    /// is what the cross sends.
    pub chips: Vec<(String, M)>,
    pub suggestions: Vec<Suggestion<'a>>,
    pub chosen: Option<usize>,
    /// `None`: the input takes no typing and is shown disabled.
    pub on_input: Option<Box<dyn Fn(String) -> M + 'a>>,
    pub on_submit: M,
    pub on_pick: Box<dyn Fn(usize) -> M + 'a>,
    /// A link inside the row, at its right end ("Cc/Bcc").
    pub trailing: Option<Element<'a, M>>,
    /// Under the proposals: "↑↓ wählen · ⏎ übernehmen · aus früheren Mails".
    pub hint: &'a str,
}

impl<M> std::fmt::Debug for AddressLine<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddressLine")
            .field("label", &self.label)
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

pub fn address_line<'a, M: Clone + 'a>(
    line: AddressLine<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut input = row![container(
        text(line.label.to_owned())
            .size(font_size::BODY)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
    )
    .width(size::FORM_LABEL)]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if line.chips.is_empty() {
        input = input.push(kit::text_field(
            "",
            line.value,
            line.id,
            line.on_input,
            line.on_submit,
            palette,
        ));
    } else {
        let mut boxed = row![]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center);
        for (label, on_remove) in line.chips {
            boxed = boxed.push(kit::removable_chip(&label, on_remove, palette));
        }
        let bare = text_input("", line.value)
            .id(line.id)
            .size(font_size::BODY)
            .padding(0.0)
            .style(theme::path_input(palette))
            .width(Length::Fill);
        let typed = match line.on_input {
            Some(on_input) => bare.on_input(on_input).on_submit(line.on_submit),
            None => bare,
        };
        boxed = boxed.push(typed);
        input = input.push(
            container(boxed)
                .padding([spacing::XS, spacing::M])
                .width(Length::Fill)
                .style(theme::field_box(palette)),
        );
    }
    if let Some(trailing) = line.trailing {
        input = input.push(trailing);
    }
    let mut block = column![input].spacing(spacing::XS);
    if !line.suggestions.is_empty() {
        block = block.push(row![
            Space::new().width(size::FORM_LABEL + spacing::M),
            column![
                proposals_list(&line.suggestions, line.chosen, &*line.on_pick, palette),
                kit::dim(line.hint, palette),
            ]
            .spacing(spacing::XS)
            .width(Length::Fill),
        ]);
    }
    block.into()
}
