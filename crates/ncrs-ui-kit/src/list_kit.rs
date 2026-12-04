//! Controls for the settings pages that the plain kit has no equivalent of.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Row};
use iced::{Element, Length};

use crate::kit::{self, Icon};
use crate::palette::Palette;
use crate::theme::{self, font_size, size};

/// Horizontal room inside a segment, either side of the label.
const SEGMENT_PADDING_X: f32 = 10.0;

/// A group of options of which one is selected; an option without a message
/// is not available and shows dimmed.
pub fn segmented_some_unavailable<'a, M: Clone + 'a>(
    options: &[(&str, Option<M>)],
    selected: usize,
    palette: &Palette,
) -> Element<'a, M> {
    segmented_with_lock(options, selected, None, palette)
}

/// As [`segmented_some_unavailable`], with a lock before the label of the segment `locked`: that
/// option is held back for a reason the row names.
pub fn segmented_with_lock<'a, M: Clone + 'a>(
    options: &[(&str, Option<M>)],
    selected: usize,
    locked: Option<usize>,
    palette: &Palette,
) -> Element<'a, M> {
    segmented_marked(options, selected, locked, false, palette)
}

/// As [`segmented_with_lock`]; on the cursor row (`is_cursor`) the segments take the selection's
/// ink and the chosen one is inverted.
pub fn segmented_marked<'a, M: Clone + 'a>(
    options: &[(&str, Option<M>)],
    selected: usize,
    locked: Option<usize>,
    is_cursor: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let segments = options
        .iter()
        .enumerate()
        .map(|(index, (caption, message))| {
            let label = text((*caption).to_owned())
                .size(font_size::BODY)
                .wrapping(Wrapping::None);
            let content: Element<'a, M> = if locked == Some(index) {
                row![kit::icon(Icon::Lock, palette.dim_text), label]
                    .spacing(theme::spacing::XS)
                    .align_y(iced::alignment::Vertical::Center)
                    .into()
            } else {
                label.into()
            };
            iced::widget::button(container(content).center_y(Length::Fill))
                .padding([0.0, SEGMENT_PADDING_X])
                .height(size::ROW)
                .on_press_maybe(message.clone())
                .style(move |theme: &iced::Theme, status| {
                    if is_cursor {
                        theme::segment_button_on_cursor(&colors, index == selected)(theme, status)
                    } else {
                        theme::segment_button(&colors, index == selected)(theme, status)
                    }
                })
                .into()
        });
    let group = container(Row::with_children(segments));
    if is_cursor {
        group.style(theme::segment_group_on_cursor(palette)).into()
    } else {
        group.style(theme::segment_group(palette)).into()
    }
}
