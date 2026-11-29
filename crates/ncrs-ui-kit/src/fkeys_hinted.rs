//! The function key bar of a page that is no file panel, with a second group of key hints at its
//! right end (the mail tab: `⌘R Antworten · ⌥ antippen: Menü · …`).

use iced::widget::{column, container, row, text, Row, Space};
use iced::{alignment, Element, Length};

use super::fkeys::{numbered_cap, CAP_GAP, HINT_GAP, ROW_PADDING_X};
use super::layout::{FKEYBAR_HEIGHT, FUNCTION_KEY_COUNT};
use super::theme::{self, font_size};
use crate::palette::Palette;

/// A key at the right end with the words of what it does.
#[derive(Debug, Clone, Copy)]
pub struct SideHint<'a> {
    pub key: &'a str,
    pub label: &'a str,
}

pub fn view_hinted<'a, M: 'a>(
    labels: &[Option<&'a str>; FUNCTION_KEY_COUNT],
    dimmed: &[bool; FUNCTION_KEY_COUNT],
    side: &[SideHint<'_>],
    palette: &Palette,
) -> Element<'a, M> {
    let numbered = labels
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| slot.map(|label| (index, label)))
        .map(|(index, label)| {
            let is_dimmed = dimmed.get(index).copied().unwrap_or(false);
            let color = if is_dimmed {
                palette.dim_text.scale_alpha(0.4)
            } else {
                palette.dim_text
            };
            let hint: Element<'a, M> = row![
                numbered_cap((index + 1).to_string(), false, is_dimmed, palette),
                text(label)
                    .size(font_size::SMALL)
                    .color(color)
                    .wrapping(text::Wrapping::None)
            ]
            .spacing(CAP_GAP)
            .align_y(alignment::Vertical::Center)
            .into();
            hint
        });
    let at_right = side.iter().map(|hint| {
        let cap = container(
            text(hint.key.to_owned())
                .size(font_size::KEY_CAP)
                .wrapping(text::Wrapping::None),
        )
        .padding([0.0, 3.0])
        .style(theme::key_cap(palette, false));
        let line: Element<'a, M> = row![
            cap,
            text(hint.label.to_owned())
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(CAP_GAP)
        .align_y(alignment::Vertical::Center)
        .into();
        line
    });
    column![
        theme::horizontal_rule(palette.border_inactive),
        container(
            row![
                Row::with_children(numbered).spacing(HINT_GAP),
                Space::new().width(Length::Fill),
                Row::with_children(at_right).spacing(HINT_GAP),
            ]
            .align_y(alignment::Vertical::Center),
        )
        .padding([0.0, ROW_PADDING_X])
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .align_y(alignment::Vertical::Center),
    ]
    .height(FKEYBAR_HEIGHT)
    .into()
}
