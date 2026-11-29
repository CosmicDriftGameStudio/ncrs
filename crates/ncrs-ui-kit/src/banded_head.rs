//! The head of a full-width page: one line on the dark band of the bars, edge to edge, with a rule
//! under it. The result of a run uses it; the dialog frame has its own band.

use iced::widget::{column, container};
use iced::{Element, Length};

use crate::palette::Palette;
use crate::theme::{self, spacing};

pub fn banded_head<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    column![
        container(content)
            .padding([spacing::M, spacing::XL])
            .width(Length::Fill)
            .style(theme::sidebar(palette)),
        theme::horizontal_rule(palette.border_inactive),
    ]
    .into()
}
