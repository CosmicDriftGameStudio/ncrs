//! The line under the rows of a file panel: the totals of what it shows.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::kit::{small_button, Tone};
use crate::palette::Palette;
use crate::theme::{font_size, size, spacing};

pub fn panel_footer<'a, M: Clone + 'a>(line: String, palette: &Palette) -> Element<'a, M> {
    panel_footer_with_button(line, None, palette)
}

/// The footer with a small button at its right end, for what can be done
/// about the file under the cursor.
pub fn panel_footer_with_button<'a, M: Clone + 'a>(
    line: String,
    button: Option<(&str, M)>,
    palette: &Palette,
) -> Element<'a, M> {
    let words = text(line)
        .size(font_size::SMALL)
        .color(palette.dim_text)
        .wrapping(Wrapping::None);
    let content: Element<'a, M> = match button {
        Some((label, on_press)) => row![
            words,
            Space::new().width(Length::Fill),
            small_button(label, Some(on_press), Tone::Secondary, palette),
        ]
        .align_y(alignment::Vertical::Center)
        .into(),
        None => words.into(),
    };
    container(content)
        .padding([0.0, spacing::L])
        .width(Length::Fill)
        .height(Length::Fixed(size::PANEL_FOOTER))
        .align_y(alignment::Vertical::Center)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ThemePreset;

    #[test]
    fn the_footer_builds_with_and_without_a_button() {
        let palette = ThemePreset::Cosmic.palette();
        let _plain: Element<'_, u8> = panel_footer("3 files".to_owned(), &palette);
        let _with: Element<'_, u8> =
            panel_footer_with_button("3 files".to_owned(), Some(("Wrong", 1)), &palette);
    }
}
