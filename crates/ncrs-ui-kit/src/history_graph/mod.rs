//! The history of one value over time: dense columns colored by height, each as high as the peak
//! of its stretch, with names over the spikes, times below and a cursor. A second series
//! hangs mirrored under a shared zero line.
//!
//! Two canvases lie on each other: the lower one holds everything that only changes with the data
//! and is cached, the upper one the times, the cursor and the tooltip.

mod below;

use std::cell::RefCell;
use std::fmt;

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path};
use iced::widget::{stack, text::Alignment};
use iced::{
    alignment, mouse, window, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
};

pub use below::{Below, Heat};

use crate::graph_names::{place_names, text_width};
use crate::palette::Palette;
use crate::pixel_words::{walker_boxes, HiddenWord, Walk, STEP};
use crate::theme::graph::{self, fill_ramp, path_of};
use crate::theme::{font_size, git, size, spacing};

/// One column and the gap after it.
pub const COLUMN_STEP: f32 = 4.0;
const COLUMN_WIDTH: f32 = 3.0;
/// The room of the scale texts left of the columns.
pub const SCALE_GUTTER: f32 = 56.0;

/// The height of one step of a column; its last pixel is the gap to the next one.
pub const LEVEL_STEP: f32 = 4.0;
/// The lower plot of two mirrored series keeps this much room, also with nothing in it.
const LOWEST_BELOW: f32 = 3.0 * LEVEL_STEP;
/// A value above this share of the maximum shows at least one step.
const VISIBLE_SHARE: f32 = 0.002;

/// The width of a character of the monospace app font per point of font size.
const CHAR_SHARE: f32 = 0.6;
/// A time closer than this to the time of the cursor is left out.
const CURSOR_CLEARANCE: f32 = 60.0;
const CURSOR_TEXT_MARGIN: f32 = 24.0;
/// A time closer than this to the scale is left out.
const FIRST_TICK_MARGIN: f32 = 14.0;
/// From this height on a gap says what it is.
const GAP_LABEL_HEIGHT: f32 = 60.0;
const GAP_LABEL_DROP: f32 = 10.0;
pub const SCALE_TEXT_GAP: f32 = 7.0;
const AXIS_TEXT_TOP: f32 = 3.0;
const TOOLTIP_OFFSET: f32 = 10.0;
/// The height of a line of text per point of font size.
const LINE_SHARE: f32 = 1.3;

/// Whether a text of the scale fits left of the columns. A longer one loses its
/// first letters in the window, which the renderer of the picture tests does
/// not show.
pub fn fits_gutter(text: &str) -> bool {
    text.chars().count() as f32 * font_size::SMALL * CHAR_SHARE <= SCALE_GUTTER - SCALE_TEXT_GAP
}

/// One column of a graph: what was measured in its stretch of time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Column {
    pub mean: f32,
    pub peak: f32,
}

/// The columns of one value, oldest first; `None` is a time in which nothing was measured.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Series {
    pub columns: Vec<Option<Column>>,
    pub max: f32,
}

/// The texts at the top, the middle and the zero line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scale {
    pub top: String,
    pub middle: String,
    pub zero: String,
}

/// The name over a spike; `from` and `to` are shares of the plot width.
#[derive(Debug, Clone, PartialEq)]
pub struct PeakName {
    pub from: f32,
    pub to: f32,
    pub text: String,
}

/// The words in the middle of a time without measurements.
#[derive(Debug, Clone, PartialEq)]
pub struct GapLabel {
    pub from: f32,
    pub to: f32,
    pub text: String,
}

/// A time on the axis; `at` is a share of the plot width, 1 is set flush right.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub at: f32,
    pub text: String,
}

/// The chosen time.
#[derive(Debug, Clone, PartialEq)]
pub struct Cursor {
    pub at: f32,
    pub text: String,
}

