//! The list of proposals below an address input.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

#[derive(Debug, Clone, Copy)]
pub struct Suggestion<'a> {
    pub name: &'a str,
    /// What is known of the address, like how many mails there are.
    pub detail: &'a str,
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
