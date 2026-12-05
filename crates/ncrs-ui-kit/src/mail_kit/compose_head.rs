//! The head line of the mail form: what the form is, how the send stands, and the buttons of a failed send.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, text, Row, Space};
use iced::{alignment, Element, Length};

use crate::kit::{self, Icon};
use crate::palette::Palette;
use crate::theme::{font_size, spacing};
use crate::APP_FONT_BOLD;

/// How the head reads: a plain form, or a send in one of its three states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadTone {
    /// No status of its own: the detail follows the title on the same line.
    Plain,
    Sending {
        /// `0.0` to `1.0` of the mail that is out.
        fraction: f32,
    },
    Sent,
    Failed,
}

pub struct ComposeHead<'a, M> {
    pub title: &'a str,
    pub tone: HeadTone,
    /// The coloured words after the title: "Wird gesendet · 412 von 861 KB".
    pub status: &'a str,
    pub detail: &'a str,
    /// Dim, at the right end of the line.
    pub right: &'a str,
    /// Buttons and links before the right end.
    pub actions: Vec<Element<'a, M>>,
    /// The send state stands in a row of its own below the title row, which then keeps the
    /// words after the title and the right end.
    pub banner: Option<BannerHead<'a>>,
}

/// What the title row holds when the send state has a row of its own.
#[derive(Debug, Clone, Copy)]
pub struct BannerHead<'a> {
    /// Dim, right after the title: "Firma · Re: Angebot".
    pub after_title: &'a str,
}

impl<M> std::fmt::Debug for ComposeHead<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComposeHead")
            .field("title", &self.title)
            .field("tone", &self.tone)
            .finish_non_exhaustive()
    }
}

pub fn compose_head<'a, M: Clone + 'a>(
    head: ComposeHead<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let (state_icon, ink) = match head.tone {
        HeadTone::Plain => (None, palette.dim_text),
        HeadTone::Sending { .. } => (
            Some(kit::icon_rotated(
                Icon::Loader,
                palette.primary_button().0,
                0.0,
            )),
            palette.primary_button().0,
        ),
        HeadTone::Sent => (
            Some(kit::icon(Icon::CircleCheck, palette.success)),
            palette.success,
        ),
        HeadTone::Failed => (
            Some(kit::icon(Icon::TriangleAlert, palette.error)),
            palette.error,
        ),
    };
    let piece = |content: &'a str, color: iced::Color| {
        text(content)
            .size(font_size::BODY)
            .color(color)
            .wrapping(Wrapping::None)
    };
    if let Some(banner) = head.banner {
        return banner_head(head, banner, piece, palette, ink);
    }
    let mut line = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(glyph) = state_icon {
        line = line.push(glyph);
    }
    line = line.push(
        text(head.title)
            .size(font_size::BODY)
            .font(APP_FONT_BOLD)
            .wrapping(Wrapping::None),
    );
    let detail_inline = head.tone == HeadTone::Plain;
    let status_wraps = !head.status.is_empty() && !(detail_inline && !head.detail.is_empty());
    if status_wraps {
        line = line.push(
            text(head.status)
                .size(font_size::BODY)
                .color(ink)
                .width(Length::Fill)
                .wrapping(Wrapping::Word),
        );
    } else if !head.status.is_empty() {
        line = line.push(piece(head.status, ink));
    }
    if detail_inline && !head.detail.is_empty() {
        line = line.push(piece(head.detail, palette.dim_text));
    }
    if !status_wraps {
        line = line.push(Space::new().width(Length::Fill));
    }
    for action in head.actions {
        line = line.push(action);
    }
    if !head.right.is_empty() {
        line = line.push(piece(head.right, palette.dim_text));
    }
    let mut block = column![line].spacing(spacing::XS);
    if let HeadTone::Sending { fraction } = head.tone {
        block = block.push(kit::progress_bar(fraction, palette));
    }
    if !detail_inline && !head.detail.is_empty() {
        block = block.push(
            text(head.detail)
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        );
    }
    container(block).width(Length::Fill).into()
}

/// The title row with the words after it and the right end; the status, the detail and the
/// buttons in a row below it.
fn banner_head<'a, M: Clone + 'a>(
    head: ComposeHead<'a, M>,
    banner: BannerHead<'a>,
    piece: impl Fn(&'a str, iced::Color) -> iced::widget::Text<'a>,
    palette: &Palette,
    ink: iced::Color,
) -> Element<'a, M> {
    let mut title_row = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .push(
            text(head.title)
                .size(font_size::BODY)
                .font(APP_FONT_BOLD)
                .wrapping(Wrapping::None),
        );
    if !banner.after_title.is_empty() {
        title_row = title_row.push(piece(banner.after_title, palette.dim_text));
    }
    title_row = title_row.push(Space::new().width(Length::Fill));
    if !head.right.is_empty() {
        title_row = title_row.push(piece(head.right, palette.dim_text));
    }
    let mut state_row = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    // With buttons behind it the status takes the room that is left and wraps, so they stay whole.
    let status_wraps =
        !head.status.is_empty() && (head.detail.is_empty() || !head.actions.is_empty());
    if status_wraps {
        state_row = state_row.push(
            text(head.status)
                .size(font_size::BODY)
                .color(ink)
                .width(Length::Fill)
                .wrapping(Wrapping::Word),
        );
    } else if !head.status.is_empty() {
        state_row = state_row.push(piece(head.status, ink));
    }
    if !head.detail.is_empty() {
        if !head.status.is_empty() {
            state_row = state_row.push(piece("\u{b7}", palette.dim_text));
        }
        state_row = state_row.push(piece(head.detail, palette.dim_text));
    }
    if !status_wraps {
        state_row = state_row.push(Space::new().width(Length::Fill));
    }
    for action in head.actions {
        state_row = state_row.push(action);
    }
    container(column![title_row, state_row].spacing(spacing::M))
        .width(Length::Fill)
        .into()
}