/// Everything a graph shows. All texts arrive finished.
pub struct HistoryGraph<'a, M> {
    pub up: Series,
    /// Hangs under the zero line in pink while `up` turns cyan.
    pub down: Option<Series>,
    /// Not for mirrored graphs.
    pub below: Option<Below>,
    /// `None` draws a bare strip: no scale, no lines, the columns from the left edge.
    pub scale: Option<Scale>,
    /// What the graph lies on; it also cuts the columns into steps.
    pub background: Color,
    /// Per column of `up`: drawn in the busy ramp. A graph with `busy` or `names` keeps the strip
    /// for names free, so it does not jump when a name appears.
    pub busy: Vec<bool>,
    pub names: Vec<PeakName>,
    pub gaps: Vec<GapLabel>,
    /// Empty leaves out the axis and its height.
    pub ticks: Vec<Tick>,
    pub cursor: Option<Cursor>,
    /// Shows on the boxes the upper series fills; it says nothing about the values.
    pub hidden: Option<HiddenWord>,
    /// A figure walking through the filled boxes of the upper series, in place of the word; the
    /// canvas moves it by itself. Mirrored graphs have none.
    pub walk: Option<Walk>,
    /// A click or drag, as the share of the plot width.
    pub on_pick: Option<Box<dyn Fn(f32) -> M + 'a>>,
    /// The tooltip for the share of the plot width under the pointer.
    pub on_hover: Option<Box<dyn Fn(f32) -> String + 'a>>,
}

impl<M> fmt::Debug for HistoryGraph<'_, M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryGraph")
            .field("columns", &self.up.columns.len())
            .field("mirrored", &self.down.is_some())
            .finish_non_exhaustive()
    }
}

/// How many columns fit right of the scale of a graph this wide.
pub fn columns_in(width: f32) -> usize {
    ((width - SCALE_GUTTER).max(0.0) / COLUMN_STEP).floor() as usize
}

/// The height of a column in whole steps.
pub fn level(value: f32, max: f32, height: f32) -> f32 {
    if max.is_nan() || max <= 0.0 {
        return 0.0;
    }
    let mut steps = ((value / max).clamp(0.0, 1.0) * height / LEVEL_STEP).round();
    if value > max * VISIBLE_SHARE {
        steps = steps.max(1.0);
    }
    (steps * LEVEL_STEP).min(height)
}

/// The share of the plot width at `x`; left of the plot is 0, right of it 1.
fn fraction_at(x: f32, width: f32, gutter: f32) -> f32 {
    if width <= gutter {
        return 0.0;
    }
    ((x - gutter) / (width - gutter)).clamp(0.0, 1.0)
}

fn x_of(fraction: f32, width: f32, gutter: f32) -> f32 {
    gutter + (width - gutter).max(0.0) * fraction
}

/// The heights of the upper and the lower plot of two mirrored series, one pixel of zero line
/// between them: the lower one as high as its values need next to the upper scale, at least
/// [`LOWEST_BELOW`].
fn split_mirrored(height: f32, up_max: f32, down_max: f32) -> (f32, f32) {
    let sum = up_max + down_max;
    let share = if sum > 0.0 { up_max / sum } else { 0.5 };
    let exact = ((height - 1.0) * share / LEVEL_STEP).floor() * LEVEL_STEP;
    let highest = ((height - 1.0 - LOWEST_BELOW) / LEVEL_STEP).floor() * LEVEL_STEP;
    let up = exact.min(highest).max(LEVEL_STEP);
    (up, (height - up - 1.0).max(0.0))
}

/// The highest value a series shows.
fn highest_of(series: &Series) -> f32 {
    series
        .columns
        .iter()
        .flatten()
        .fold(0.0, |high, column| high.max(column.peak).max(column.mean))
}

/// The first row below the top of an upper plot that the step gaps are cut into.
fn first_stripe(height: f32) -> f32 {
    (height - 1.0).rem_euclid(LEVEL_STEP)
}

/// `y` moved off a step gap, which would erase a grid line lying in it.
fn clear_of_stripes(y: f32, top: f32, height: f32) -> f32 {
    let rounded = y.round();
    if (rounded - top - first_stripe(height)).rem_euclid(LEVEL_STEP) < 0.5 {
        rounded + 1.0
    } else {
        rounded
    }
}

