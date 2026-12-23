//! The colors of the history graphs and core bars. All of them are derived from the palette, so a
//! preset or a user's own colors recolor the graphs with the rest of the window; in Dracula they
//! come out as lilac turning almost white, and lilac turning orange while busy.

use iced::widget::canvas::{self, gradient, Frame, Path};
use iced::{Color, Point, Rectangle};

use super::{disabled_ink, git, mix};
use crate::palette::{contrast_ratio, Palette};

/// What each channel of the purple keeps at the foot of a graph: deeper and a little bluer.
const FOOT_RED: f32 = 0.59;
const FOOT_GREEN: f32 = 0.62;
const FOOT_BLUE: f32 = 0.81;
/// How much of the text color the top of a calm graph takes.
const CALM_TOP_SHARE: f32 = 0.7;
const EMPTY_CORE_SHARE: f32 = 0.25;
const GRID_SHARE: f32 = 0.3;
const BASELINE_SHARE: f32 = 0.9;
/// Below this ratio the lilac is lost on the cursor fill and the cursor ink is taken instead.
const ROW_CONTRAST: f32 = 2.0;

/// How strongly the part between the mean and the peak of a column shows.
pub const PEAK_ALPHA: f32 = 0.4;
/// How much of the ground lies on a box of a hidden word, on a ramp and on a single color.
pub const HIDDEN_ALPHA: f32 = 0.3;
pub const HIDDEN_FLAT_ALPHA: f32 = 0.24;

/// The color stops of a graph from its foot (0) to its top (1).
pub fn ramp(palette: &Palette, busy: bool) -> Vec<(f32, Color)> {
    let purple = git::purple(palette);
    let foot = Color {
        r: purple.r * FOOT_RED,
        g: purple.g * FOOT_GREEN,
        b: purple.b * FOOT_BLUE,
        a: purple.a,
    };
    if busy {
        let orange = git::orange();
        vec![(0.0, foot), (0.4, purple), (0.72, orange), (1.0, orange)]
    } else {
        let top = mix(palette.text, purple, CALM_TOP_SHARE);
        vec![(0.0, foot), (0.45, purple), (1.0, top)]
    }
}

/// The part of a core bar that is not in use.
pub fn empty_core(palette: &Palette, ground: Color) -> Color {
    mix(palette.dim_text, ground, EMPTY_CORE_SHARE)
}

pub fn grid_line(palette: &Palette, ground: Color) -> Color {
    mix(palette.dim_text, ground, GRID_SHARE)
}

/// The zero line of two mirrored series.
pub fn zero_line(palette: &Palette, ground: Color) -> Color {
    mix(palette.dim_text, ground, BASELINE_SHARE)
}

/// Scale, time and gap texts.
pub fn label_ink(palette: &Palette, ground: Color) -> Color {
    disabled_ink(palette, ground)
}

/// The ink of a small history in the cursor row; `None` keeps the ramp.
pub fn cursor_row_ink(palette: &Palette) -> Option<Color> {
    (contrast_ratio(git::purple(palette), palette.cursor) < ROW_CONTRAST)
        .then_some(palette.cursor_text)
}

/// One path of all of `rects`, so one paint is filled once however many columns it covers.
pub fn path_of(rects: &[Rectangle]) -> Path {
    Path::new(|builder| {
        for rect in rects {
            builder.rectangle(rect.position(), rect.size());
        }
    })
}

/// Fills `rects` with the color stops laid from `foot` to `top`.
pub fn fill_ramp(
    frame: &mut Frame,
    rects: &[Rectangle],
    stops: &[(f32, Color)],
    (foot, top): (f32, f32),
    alpha: f32,
) {
    if rects.is_empty() {
        return;
    }
    let ramp = stops.iter().fold(
        gradient::Linear::new(Point::new(0.0, foot), Point::new(0.0, top)),
        |ramp, (offset, color)| ramp.add_stop(*offset, color.scale_alpha(alpha)),
    );
    frame.fill(&path_of(rects), canvas::Gradient::Linear(ramp));
}
