//! Words, faces and walking figures hidden in the boxes of a history graph. A box is one column
//! wide and one step high; a sign shows only on boxes the load already fills.

use iced::time::{Duration, Instant};

/// The time of one step of a walking figure.
pub const STEP: Duration = Duration::from_millis(125);
const CELLS_PER_STEP: usize = 2;
/// From this many filled boxes on average, a figure is drawn twice as big.
const BIG_WALKER_GROUND: usize = 20;
/// Below this many boxes a graph hides nothing.
const LOWEST_GRAPH: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    C,
    D,
    F,
    I,
    M,
    N,
    O,
    R,
    S,
    T,
    Space,
    Smile,
    Worried,
    Monster,
}

impl Glyph {
    /// The rows from the top, `1` is a box of the sign.
    fn pattern(self) -> &'static str {
        match self {
            Self::C => "01110 10001 10000 10000 10000 10001 01110",
            Self::D => "11110 10001 10001 10001 10001 10001 11110",
            Self::F => "11111 10000 10000 11110 10000 10000 10000",
            Self::I => "111 010 010 010 010 010 111",
            Self::M => "10001 11011 10101 10101 10001 10001 10001",
            Self::N => "10001 11001 10101 10011 10001 10001 10001",
            Self::O => "01110 10001 10001 10001 10001 10001 01110",
            Self::R => "11110 10001 10001 11110 10100 10010 10001",
            Self::S => "01111 10000 10000 01110 00001 00001 11110",
            Self::T => "11111 00100 00100 00100 00100 00100 00100",
            Self::Space => "00 00 00 00 00 00 00",
            Self::Smile => "0011111100 0100000010 1001001001 1001001001 1000000001 1010000101 1001111001 0100000010 0011111100",
            Self::Worried => "0011111100 0100000010 1001001001 1001001001 1000000001 1001111001 1010000101 0100000010 0011111100",
            Self::Monster => "00100000100 00010001000 00111111100 01101110110 11111111111 10111111101 10100000101 00011011000",
        }
    }

    fn width(self) -> usize {
        self.pattern().split(' ').next().map_or(0, str::len)
    }

    fn height(self) -> usize {
        self.pattern().split(' ').count()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HiddenWord {
    pub glyphs: Vec<Glyph>,
    /// Taken where `glyphs` would only just fit and be hard to read.
    pub short: Option<Vec<Glyph>>,
    /// Boxes per point of a sign, in both directions; a smaller one is taken if it does not fit.
    pub scale: usize,
    /// The middle of the word, as a share of the plot width.
    pub at: f32,
    /// The lowest box of the word, as a share of the plot height.
    pub foot: f32,
}

impl HiddenWord {
    /// The boxes of the word that are filled, as (column from the left, step from the foot).
    /// `cells` and `rows` are the size of the plot the word stands in, `graph_rows` the height of
    /// the whole graph, `measured` whether a column has a value at all and `filled` how many
    /// steps of it the load fills. Without a value under every column of the word it stays away.
    pub fn boxes(
        &self,
        cells: usize,
        rows: usize,
        graph_rows: usize,
        measured: impl Fn(usize) -> bool,
        filled: impl Fn(usize) -> usize,
    ) -> Vec<(usize, usize)> {
        let mut boxes = Vec::new();
        if graph_rows < LOWEST_GRAPH {
            return boxes;
        }
        let foot = (rows as f32 * self.foot).round() as usize;
        let width_of = |glyphs: &[Glyph], scale: usize| {
            let spaced: usize = glyphs.iter().map(|glyph| glyph.width() + 1).sum();
            (spaced * scale).saturating_sub(scale)
        };
        let glyphs = match &self.short {
            Some(short) if width_of(&self.glyphs, self.scale.min(2)) * 4 > cells * 3 => short,
            _ => &self.glyphs,
        };
        let wide = |scale: usize| width_of(glyphs, scale);
        let tall = glyphs.iter().map(|glyph| glyph.height()).max().unwrap_or(0);
        let Some(scale) = (1..=self.scale)
            .rev()
            .find(|&scale| wide(scale) <= cells && foot + tall * scale <= rows)
        else {
            return boxes;
        };
        let middle = cells as f32 * self.at - wide(scale) as f32 / 2.0;
        let mut left = (middle.round().max(0.0) as usize).min(cells - wide(scale));
        if !(left..left + wide(scale)).all(measured) {
            return boxes;
        }
        for glyph in glyphs {
            for (line, pattern) in glyph.pattern().split(' ').enumerate() {
                let base = foot + (glyph.height() - 1 - line) * scale;
                for (point, _) in pattern.chars().enumerate().filter(|(_, on)| *on == '1') {
                    for cell in (left + point * scale..).take(scale) {
                        let top = filled(cell).min(base + scale);
                        boxes.extend((base..top).map(|step| (cell, step)));
                    }
                }
            }
            left += (glyph.width() + 1) * scale;
        }
        boxes
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Walker {
    Cat,
    Astronaut,
    Dino,
}

impl Walker {
    /// The two steps of the walk, as the rows of [`Glyph`] are written.
    fn frames(self) -> [&'static str; 2] {
        match self {
            Self::Cat => [
                "0000000000101 0000000000111 1000000001111 1000000001110 0111111111100 0011111111100 0010100001010 0100010010001",
                "0000000000101 0000000000111 0100000001111 1000000001110 0111111111100 0011111111100 0001100001100 0001100001100",
            ],
            Self::Astronaut => [
                "0111100 1100010 1101011 1100010 0111100 1111110 1011101 0111100 0100100 1100110",
                "0111100 1100010 1101011 1100010 0111100 0111110 0111101 0111100 0011000 0011100",
            ],
            Self::Dino => [
                "000000111110 000000110111 000000111111 100000111000 110001111100 111011110100 011111110000 001111100000 000110110000 000100011000",
                "000000111110 000000110111 000000111111 100000111000 110001111100 111011110100 011111110000 001111100000 000110110000 000011001000",
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Walk {
    pub who: Walker,
    pub since: Instant,
    /// Where the figure stands, when it is not the clock that says so: a picture of it must not
    /// depend on how long it takes to draw.
    pub held: Option<Duration>,
}

/// The filled boxes of a figure `elapsed` after it set out, as (column from the left, step from
/// the foot). It walks on the zero line, in at the first filled column; `None` once it has left at the right.
pub fn walker_boxes(
    who: Walker,
    elapsed: Duration,
    cells: usize,
    filled: impl Fn(usize) -> usize,
) -> Option<Vec<(usize, usize)>> {
    let ground: usize = (0..cells).map(&filled).sum();
    let scale = if ground >= BIG_WALKER_GROUND * cells {
        2
    } else {
        1
    };
    let steps = elapsed
        .as_millis()
        .checked_div(STEP.as_millis())
        .unwrap_or(0) as usize;
    let [first, second] = who.frames();
    let pattern = if steps.is_multiple_of(2) {
        first
    } else {
        second
    };
    let wide = first.split(' ').next().map_or(0, str::len) * scale;
    let tall = pattern.split(' ').count();
    let first_filled = (0..cells).find(|&cell| filled(cell) > 0).unwrap_or(0);
    let travelled = first_filled.saturating_add(steps.saturating_mul(CELLS_PER_STEP));
    if travelled >= cells + wide {
        return None;
    }
    let mut boxes = Vec::new();
    for (line, points) in pattern.split(' ').enumerate() {
        let base = (tall - 1 - line) * scale;
        for (point, _) in points.chars().enumerate().filter(|(_, on)| *on == '1') {
            let right = travelled + point * scale;
            for cell in (right..right + scale).filter_map(|cell| cell.checked_sub(wide)) {
                if cell < cells {
                    let top = filled(cell).min(base + scale);
                    boxes.extend((base..top).map(|step| (cell, step)));
                }
            }
        }
    }
    Some(boxes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(scale: usize) -> HiddenWord {
        HiddenWord {
            glyphs: vec![Glyph::N],
            short: None,
            scale,
            at: 0.5,
            foot: 0.0,
        }
    }

    #[test]
    fn a_walker_sets_out_at_the_first_filled_column() {
        let half = |cell: usize| if cell < 50 { 0 } else { 30 };
        let drawn = walker_boxes(Walker::Cat, STEP * 4, 100, half);
        assert!(drawn.is_some_and(|cells| !cells.is_empty()));
    }

    #[test]
    fn empty_columns_show_nothing() {
        assert!(word(2).boxes(40, 30, 30, |_| true, |_| 0).is_empty());
    }

    #[test]
    fn the_filled_boxes_are_the_word_cut_with_the_columns() {
        let whole = word(2).boxes(40, 30, 30, |_| true, |_| 30);
        let half = word(2).boxes(40, 30, 30, |_| true, |cell| if cell < 20 { 5 } else { 0 });
        let expected: Vec<_> = whole
            .iter()
            .copied()
            .filter(|&(cell, step)| cell < 20 && step < 5)
            .collect();
        assert!(!expected.is_empty());
        assert_eq!(half, expected);
    }

    #[test]
    fn a_narrow_or_low_graph_takes_the_smaller_word_and_then_none() {
        let small = word(1).boxes(9, 30, 30, |_| true, |_| 30);
        assert!(!small.is_empty());
        assert_eq!(word(2).boxes(9, 30, 30, |_| true, |_| 30), small);
        assert!(word(2).boxes(4, 30, 30, |_| true, |_| 30).is_empty());
        assert!(word(1).boxes(40, 23, 23, |_| true, |_| 23).is_empty());
    }

    #[test]
    fn a_word_that_only_just_fits_gives_way_to_its_short_form() {
        let long = HiddenWord {
            glyphs: vec![Glyph::N; 3],
            ..word(2)
        };
        let both = HiddenWord {
            short: Some(vec![Glyph::N]),
            ..long.clone()
        };
        assert_eq!(
            both.boxes(40, 30, 30, |_| true, |_| 30),
            word(2).boxes(40, 30, 30, |_| true, |_| 30)
        );
        assert_eq!(
            both.boxes(80, 30, 30, |_| true, |_| 30),
            long.boxes(80, 30, 30, |_| true, |_| 30)
        );
    }

    fn walked(steps: u32, ground: usize) -> Option<Vec<(usize, usize)>> {
        walker_boxes(Walker::Astronaut, STEP * steps, 40, |_| ground)
    }

    fn leftmost(boxes: Option<Vec<(usize, usize)>>) -> Option<usize> {
        boxes?.into_iter().map(|(cell, _)| cell).min()
    }

    #[test]
    fn a_figure_comes_from_the_left_crosses_and_is_gone() {
        assert_eq!(walked(0, 10), Some(Vec::new()));
        assert_eq!(leftmost(walked(10, 10)), Some(13));
        assert!(walked(23, 10).is_some());
        assert_eq!(walked(24, 10), None);
    }

    #[test]
    fn a_word_waits_until_every_column_under_it_has_a_value() {
        assert!(word(2)
            .boxes(40, 30, 30, |cell| cell >= 20, |_| 30)
            .is_empty());
    }

    #[test]
    fn a_figure_darkens_only_filled_boxes() {
        assert_eq!(walked(10, 0), Some(Vec::new()));
        let low = walked(10, 3).unwrap_or_default();
        assert!(!low.is_empty() && low.iter().all(|&(_, step)| step < 3));
    }
}