/// Where the columns of one series are drawn.
#[derive(Debug, Clone, Copy)]
struct Plot {
    left: f32,
    right: f32,
    top: f32,
    height: f32,
    /// Growing up from the bottom, otherwise down from the top.
    upward: bool,
}

/// The rectangles of one series, gathered by paint so each paint is filled once.
#[derive(Debug, Default)]
struct Batches {
    calm: Vec<Rectangle>,
    busy: Vec<Rectangle>,
}

fn column_rects(columns: &[Option<Column>], busy: &[bool], max: f32, plot: Plot) -> Batches {
    column_rects_by(columns, busy, max, plot, level)
}

fn column_rects_by(
    columns: &[Option<Column>],
    busy: &[bool],
    max: f32,
    plot: Plot,
    level_of: fn(f32, f32, f32) -> f32,
) -> Batches {
    let mut batches = Batches::default();
    let count = columns.len();
    for (index, column) in columns.iter().enumerate() {
        let x = plot.right - (count - index) as f32 * COLUMN_STEP;
        let Some(measured) = column else { continue };
        if x < plot.left {
            continue;
        }
        let height = level_of(measured.peak, max, plot.height);
        if height <= 0.0 {
            continue;
        }
        let y = if plot.upward {
            plot.top + plot.height - height
        } else {
            plot.top
        };
        let rect = Rectangle::new(Point::new(x, y), Size::new(COLUMN_WIDTH, height));
        if busy.get(index).copied().unwrap_or(false) {
            batches.busy.push(rect);
        } else {
            batches.calm.push(rect);
        }
    }
    batches
}

/// The columns of boxes of a plot, and the steps of each that a series fills.
fn filled_boxes(
    columns: &[Option<Column>],
    max: f32,
    plot: Plot,
) -> (usize, impl Fn(usize) -> usize + '_) {
    let cells = ((plot.right - plot.left).max(0.0) / COLUMN_STEP).floor() as usize;
    let filled = move |cell: usize| {
        (cell + columns.len())
            .checked_sub(cells)
            .and_then(|index| columns.get(index).copied().flatten())
            .map_or(0, |column| steps_in(level(column.peak, max, plot.height)))
    };
    (cells, filled)
}

fn steps_in(height: f32) -> usize {
    (height / LEVEL_STEP).floor() as usize
}

fn box_rect(cells: usize, plot: Plot, (cell, step): (usize, usize)) -> Rectangle {
    let x = plot.right - (cells - cell) as f32 * COLUMN_STEP;
    let y = plot.top + plot.height - (step + 1) as f32 * LEVEL_STEP;
    Rectangle::new(Point::new(x, y), Size::new(COLUMN_WIDTH, LEVEL_STEP))
}

/// The boxes of `word` that the columns of an upward plot fill.
fn hidden_rects(
    word: &HiddenWord,
    columns: &[Option<Column>],
    max: f32,
    plot: Plot,
    graph_height: f32,
) -> Vec<Rectangle> {
    let (cells, filled) = filled_boxes(columns, max, plot);
    let measured = |cell: usize| {
        (cell + columns.len())
            .checked_sub(cells)
            .and_then(|index| columns.get(index))
            .is_some_and(Option::is_some)
    };
    let rows = steps_in(plot.height);
    word.boxes(cells, rows, steps_in(graph_height), measured, filled)
        .into_iter()
        .map(|position| box_rect(cells, plot, position))
        .collect()
}

/// The vertical parts of a graph: names, plot, times.
#[derive(Debug, Clone, Copy)]
struct Rows {
    plot_top: f32,
    plot_height: f32,
    /// The strip under the zero line.
    below: f32,
}

impl Rows {
    fn new(height: f32, has_names: bool, has_axis: bool, has_below: bool) -> Self {
        let below = if has_below { size::GRAPH_BELOW } else { 0.0 };
        let names = if has_names { size::GRAPH_NAMES } else { 0.0 };
        let axis = if has_axis { size::GRAPH_AXIS } else { 0.0 };
        Self {
            plot_top: names,
            plot_height: (height - names - axis - below).max(0.0).floor(),
            below,
        }
    }

