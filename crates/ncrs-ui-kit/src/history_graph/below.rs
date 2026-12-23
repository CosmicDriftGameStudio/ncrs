//! The strip that hangs under the zero line: its height to the pixel and its color by depth.

use iced::widget::canvas::Frame;
use iced::widget::text::Alignment;
use iced::{Color, Point, Rectangle, Size};

use super::{
    column_rects_by, label, BaseData, Plot, Rows, Series, LEVEL_STEP, SCALE_GUTTER, SCALE_TEXT_GAP,
};
use crate::palette::Palette;
use crate::theme::graph::{self, path_of};
use crate::theme::{font_size, git};

/// What hangs under the zero line on a scale of its own, [`crate::theme::size::GRAPH_BELOW`] high.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Below {
    /// Its `max` is the foot of the strip.
    pub series: Series,
    /// Beside the strip, in its color.
    pub title: String,
    /// The text of `max`.
    pub top: String,
    /// Turns the deeper boxes from orange into the error color.
    pub heat: Option<Heat>,
}

/// A color that follows how much a value stands for, whatever the scale it is drawn on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heat {
    /// Added to a value before it is held against `from` and `to`.
    pub offset: f32,
    /// Orange up to here.
    pub from: f32,
    /// The error color from here on.
    pub to: f32,
}

impl Heat {
    pub fn color(self, value: f32, palette: &Palette) -> Color {
        let span = (self.to - self.from).max(f32::EPSILON);
        let share = ((self.offset + value - self.from) / span).clamp(0.0, 1.0);
        let (cool, hot) = (git::orange(), palette.error);
        let between = |a: f32, b: f32| a + (b - a) * share;
        Color::from_rgb(
            between(cool.r, hot.r),
            between(cool.g, hot.g),
            between(cool.b, hot.b),
        )
    }
}

/// The color of a box of the strip below: that of the value its lower edge stands for.
pub(in crate::history_graph) fn box_color(
    below: &Below,
    index: f32,
    height: f32,
    palette: &Palette,
) -> Color {
    let reached = ((index + 1.0) * LEVEL_STEP / height).min(1.0) * below.series.max;
    below
        .heat
        .map_or_else(git::orange, |heat| heat.color(reached, palette))
}

/// The height of a value where the lowest box of a column is cut: a box of [`LEVEL_STEP`] shows
/// one pixel less, its last being the gap, so the value is spread over the pixels that show.
pub(in crate::history_graph) fn exact_level(value: f32, max: f32, height: f32) -> f32 {
    if max <= 0.0 || value <= 0.0 {
        return 0.0;
    }
    let lit = LEVEL_STEP - 1.0;
    let all = (height / LEVEL_STEP).floor() * lit;
    let shown = ((value / max).clamp(0.0, 1.0) * all).round().max(1.0);
    (shown / lit).floor() * LEVEL_STEP + shown.rem_euclid(lit)
}

impl BaseData {
    pub(in crate::history_graph) fn draw_below(
        &self,
        frame: &mut Frame,
        below: &Below,
        width: f32,
        rows: Rows,
    ) {
        let plot = Plot {
            left: self.gutter(),
            right: width,
            top: rows.bottom(),
            height: rows.below,
            upward: false,
        };
        let columns = &below.series.columns;
        let batches = column_rects_by(columns, &[], below.series.max, plot, exact_level);
        let color = git::orange();
        let mut index = 0.0;
        while index * LEVEL_STEP < rows.below {
            let row = Rectangle::new(
                Point::new(0.0, rows.bottom() + index * LEVEL_STEP),
                Size::new(width, LEVEL_STEP),
            );
            let ink = box_color(below, index, rows.below, &self.palette);
            let cut = |rects: &[Rectangle]| -> Vec<Rectangle> {
                rects
                    .iter()
                    .filter_map(|rect| rect.intersection(&row))
                    .collect()
            };
            frame.fill(
                &path_of(&cut(&batches.calm_faint)),
                ink.scale_alpha(graph::PEAK_ALPHA),
            );
            frame.fill(&path_of(&cut(&batches.calm)), ink);
            index += 1.0;
        }
        self.stripes(frame, width, rows.bottom(), rows.below, LEVEL_STEP - 1.0);
        if self.scale.is_none() {
            return;
        }
        let mut side = |content: &str, y: f32, ink: Color| {
            frame.fill_text(label(
                content.to_owned(),
                Point::new(SCALE_GUTTER - SCALE_TEXT_GAP, y),
                ink,
                Alignment::Right,
            ));
        };
        side(&below.title, rows.bottom() + rows.below / 2.0, color);
        side(
            &below.top,
            rows.end() - font_size::SMALL / 2.0,
            graph::label_ink(&self.palette, self.background),
        );
    }
}
