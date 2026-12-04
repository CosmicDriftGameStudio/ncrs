//! A card of a page that explains something: a bold title, lines under it, a bordered box.

use iced::widget::span;
use iced::widget::text::Span;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, rich_text, row, text, Space};
use iced::{alignment, Color, Element, Length};

use crate::page_text::page_paragraph;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::APP_FONT_BOLD;

/// The card: `title` with an optional colour swatch before it, then the lines.
pub fn info_card<'a, M: 'a>(
    title: &str,
    swatch: Option<Color>,
    lines: Vec<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    card(title, swatch, None, lines, palette)
}

/// [`info_card`] with a hide button at the right end of the head: a card the user can hide.
pub fn info_card_closable<'a, M: Clone + 'a>(
    title: &str,
    close: CardClose<M>,
    lines: Vec<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let hide = button(
        text(format!("\u{d7} {}", close.label))
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, spacing::XS])
    .on_press(close.on_press)
    .style(theme::close_button(palette));
    card(title, None, Some(hide.into()), lines, palette)
}

/// The hide button of a card: its words (`Hide`) and what it sends.
#[derive(Debug, Clone)]
pub struct CardClose<M> {
    pub label: String,
    pub on_press: M,
}

/// The small link in the head of a page that brings a hidden card back: `? Explanation`.
pub fn explain_link<'a, M: Clone + 'a>(
    label: &str,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    button(
        text(format!("? {label}"))
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, spacing::XS])
    .on_press(on_press)
    .style(theme::named_link_button(palette))
    .into()
}

fn card<'a, M: 'a>(
    title: &str,
    swatch: Option<Color>,
    close: Option<Element<'a, M>>,
    lines: Vec<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut head = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(color) = swatch {
        head = head.push(
            container(Space::new())
                .width(spacing::M)
                .height(spacing::M)
                .style(theme::line(color)),
        );
    }
    head = head.push(
        text(title.to_owned())
            .size(font_size::BODY)
            .font(APP_FONT_BOLD)
            .wrapping(Wrapping::None),
    );
    if let Some(hide) = close {
        head = head.push(Space::new().width(Length::Fill)).push(hide);
    }
    container(column![head, column(lines).spacing(spacing::M)].spacing(spacing::L))
        .padding(spacing::XL)
        .width(Length::Fill)
        .style(theme::outlined(palette))
        .into()
}

/// A line of a card with a dot before it.
pub fn dot_line<'a, M: 'a>(content: Element<'a, M>, palette: &Palette) -> Element<'a, M> {
    row![
        text("\u{00b7}")
            .size(font_size::BODY)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
        container(content).width(Length::Fill),
    ]
    .spacing(spacing::M)
    .into()
}

/// Running text of a card.
pub fn card_text<'a, M: 'a>(content: impl Into<String>, palette: &Palette) -> Element<'a, M> {
    page_paragraph(content, font_size::BODY, palette.text)
}

/// A dim note of a card.
pub fn card_note<'a, M: 'a>(content: impl Into<String>, palette: &Palette) -> Element<'a, M> {
    page_paragraph(content, font_size::SMALL, palette.dim_text)
}

/// A key on its cap with what it does.
pub fn key_row<'a, M: 'a>(key: &str, words: &str, palette: &Palette) -> Element<'a, M> {
    row![
        container(
            container(
                text(key.to_owned())
                    .size(font_size::SMALL)
                    .wrapping(Wrapping::None)
            )
            .padding([0.0, spacing::XS])
            .style(theme::key_cap(palette, false))
        )
        .width(size::KEY_COLUMN),
        text(words.to_owned())
            .size(font_size::BODY)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// A line of a card with a green tick before it.
pub fn check_line<'a, M: 'a>(content: Element<'a, M>, palette: &Palette) -> Element<'a, M> {
    row![
        text("\u{2713}")
            .size(font_size::BODY)
            .color(palette.success)
            .wrapping(Wrapping::None),
        container(content).width(Length::Fill),
    ]
    .spacing(spacing::M)
    .into()
}

/// A dim note that stays right behind the text before it instead of taking the width.
pub fn inline_note<'a, M: 'a>(content: impl Into<String>, palette: &Palette) -> Element<'a, M> {
    text(content.into())
        .size(font_size::SMALL)
        .color(palette.dim_text)
        .wrapping(Wrapping::None)
        .into()
}

/// Running text of a card with a dim note that flows on right behind it, wrapping with it.
pub fn text_with_note<'a, M: 'a>(
    content: impl Into<String>,
    note: impl Into<String>,
    palette: &Palette,
) -> Element<'a, M> {
    let spans: [Span<'a, (), iced::Font>; 3] = [
        span(content.into()).color(palette.text),
        span(" ".to_owned()),
        span(note.into())
            .size(font_size::SMALL)
            .color(palette.dim_text),
    ];
    rich_text(spans)
        .size(font_size::BODY)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}