    fn bottom(self) -> f32 {
        self.plot_top + self.plot_height
    }

    /// Where the axis starts.
    fn end(self) -> f32 {
        self.bottom() + self.below
    }
}

/// `y` of a text, moved so that the text stays between the top and the bottom.
fn inside_rows(y: f32, rows: Rows) -> f32 {
    let half = font_size::SMALL / 2.0 + 1.0;
    y.min(rows.bottom() - half).max(half)
}

/// A small text of a graph, `position` in its middle height.
pub fn label(content: String, position: Point, color: Color, align_x: Alignment) -> canvas::Text {
    canvas::Text {
        content,
        position,
        color,
        size: font_size::SMALL.into(),
        font: crate::APP_FONT,
        align_x,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    }
}

/// What the lower canvas draws; it is redrawn only when this changes.
#[derive(Debug, Clone, PartialEq)]
struct BaseData {
    up: Series,
    down: Option<Series>,
    below: Option<Below>,
    scale: Option<Scale>,
    background: Color,
    busy: Vec<bool>,
    names: Vec<PeakName>,
    gaps: Vec<GapLabel>,
    has_axis: bool,
    hidden: Option<HiddenWord>,
    palette: Palette,
}

impl BaseData {
    fn gutter(&self) -> f32 {
        if self.scale.is_some() {
            SCALE_GUTTER
        } else {
            0.0
        }
    }

    fn has_names(&self) -> bool {
        !self.names.is_empty() || !self.busy.is_empty()
    }

    fn draw(&self, frame: &mut Frame) {
        let width = frame.width().floor();
        let rows = Rows::new(
            frame.height(),
            self.has_names(),
            self.has_axis,
            self.below.is_some(),
        );
        match &self.down {
            Some(down) => self.draw_mirrored(frame, down, width, rows),
            None => self.draw_single(frame, width, rows),
        }
        self.draw_gap_labels(frame, width, rows);
        self.draw_names(frame, width);
    }

    fn draw_single(&self, frame: &mut Frame, width: f32, rows: Rows) {
        let top = rows.plot_top;
        let height = rows.plot_height;
        let grid = graph::grid_line(&self.palette, self.background);
        let middle = top + height / 2.0;
        if let Some(scale) = &self.scale {
            self.line(frame, width, clear_of_stripes(top, top, height), grid);
            if !scale.middle.is_empty() {
                self.line(frame, width, clear_of_stripes(middle, top, height), grid);
            }
            self.scale_texts(frame, scale, (top, middle, rows.bottom()), rows);
        }
        let plot = Plot {
            left: self.gutter(),
            right: width,
            top,
            height,
            upward: true,
        };
        let batches = column_rects(&self.up.columns, &self.busy, self.up.max, plot);
        let span = (rows.bottom(), top);
        let calm = graph::ramp(&self.palette, false);
        let busy = graph::ramp(&self.palette, true);
        fill_ramp(frame, &batches.calm, &calm, span, 1.0);
        fill_ramp(frame, &batches.busy, &busy, span, 1.0);
        self.draw_hidden(frame, plot, self.up.max, height, graph::HIDDEN_ALPHA);
        self.stripes(frame, width, top, height, first_stripe(height));
        if self.scale.is_some() {
            self.line(frame, width, rows.bottom() - 1.0, grid);
        }
        if let Some(below) = &self.below {
            self.draw_below(frame, below, width, rows);
        }
    }

