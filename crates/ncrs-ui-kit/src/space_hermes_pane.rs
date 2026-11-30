//! The Hermes pane at the right of every Platz screen: the header, what was asked, what Hermes
//! answers in a card, and the field to ask more at the foot.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, scrollable, text, Space};
use iced::{alignment, Element, Length};

use crate::hermes_kit::{chat_text, user_bubble};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::APP_FONT_BOLD;

/// What the pane shows.
pub struct SpaceHermesPane<'a, M> {
    /// "Hermes", then the dim name of the task at the right.
    pub title: &'a str,
    pub task: &'a str,
    /// What the user asked.
    pub question: &'a str,
    /// The dim line under the question: what was measured or chosen, and when.
    pub stamp: String,
    /// The paragraphs and rows of Hermes' answer.
    pub answer: Vec<Element<'a, M>>,
    /// The hint in the empty field at the foot.
    pub field_hint: &'a str,
    /// A click on the field.
    pub on_field: M,
}

impl<M> std::fmt::Debug for SpaceHermesPane<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpaceHermesPane")
            .field("question", &self.question)
            .finish_non_exhaustive()
    }
}

/// The pane, as wide as the side panes of the tab.
pub fn space_hermes_pane<'a, M: Clone + 'a>(
    pane: SpaceHermesPane<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let header = container(
        row![
            text(pane.title.to_uppercase())
                .size(font_size::SMALL)
                .font(APP_FONT_BOLD)
                .wrapping(Wrapping::None),
            Space::new().width(Length::Fill),
            text(pane.task)
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        ]
        .align_y(alignment::Vertical::Center),
    )
    .padding([0.0, spacing::XL])
    .height(size::COLUMN_HEADER + spacing::XL)
    .align_y(alignment::Vertical::Center)
    .width(Length::Fill);
    let answer = container(column(pane.answer).spacing(spacing::M))
        .padding(spacing::L)
        .width(Length::Fill)
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(colors.dialog)),
            border: iced::Border {
                color: colors.accent,
                width: 1.0,
                radius: theme::radius::CORNER.into(),
            },
            ..iced::widget::container::Style::default()
        });
    let thread = column![
        container(user_bubble(pane.question, palette)).align_x(alignment::Horizontal::Right),
        text(pane.stamp)
            .size(font_size::SMALL)
            .color(palette.dim_text),
        answer,
    ]
    .spacing(spacing::L)
    .width(Length::Fill);
    let field = mouse_area(
        container(
            text(pane.field_hint)
                .size(font_size::BODY)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        )
        .padding([spacing::M, spacing::L])
        .width(Length::Fill)
        .style(theme::outlined(palette)),
    )
    .on_press(pane.on_field);
    column![
        header,
        theme::horizontal_rule(palette.border_inactive),
        scrollable(container(thread).padding(spacing::XL))
            .anchor_bottom()
            .height(Length::Fill),
        container(field).padding(spacing::XL),
    ]
    .height(Length::Fill)
    .into()
}

/// A paragraph of Hermes' answer; `**bold**` is set in bold.
pub fn space_pane_text<'a, M: 'a>(content: &str, palette: &Palette) -> Element<'a, M> {
    chat_text(content, palette.text)
}
