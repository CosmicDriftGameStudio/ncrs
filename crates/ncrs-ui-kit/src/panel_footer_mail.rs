//! The line under the rows of a file panel while the file under the cursor has a mail or a
//! filing to tell: what is known about the file first, the counts of the panel at the right.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Space};
use iced::{alignment, Color, Element, Length};

use crate::kit::text_link;
use crate::palette::Palette;
use crate::theme::{font_size, size, spacing};

/// The state word in its colour and the dim detail behind it, as the line starts.
#[derive(Debug, Clone)]
pub struct FooterState {
    pub word: String,
    pub ink: Color,
}

pub fn panel_footer_mail<'a, M: Clone + 'a>(
    state: Option<FooterState>,
    detail: String,
    link: Option<(&str, M)>,
    counts: String,
    palette: &Palette,
) -> Element<'a, M> {
    let small = |content: String, ink: Color| {
        text(content)
            .size(font_size::SMALL)
            .color(ink)
            .wrapping(Wrapping::None)
    };
    let mut line = row![].align_y(alignment::Vertical::Center);
    let has_state = state.is_some();
    if let Some(shown) = state {
        line = line.push(small(shown.word, shown.ink));
    }
    if !detail.is_empty() {
        let separator = if has_state { " " } else { "" };
        line = line.push(small(format!("{separator}{detail}"), palette.dim_text));
    }
    if let Some((label, on_press)) = link {
        line = line.push(small("  ·  ".to_owned(), palette.dim_text));
        line = line.push(text_link(label.to_owned(), on_press, palette));
    }
    let content = row![
        line,
        Space::new().width(Length::Fill),
        small(counts, palette.dim_text)
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center);
    container(content)
        .padding([0.0, spacing::L])
        .width(Length::Fill)
        .height(Length::Fixed(size::PANEL_FOOTER))
        .align_y(alignment::Vertical::Center)
        .clip(true)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ThemePreset;

    #[test]
    fn the_footer_builds_with_and_without_a_state() {
        let palette = ThemePreset::Dracula.palette();
        let _plain: Element<'_, u8> = panel_footer_mail(
            None,
            "Came by mail".to_owned(),
            None,
            "3 files".to_owned(),
            &palette,
        );
        let _full: Element<'_, u8> = panel_footer_mail(
            Some(FooterState {
                word: "Filed".to_owned(),
                ink: palette.success,
            }),
            "27.11. 14:02".to_owned(),
            Some(("Wrong", 1)),
            "3 files".to_owned(),
            &palette,
        );
    }
}