    fn draw_mirrored(&self, frame: &mut Frame, down: &Series, width: f32, rows: Rows) {
        let top = rows.plot_top;
        let (_, down_height) = split_mirrored(rows.plot_height, self.up.max, highest_of(down));
        // One pixel stands for the same amount above and below, and neither side is clipped.
        let (up_max, up_height) = self.upper(rows.plot_height);
        let per_pixel = up_max / up_height;
        let zero = top + up_height;
        let middle = top + up_height / 2.0;
        if let Some(scale) = &self.scale {
            let grid = graph::grid_line(&self.palette, self.background);
            self.line(frame, width, clear_of_stripes(top, top, up_height), grid);
            self.line(frame, width, clear_of_stripes(middle, top, up_height), grid);
            self.scale_texts(frame, scale, (top, middle, zero), rows);
        }
        let sides = [
            (&self.up, git::cyan(), top, up_height, true),
            (down, self.palette.tagged, zero + 1.0, down_height, false),
        ];
        for (series, color, side_top, height, upward) in sides {
            let plot = Plot {
                left: self.gutter(),
                right: width,
                top: side_top,
                height,
                upward,
            };
            let batches = column_rects(&series.columns, &[], per_pixel * height, plot);
            frame.fill(&path_of(&batches.calm), color);
            if upward {
                let max = per_pixel * height;
                let alpha = graph::HIDDEN_FLAT_ALPHA;
                self.draw_hidden(frame, plot, max, rows.plot_height, alpha);
            }
            let first = if upward {
                first_stripe(height)
            } else {
                LEVEL_STEP - 1.0
            };
            self.stripes(frame, width, side_top, height, first);
        }
        self.line(
            frame,
            width,
            zero,
            graph::zero_line(&self.palette, self.background),
        );
    }

    fn draw_hidden(&self, frame: &mut Frame, plot: Plot, max: f32, graph_height: f32, alpha: f32) {
        let Some(word) = &self.hidden else { return };
        let boxes = hidden_rects(word, &self.up.columns, max, plot, graph_height);
        frame.fill(&path_of(&boxes), self.background.scale_alpha(alpha));
    }

    /// The largest value the upper plot has room for, and its height.
    fn upper(&self, plot_height: f32) -> (f32, f32) {
        let Some(down) = &self.down else {
            return (self.up.max, plot_height);
        };
        let needed = highest_of(down);
        let (up_height, down_height) = split_mirrored(plot_height, self.up.max, needed);
        let below = if down_height > 0.0 {
            needed / down_height
        } else {
            0.0
        };
        ((self.up.max / up_height).max(below) * up_height, up_height)
    }

    fn line(&self, frame: &mut Frame, width: f32, y: f32, color: Color) {
        let left = self.gutter();
        frame.fill_rectangle(
            Point::new(left, y.round()),
            Size::new((width - left).max(0.0), spacing::BORDER_WIDTH),
            color,
        );
    }

    fn stripes(&self, frame: &mut Frame, width: f32, top: f32, height: f32, first: f32) {
        let left = self.gutter();
        let mut rects = Vec::new();
        let mut y = first;
        while y < height {
            rects.push(Rectangle::new(
                Point::new(left, top + y),
                Size::new((width - left).max(0.0), 1.0),
            ));
            y += LEVEL_STEP;
        }
        frame.fill(&path_of(&rects), self.background);
    }

    /// A short graph says less rather than printing one text over another.
    fn scale_texts(
        &self,
        frame: &mut Frame,
        scale: &Scale,
        (top, middle, zero): (f32, f32, f32),
        rows: Rows,
    ) {
        let line = font_size::SMALL + 2.0;
        // The outer texts are drawn inside the graph, so measure where they land.
        let (highest, lowest) = (inside_rows(top, rows), inside_rows(zero, rows));
        self.scale_text(frame, &scale.top, highest, rows);
        if middle - highest >= line && lowest - middle >= line {
            self.scale_text(frame, &scale.middle, middle, rows);
        }
        if lowest - highest >= line {
            self.scale_text(frame, &scale.zero, lowest, rows);
        }
    }

    fn scale_text(&self, frame: &mut Frame, content: &str, y: f32, rows: Rows) {
        let inside = inside_rows(y, rows);
        frame.fill_text(label(
            content.to_owned(),
            Point::new(SCALE_GUTTER - SCALE_TEXT_GAP, inside),
            graph::label_ink(&self.palette, self.background),
            Alignment::Right,
        ));
    }

