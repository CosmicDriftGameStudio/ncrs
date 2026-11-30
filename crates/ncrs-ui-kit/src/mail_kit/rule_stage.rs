//! How far a rule has come ("OK 2 of 3") and how well its hits back it.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Color, Element};

use crate::badge_dot::badge_dot;
use crate::palette::Palette;
use crate::stacked_bar::{stacked_bar, BarSegment};
use crate::theme::{self, font_size, size, spacing};

const STAGE_DOT: f32 = 8.0;
const EVIDENCE_PORTION_SCALE: u64 = 1000;

/// The dots of a stage: `done` of `of` filled, and the words after them. A
/// finished stage is drawn in the color of what worked.
pub fn stage_dots<'a, M: 'a>(
    done: usize,
    of: usize,
    label: &str,
    palette: &Palette,
) -> Element<'a, M> {
    let filled: Color = if done >= of {
        palette.success
    } else {
        palette.primary_button().0
    };
    let dots = (0..of).map(|place| {
        badge_dot(
            if place < done {
                filled
            } else {
                palette.border_inactive
            },
            STAGE_DOT,
        )
    });
    row![
        row(dots).spacing(spacing::XS),
        text(label.to_owned())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// How sure a rule is, from its hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceLevel {
    Sure,
    Check,
    Unsure,
}

fn level_color(level: EvidenceLevel, palette: &Palette) -> Color {
    match level {
        EvidenceLevel::Sure => palette.success,
        EvidenceLevel::Check => theme::git::orange(),
        EvidenceLevel::Unsure => palette.error,
    }
}

/// The share of `hits` in `of` as a bar, and `label` ("48 of 50 · 96 %") beside it.
pub fn evidence_bar<'a, M: 'a>(
    hits: u64,
    of: u64,
    level: EvidenceLevel,
    label: &str,
    palette: &Palette,
) -> Element<'a, M> {
    let rest = of.saturating_sub(hits);
    let bar = stacked_bar(
        &[
            BarSegment {
                portion: hits * EVIDENCE_PORTION_SCALE,
                color: level_color(level, palette),
            },
            BarSegment {
                portion: rest * EVIDENCE_PORTION_SCALE,
                color: palette.border_inactive,
            },
        ],
        palette,
    );
    row![
        container(bar).width(size::EVIDENCE_BAR),
        text(label.to_owned())
            .size(font_size::SMALL)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}
