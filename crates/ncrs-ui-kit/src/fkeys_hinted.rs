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

/// Average width of a character as a share of its font size; generous, so a hint that is kept fits.
const CHAR_WIDTH: f32 = 0.62;
const CAP_PADDING: f32 = 6.0;

fn hint_width(key: &str, label: &str) -> f32 {
    let key_width = key.chars().count() as f32 * font_size::KEY_CAP * CHAR_WIDTH + CAP_PADDING;
    let label_width = label.chars().count() as f32 * font_size::SMALL * CHAR_WIDTH;
    key_width + CAP_GAP + label_width + HINT_GAP
}

/// The hints that fit beside the numbered keys in `width`: while they do not, the hint before the
/// last one goes (the last is the way out), so the bar never runs past the window.
pub fn fit_side_hints<'a>(
    labels: &[Option<&str>; FUNCTION_KEY_COUNT],
    side: &[SideHint<'a>],
    width: f32,
) -> Vec<SideHint<'a>> {
    let numbered: f32 = labels
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| slot.map(|label| (index, label)))
        .map(|(index, label)| hint_width(&(index + 1).to_string(), label))
        .sum();
    let available = width - 2.0 * ROW_PADDING_X - numbered;
    let mut kept = side.to_vec();
    while kept.len() > 1
        && kept
            .iter()
            .map(|hint| hint_width(hint.key, hint.label))
            .sum::<f32>()
            > available
    {
        kept.remove(kept.len() - 2);
    }
    kept
}
