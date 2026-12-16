//! The head of a group of the Platz list: fold arrow, the box of the group, the title in the
//! colour of the group with its words after it, and at the right the count and the bold sum.

use iced::mouse::Interaction;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, text, Space};
use iced::{alignment, Color, Element, Length};

use crate::layout::SIZE_COLUMN_WIDTH;
use crate::palette::Palette;
use crate::theme::{self, font_size, git, size, spacing};
use crate::APP_FONT_BOLD;

#[derive(Debug, Clone)]
pub struct SpaceGroupHead<M> {
    pub title: String,
    /// The colour the group has on every bar, chip and head.
    pub tint: Color,
    /// Dim words after the title.
    pub subtitle: String,
    /// Dim words at the right end, before the count (what a run made of the group).
    pub trailing: String,
    pub count: usize,
    pub sum: String,
    pub open: bool,
    pub has_focus: bool,
    pub on_toggle: M,
}

pub fn space_group_head<'a, M: Clone + 'a>(
    head: SpaceGroupHead<M>,
    group_check: Option<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let has_focus = head.has_focus;
    let arrow = if head.open { "\u{25be}" } else { "\u{25b8}" };
    let mut line = row![text(arrow).size(font_size::SMALL).wrapping(Wrapping::None)]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(check) = group_check {
        line = line.push(check);
    }
    line = line
        .push(
            text(head.title.to_uppercase())
                .size(font_size::SMALL)
                .font(APP_FONT_BOLD)
                .color(head.tint)
                .wrapping(Wrapping::None),
        )
        .push(
            text(head.subtitle)
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        )
        .push(Space::new().width(Length::Fill))
        .push(
            text(head.trailing)
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        )
        .push(
            text(if head.count == 0 {
                String::new()
            } else {
                head.count.to_string()
            })
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
        )
        .push(
            container(
                text(head.sum)
                    .size(font_size::SMALL)
                    .font(APP_FONT_BOLD)
                    .wrapping(Wrapping::None),
            )
            .width(SIZE_COLUMN_WIDTH)
            .align_x(alignment::Horizontal::Right),
        );
    let bar = container(line)
        .padding([0.0, spacing::PAGE_INSET])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .style(move |theme: &iced::Theme| {
            let mut style = if has_focus {
                git::section_head_focused(&colors)(theme)
            } else {
                git::section_head(&colors, false)(theme)
            };
            style.text_color = Some(colors.text);
            style
        });
    let framed = column![
        theme::horizontal_rule(palette.border_inactive),
        bar,
        theme::horizontal_rule(palette.border_inactive),
    ];
    mouse_area(
        container(framed)
            .height(size::SECTION_HEAD)
            .width(Length::Fill),
    )
    .interaction(Interaction::Pointer)
    .on_press(head.on_toggle)
    .into()
}
