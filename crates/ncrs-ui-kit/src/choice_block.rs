//! The block under a row that asks for a decision: an indented frame with a heading and numbered
//! options, each with a half line under it that says what happens.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use crate::{APP_FONT, APP_FONT_BOLD};

/// What an option sends and shows.
#[derive(Debug)]
pub struct ChoiceOption<M> {
    /// The digit on the cap in front of the label.
    pub key: &'static str,
    pub label: String,
    /// The half line under the label.
    pub detail: String,
    /// The option destroys something: label and cap in the error colour.
    pub danger: bool,
    /// The keyboard is on it, it is what Enter does.
    pub marked: bool,
    pub on_press: M,
}

/// The block: `heading` and the dim `note` behind it, then the options. `indent` is the room left
/// of the frame, in the column where the row above starts its text.
pub fn choice_block<'a, M: Clone + 'a>(
    heading: &str,
    note: &str,
    options: Vec<ChoiceOption<M>>,
    indent: f32,
    palette: &Palette,
) -> Element<'a, M> {
    let mut lines = column![row![
        text(heading.to_owned())
            .size(font_size::BODY)
            .font(APP_FONT_BOLD)
            .wrapping(Wrapping::None),
        text(note.to_owned())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)]
    .spacing(spacing::XS);
    for option in options {
        lines = lines.push(option_row(option, palette));
    }
    row![
        Space::new().width(indent),
        container(lines)
            .padding([spacing::M, spacing::L])
            .width(Length::Fill)
            .style(theme::outlined(palette)),
    ]
    .padding([spacing::XS, 0.0])
    .into()
}

fn option_row<'a, M: Clone + 'a>(option: ChoiceOption<M>, palette: &Palette) -> Element<'a, M> {
    let ink = if option.danger {
        palette.error
    } else {
        palette.text
    };
    let label = row![
        kit::key_cap::<M>(option.key, palette),
        text(option.label)
            .size(font_size::BODY)
            .font(APP_FONT)
            .color(ink)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let detail = row![
        Space::new().width(spacing::XL),
        text(option.detail)
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::Word),
    ];
    let content = column![label, detail].spacing(spacing::XS);
    let marked = option.marked;
    let outline = if option.danger {
        palette.error
    } else {
        palette.dim_text
    };
    let framed = container(content)
        .padding([spacing::XS, spacing::M])
        .width(Length::Fill)
        .style(move |theme: &iced::Theme| {
            if marked {
                theme::outlined_in(outline)(theme)
            } else {
                iced::widget::container::Style::default()
            }
        });
    button(framed)
        .padding(0)
        .on_press(option.on_press)
        .style(theme::named_link_button(palette))
        .width(Length::Fill)
        .into()
}