    fn draw_gap_labels(&self, frame: &mut Frame, width: f32, rows: Rows) {
        if rows.bottom() < GAP_LABEL_HEIGHT {
            return;
        }
        for gap in &self.gaps {
            let middle =
                ((gap.from.clamp(0.0, 1.0) + gap.to.clamp(0.0, 1.0)) / 2.0).clamp(0.0, 1.0);
            frame.fill_text(label(
                gap.text.clone(),
                Point::new(
                    x_of(middle, width, self.gutter()),
                    rows.bottom() / 2.0 + GAP_LABEL_DROP,
                ),
                graph::label_ink(&self.palette, self.background),
                Alignment::Center,
            ));
        }
    }

    fn draw_names(&self, frame: &mut Frame, width: f32) {
        let gutter = self.gutter();
        let spikes: Vec<(f32, &str)> = self
            .names
            .iter()
            .filter(|name| name.to >= 0.0 && name.from <= 1.0)
            .map(|name| {
                let middle = (name.from.clamp(0.0, 1.0) + name.to.clamp(0.0, 1.0)) / 2.0;
                (x_of(middle, width, gutter), name.text.as_str())
            })
            .collect();
        for name in place_names(&spikes, gutter, width, font_size::BODY * CHAR_SHARE) {
            frame.fill_text(canvas::Text {
                size: font_size::BODY.into(),
                ..label(
                    name.text,
                    Point::new(name.center, size::GRAPH_NAMES / 2.0 - 1.0),
                    git::orange(),
                    Alignment::Center,
                )
            });
        }
    }
}

#[derive(Default)]
struct BaseState {
    cache: canvas::Cache,
    drawn: RefCell<Option<BaseData>>,
}

#[derive(Debug)]
struct BaseProgram {
    data: BaseData,
}

impl<M> canvas::Program<M> for BaseProgram {
    type State = BaseState;

    fn draw(
        &self,
        state: &BaseState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        if state.drawn.borrow().as_ref() != Some(&self.data) {
            state.cache.clear();
            *state.drawn.borrow_mut() = Some(self.data.clone());
        }
        vec![state
            .cache
            .draw(renderer, bounds.size(), |frame| self.data.draw(frame))]
    }
}

struct OverlayProgram<'a, M> {
    gutter: f32,
    has_names: bool,
    has_below: bool,
    background: Color,
    ticks: Vec<Tick>,
    cursor: Option<Cursor>,
    walk: Option<(Walk, Series)>,
    on_pick: Option<Box<dyn Fn(f32) -> M + 'a>>,
    on_hover: Option<Box<dyn Fn(f32) -> String + 'a>>,
    palette: Palette,
}

#[derive(Debug, Default)]
struct OverlayState {
    dragging: bool,
    hovered: bool,
}

