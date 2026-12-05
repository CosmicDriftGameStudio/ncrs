//! The head of a page that answers one question: a big figure, a line under it that says what
//! the figure is made of, how far the work is, and the action that goes with it.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Color, Element, Length};

use crate::kit;
use crate::page_text::{bold_line, page_line};
use crate::palette::Palette;
use crate::theme::{font_size, size, spacing};

/// A job that goes on: the bar and what it is on now.
pub struct SummaryProgress {
    /// `0.0` to `1.0`.
    pub fraction: f32,
    pub detail: String,
}

pub struct SummaryHead<'a, M> {
    pub figure: String,
    pub figure_ink: Color,
    pub status: String,
    pub progress: Option<SummaryProgress>,
    /// The button at the right.
    pub action: Element<'a, M>,
}

pub fn summary_head<'a, M: Clone + 'a>(
    head: SummaryHead<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut lines = column![
        bold_line(head.figure, font_size::FIGURE, head.figure_ink),
        page_line(head.status, font_size::BODY, palette.dim_text),
    ]
    .spacing(spacing::XS);
    if let Some(progress) = head.progress {
        lines = lines.push(
            row![
                container(kit::progress_bar(progress.fraction, palette)).width(size::FIELD_WIDE),
                page_line(progress.detail, font_size::SMALL, palette.dim_text),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        );
    }
    container(
        row![lines, Space::new().width(Length::Fill), head.action]
            .spacing(spacing::L)
            .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::M, spacing::XXL])
    .width(Length::Fill)
    .height(size::SUMMARY_HEAD)
    .align_y(alignment::Vertical::Center)
    .into()
}

impl std::fmt::Debug for SummaryProgress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SummaryProgress")
            .field("fraction", &self.fraction)
            .finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for SummaryHead<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SummaryHead")
            .field("figure", &self.figure)
            .finish_non_exhaustive()
    }
}
