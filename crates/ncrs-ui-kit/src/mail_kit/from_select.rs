//! The "Von" field: the account the mail leaves from, closed to one line or open to a list.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::hermes_kit::{chip, chip_on_row, ChipKind};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

/// One account of the list.
#[derive(Debug)]
pub struct FromChoice<'a, M> {
    /// The account's name in its chip.
    pub chip: &'a str,
    pub address: &'a str,
    /// The provider's name, dim at the right end of the account's line in the open list.
    pub provider: &'a str,
    /// Why the account cannot be chosen, in red; empty when it works.
    pub trouble: &'a str,
    pub chosen: bool,
    /// `None`: the account is greyed out.
    pub on_press: Option<M>,
}

pub struct FromSelect<'a, M> {
    pub label: &'a str,
    pub choices: Vec<FromChoice<'a, M>>,
    pub open: bool,
    pub on_toggle: M,
    /// Under the open list: the way to the accounts when one does not work.
    pub footer: Option<Element<'a, M>>,
    /// Under the closed field: why the chosen account cannot send, with the way to the accounts.
    pub closed_note: Option<Element<'a, M>>,
}

impl<M> std::fmt::Debug for FromSelect<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FromSelect")
            .field("label", &self.label)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

fn choice_line<'a, M: Clone + 'a>(
    choice: &FromChoice<'a, M>,
    in_list: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let on_cursor = in_list && choice.chosen;
    let ink = if on_cursor {
        palette.cursor_text
    } else if choice.on_press.is_some() || choice.chosen {
        palette.text
    } else {
        palette.dim_text
    };
    let chip_cell: Element<'a, M> = if on_cursor {
        chip_on_row(choice.chip, ink)
    } else {
        chip(choice.chip, ChipKind::Own, None::<M>, palette)
    };
    let mut line = row![
        chip_cell,
        text(choice.address.to_owned())
            .size(font_size::BODY)
            .color(ink)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if !choice.trouble.is_empty() {
        line = line.push(
            text(choice.trouble.to_owned())
                .size(font_size::SMALL)
                .color(palette.error)
                .wrapping(Wrapping::None),
        );
    }
    if in_list && !choice.provider.is_empty() {
        line = line.push(Space::new().width(Length::Fill)).push(
            text(choice.provider.to_owned())
                .size(font_size::SMALL)
                .color(if on_cursor { ink } else { palette.dim_text })
                .wrapping(Wrapping::None),
        );
    }
    line.into()
}

pub fn from_select<'a, M: Clone + 'a>(
    select: FromSelect<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let current = select
        .choices
        .iter()
        .find(|choice| choice.chosen)
        .map_or_else(
            || Space::new().into(),
            |choice| choice_line(choice, false, palette),
        );
    let arrow = if select.open { "▴" } else { "▾" };
    let closed = button(
        row![
            current,
            Space::new().width(Length::Fill),
            text(arrow).size(font_size::SMALL).color(palette.dim_text)
        ]
        .align_y(alignment::Vertical::Center),
    )
    .padding([0.0, spacing::M])
    .height(size::ROW_TALL)
    .width(Length::Fill)
    .on_press(select.on_toggle.clone())
    .style(theme::row(palette, false, false, true));
    let outline = if select.open {
        palette.primary_button().0
    } else {
        palette.border_inactive
    };
    let field = row![
        container(
            text(select.label.to_owned())
                .size(font_size::BODY)
                .color(palette.dim_text)
                .wrapping(Wrapping::None)
        )
        .width(size::FORM_LABEL),
        container(closed)
            .width(Length::Fill)
            .style(theme::outlined_in(outline)),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let mut block = column![field].spacing(spacing::XS);
    if let Some(note) = select.closed_note.filter(|_| !select.open) {
        block = block.push(row![
            Space::new().width(size::FORM_LABEL + spacing::M),
            note
        ]);
    }
    if select.open {
        let mut list = column![];
        for choice in &select.choices {
            list = list.push(
                button(choice_line(choice, true, palette))
                    .padding([0.0, spacing::M])
                    .height(size::ROW_TALL)
                    .width(Length::Fill)
                    .on_press_maybe(choice.on_press.clone())
                    .style(theme::row(palette, false, choice.chosen, true)),
            );
        }
        if let Some(footer) = select.footer {
            list = list.push(container(footer).padding([spacing::XS, spacing::M]));
        }
        block = block.push(row![
            Space::new().width(size::FORM_LABEL + spacing::M),
            container(list)
                .width(Length::Fill)
                .style(theme::menu(palette)),
        ]);
    }
    block.into()
}