impl<M> OverlayProgram<'_, M> {
    /// The boxes the walking figure darkens now; `None` once there is nothing to move.
    fn walker(&self, bounds: Rectangle) -> Option<Vec<Rectangle>> {
        let (walk, series) = self.walk.as_ref()?;
        let rows = Rows::new(
            bounds.height,
            self.has_names,
            !self.ticks.is_empty(),
            self.has_below,
        );
        let plot = Plot {
            left: self.gutter,
            right: bounds.width.floor(),
            top: rows.plot_top,
            height: rows.plot_height,
            upward: true,
        };
        let (cells, filled) = filled_boxes(&series.columns, series.max, plot);
        let boxes = walker_boxes(
            walk.who,
            walk.held.unwrap_or_else(|| walk.since.elapsed()),
            cells,
            filled,
        )?;
        Some(
            boxes
                .into_iter()
                .map(|position| box_rect(cells, plot, position))
                .collect(),
        )
    }

    fn draw_axis(&self, frame: &mut Frame, width: f32, rows: Rows) {
        if self.ticks.is_empty() {
            return;
        }
        let y = rows.end() + AXIS_TEXT_TOP + font_size::SMALL / 2.0;
        let char_width = font_size::SMALL * CHAR_SHARE;
        let cursor_x = self.cursor.as_ref().map(|cursor| {
            x_of(cursor.at.clamp(0.0, 1.0), width, self.gutter)
                .min(width - CURSOR_TEXT_MARGIN)
                .max(self.gutter + CURSOR_TEXT_MARGIN)
        });
        let ink = graph::label_ink(&self.palette, self.background);
        let flush_from = self
            .ticks
            .iter()
            .find(|tick| tick.at >= 1.0)
            .map_or(width, |tick| width - text_width(&tick.text, char_width));
        for tick in &self.ticks {
            let flush_right = tick.at >= 1.0;
            // A tick at the very start is the start of the axis: it stands flush left.
            let flush_left = tick.at <= 0.0;
            let x = x_of(tick.at.clamp(0.0, 1.0), width, self.gutter);
            let center = if flush_right {
                width - text_width(&tick.text, char_width) / 2.0
            } else if flush_left {
                x + text_width(&tick.text, char_width) / 2.0
            } else {
                x
            };
            // The start of the axis stays until the time of the cursor really reaches it.
            let under_cursor = self
                .cursor
                .as_ref()
                .zip(cursor_x)
                .is_some_and(|(marked, at)| {
                    if flush_left {
                        at - text_width(&marked.text, char_width) / 2.0 - char_width
                            < x + text_width(&tick.text, char_width)
                    } else {
                        (center - at).abs() < CURSOR_CLEARANCE
                    }
                });
            let touches_last = !flush_right
                && x + text_width(&tick.text, char_width) / 2.0 + char_width > flush_from;
            if under_cursor
                || touches_last
                || (!flush_right && !flush_left && x <= self.gutter + FIRST_TICK_MARGIN)
            {
                continue;
            }
            let (position, align) = if flush_right {
                (Point::new(width, y), Alignment::Right)
            } else if flush_left {
                (Point::new(x, y), Alignment::Left)
            } else {
                (Point::new(x, y), Alignment::Center)
            };
            frame.fill_text(label(tick.text.clone(), position, ink, align));
        }
        if let (Some(cursor), Some(x)) = (&self.cursor, cursor_x) {
            frame.fill_text(canvas::Text {
                font: crate::APP_FONT_BOLD,
                ..label(
                    cursor.text.clone(),
                    Point::new(x, y),
                    self.palette.text,
                    Alignment::Center,
                )
            });
        }
    }

    fn draw_tooltip(&self, frame: &mut Frame, width: f32, pointer: Point) {
        let Some(on_hover) = &self.on_hover else {
            return;
        };
        if pointer.x < self.gutter {
            return;
        }
        let content = on_hover(fraction_at(pointer.x, width, self.gutter));
        if content.is_empty() {
            return;
        }
        draw_hover(frame, content, pointer, self.background, &self.palette);
    }
}

/// The box of text beside the pointer, kept inside the canvas; lines break at `\n`.
pub fn draw_hover(
    frame: &mut Frame,
    content: String,
    pointer: Point,
    background: Color,
    palette: &Palette,
) {
    let widest = content
        .lines()
        .map(|line| text_width(line, font_size::SMALL * CHAR_SHARE))
        .fold(f32::default(), f32::max);
    let lines = content.lines().count().max(1) as f32;
    let box_size = Size::new(
        widest + 2.0 * spacing::M,
        lines * font_size::SMALL * LINE_SHARE + 2.0 * spacing::XS,
    );
    let x = (pointer.x + TOOLTIP_OFFSET)
        .min(frame.width() - box_size.width)
        .max(0.0);
    let y = (pointer.y - box_size.height - spacing::XS)
        .min(frame.height() - box_size.height)
        .max(0.0);
    let area = Path::rectangle(Point::new(x, y), box_size);
    frame.fill(&area, palette.menu);
    frame.stroke(
        &area,
        canvas::Stroke::default()
            .with_color(graph::zero_line(palette, background))
            .with_width(spacing::BORDER_WIDTH),
    );
    frame.fill_text(label(
        content,
        Point::new(x + spacing::M, y + box_size.height / 2.0),
        palette.text,
        Alignment::Left,
    ));
}

