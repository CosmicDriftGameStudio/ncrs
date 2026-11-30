//! The head of the compose form while a mail is sent, and after.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::kit::{self, Icon};
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use crate::APP_FONT_BOLD;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SendPhase {
    /// Sending, `0.0` to `1.0` done; `angle` turns the spinner.
    Sending {
        fraction: f32,
        angle: f32,
    },
    Sent,
    Failed,
}

pub struct SendProgress<'a, M> {
    pub phase: SendPhase,
    pub title: &'a str,
    pub detail: Option<&'a str>,
    /// Buttons at the right end: open the sent mail, send again.
    pub actions: Vec<Element<'a, M>>,
}

impl<M> std::fmt::Debug for SendProgress<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SendProgress")
            .field("phase", &self.phase)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

pub fn send_progress_header<'a, M: Clone + 'a>(
    progress: SendProgress<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let (glyph, outline) = match progress.phase {
        SendPhase::Sending { angle, .. } => (
            kit::icon_rotated(Icon::Loader, palette.primary_button().0, angle),
            palette.border_inactive,
        ),
        SendPhase::Sent => (
            kit::icon(Icon::CircleCheck, palette.success),
            palette.success,
        ),
        SendPhase::Failed => (kit::icon(Icon::TriangleAlert, palette.error), palette.error),
    };
    let mut words = column![text(progress.title.to_owned())
        .size(font_size::BODY)
        .font(APP_FONT_BOLD)
        .wrapping(Wrapping::None)]
    .spacing(spacing::XS)
    .width(Length::Fill);
    if let Some(detail) = progress.detail {
        words = words.push(
            text(detail.to_owned())
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        );
    }
    if let SendPhase::Sending { fraction, .. } = progress.phase {
        words = words.push(kit::progress_bar(fraction, palette));
    }
    let actions = iced::widget::Row::with_children(progress.actions)
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center);
    container(
        row![glyph, words, Space::new().width(spacing::M), actions]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::M, spacing::L])
    .width(Length::Fill)
    .style(theme::outlined_in(outline))
    .into()
}
