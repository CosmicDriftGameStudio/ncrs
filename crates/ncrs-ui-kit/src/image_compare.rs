//! Before and after of an image file, side by side: what a diff shows for a
//! binary file the preview can decode.
use iced::widget::image::Handle;
use iced::widget::{column, container, image, row, text};
use iced::{alignment, ContentFit, Element, Length};

use crate::palette::Palette;
use crate::theme::{font_size, spacing};

/// One side: its title, its picture, and the words for a side that does not exist.
#[derive(Debug)]
pub struct ImageSide {
    pub title: String,
    pub picture: Option<Handle>,
    /// Shown where the file has no such side: "Added" before, "Deleted" after.
    pub absent: String,
}

/// The two sides, each scaled down to fit its half and never enlarged.
pub fn image_compare<'a, M: 'a>(
    before: ImageSide,
    after: ImageSide,
    palette: &Palette,
) -> Element<'a, M> {
    let side = |side: ImageSide| -> Element<'a, M> {
        let body: Element<'a, M> = match side.picture {
            Some(handle) => image(handle)
                .content_fit(ContentFit::ScaleDown)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            None => text(side.absent)
                .size(font_size::BODY)
                .color(palette.dim_text)
                .into(),
        };
        column![
            text(side.title)
                .size(font_size::SMALL)
                .color(palette.dim_text),
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center),
        ]
        .spacing(spacing::XS)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };
    container(row![side(before), side(after)].spacing(spacing::L))
        .padding(spacing::M)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
