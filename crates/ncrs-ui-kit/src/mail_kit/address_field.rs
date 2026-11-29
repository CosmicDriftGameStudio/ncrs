//! The input for recipients with the list of proposals below it.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

#[derive(Debug, Clone, Copy)]
pub struct Suggestion<'a> {
    pub name: &'a str,
    /// What is known of the address, like how many mails there are.
    pub detail: &'a str,
}

pub struct AddressField<'a, M> {
    pub label: &'a str,
    pub placeholder: &'a str,
    pub value: &'a str,
    pub id: iced::widget::Id,
    pub suggestions: Vec<Suggestion<'a>>,
    /// The proposal the arrow keys stand on.
    pub chosen: Option<usize>,
    /// `None`: the field takes no typing and is shown disabled.
    pub on_input: Option<Box<dyn Fn(String) -> M + 'a>>,
    pub on_submit: M,
    pub on_pick: Box<dyn Fn(usize) -> M + 'a>,
}

impl<M> std::fmt::Debug for AddressField<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddressField")
            .field("label", &self.label)
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

fn label_cell<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    container(content).width(size::FORM_LABEL).into()
}

pub fn address_field<'a, M: Clone + 'a>(
    field: AddressField<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let input = row![
        label_cell(
            text(field.label.to_owned())
                .size(font_size::BODY)
                .color(palette.dim_text)
                .wrapping(Wrapping::None)
                .into()
        ),
        kit::text_field(
            field.placeholder,
            field.value,
            field.id,
            field.on_input,
            field.on_submit,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let mut block = column![input];
    if !field.suggestions.is_empty() {
        block = block.push(row![
            Space::new().width(size::FORM_LABEL + spacing::M),
            proposals_list(&field.suggestions, field.chosen, &*field.on_pick, palette),
        ]);
    }
    block.spacing(spacing::XS).into()
}

/// The proposals below an address input: one row each, the chosen one marked.
pub(in crate::mail_kit) fn proposals_list<'a, M: Clone + 'a>(
    suggestions: &[Suggestion<'a>],
    chosen_place: Option<usize>,
    on_pick: &dyn Fn(usize) -> M,
    palette: &Palette,
) -> Element<'a, M> {
    let proposals = suggestions.iter().enumerate().map(|(place, item)| {
        let chosen = chosen_place == Some(place);
        let ink = if chosen {
            palette.cursor_text
        } else {
            palette.dim_text
        };
        button(
            row![
                text(item.name.to_owned())
                    .size(font_size::FILE)
                    .wrapping(Wrapping::None),
                Space::new().width(Length::Fill),
                text(item.detail.to_owned())
                    .size(font_size::SMALL)
                    .color(ink)
                    .wrapping(Wrapping::None),
            ]
            .align_y(alignment::Vertical::Center),
        )
        .padding([0.0, spacing::M])
        .height(size::ROW)
        .width(Length::Fill)
        .on_press(on_pick(place))
        .style(theme::row(palette, false, chosen, true))
        .into()
    });
    container(column(proposals))
        .width(Length::Fill)
        .style(theme::menu(palette))
        .into()
}