impl<M> canvas::Program<M> for OverlayProgram<'_, M> {
    type State = OverlayState;

    fn update(
        &self,
        state: &mut OverlayState,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        // The canvas moves the figure by itself, without a message to the app.
        if let canvas::Event::Window(window::Event::RedrawRequested(now)) = event {
            return self
                .walker(bounds)
                .map(|_| canvas::Action::request_redraw_at(*now + STEP));
        }
        let canvas::Event::Mouse(mouse_event) = event else {
            return None;
        };
        let pick = |x: f32| {
            self.on_pick
                .as_ref()
                .map(|on_pick| on_pick(fraction_at(x, bounds.width.floor(), self.gutter)))
        };
        match mouse_event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let position = cursor.position_in(bounds)?;
                if position.x < self.gutter {
                    return None;
                }
                let message = pick(position.x)?;
                state.dragging = true;
                Some(canvas::Action::publish(message).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                state.dragging = false;
                None
            }
            mouse::Event::CursorMoved { .. } if state.dragging => {
                let position = cursor.position_from(bounds.position())?;
                pick(position.x).map(|message| canvas::Action::publish(message).and_capture())
            }
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft => {
                let over = cursor.is_over(bounds);
                let redraw = self.on_hover.is_some() && (over || state.hovered);
                state.hovered = over;
                redraw.then(canvas::Action::request_redraw)
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &OverlayState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = bounds.width.floor();
        let rows = Rows::new(
            bounds.height,
            self.has_names,
            !self.ticks.is_empty(),
            self.has_below,
        );
        if let Some(boxes) = self.walker(bounds) {
            let shade = self.background.scale_alpha(graph::HIDDEN_ALPHA);
            frame.fill(&path_of(&boxes), shade);
        }
        if let Some(chosen) = &self.cursor {
            let at = x_of(chosen.at.clamp(0.0, 1.0), width, self.gutter).round();
            let x = (at - 1.0).max(self.gutter);
            frame.fill_rectangle(
                // Below the names, which it would otherwise strike through.
                Point::new(x, rows.plot_top),
                Size::new(spacing::BORDER_WIDTH, rows.plot_height + rows.below),
                self.palette.text,
            );
        }
        self.draw_axis(&mut frame, width, rows);
        if let Some(pointer) = cursor.position_in(bounds) {
            self.draw_tooltip(&mut frame, width, pointer);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &OverlayState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let over_plot = cursor
            .position_in(bounds)
            .is_some_and(|position| position.x >= self.gutter);
        if self.on_pick.is_some() && (over_plot || state.dragging) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// The graph, filling the room it gets.
pub fn history_graph<'a, M: 'a>(graph: HistoryGraph<'a, M>, palette: &Palette) -> Element<'a, M> {
    let walk = graph
        .walk
        .filter(|_| graph.down.is_none())
        .map(|walk| (walk, graph.up.clone()));
    let data = BaseData {
        up: graph.up,
        down: graph.down,
        below: graph.below,
        scale: graph.scale,
        background: graph.background,
        busy: graph.busy,
        names: graph.names,
        gaps: graph.gaps,
        has_axis: !graph.ticks.is_empty(),
        hidden: graph.hidden.filter(|_| graph.walk.is_none()),
        palette: *palette,
    };
    let overlay = OverlayProgram {
        gutter: data.gutter(),
        has_names: data.has_names(),
        has_below: data.below.is_some(),
        background: data.background,
        ticks: graph.ticks,
        cursor: graph.cursor,
        walk,
        on_pick: graph.on_pick,
        on_hover: graph.on_hover,
        palette: *palette,
    };
    // Two layers: texts of one canvas are drawn above all of its shapes, so a tooltip in the
    // same canvas would not cover the names under it.
    stack![
        Canvas::new(BaseProgram { data })
            .width(Length::Fill)
            .height(Length::Fill),
        Canvas::new(overlay)
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests;
