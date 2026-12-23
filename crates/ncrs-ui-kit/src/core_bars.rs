//! The processor cores side by side as one area of boxes, in the grid, colors and scale of the
//! history graphs.
//! Many cores break into rows.

use std::cell::RefCell;

use iced::alignment::Horizontal;
use iced::widget::canvas::{self, Canvas, Frame, Geometry};
use iced::widget::stack;
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::history_graph::{
    draw_hover, label, level, Scale, COLUMN_STEP, LEVEL_STEP, SCALE_GUTTER, SCALE_TEXT_GAP,
};
use crate::palette::Palette;
use crate::theme::graph::{self, fill_ramp};
use crate::theme::{font_size, size, spacing};

/// With fewer boxes per core than this they break into one more row.
const NARROWEST_PITCH: f32 = 2.0;
const MOST_ROWS: usize = 4;
const BOX: f32 = LEVEL_STEP - 1.0;
const FULL: f32 = 100.0;

/// Where everything of a canvas of this size stands.
#[derive(Debug, Default)]
struct Layout {
    /// The column of each core.
    columns: Vec<Rectangle>,
    numbered: bool,
}

impl Layout {
    fn new(count: usize, room: Size) -> Self {
        let cells = ((room.width - SCALE_GUTTER).max(0.0) / COLUMN_STEP).floor();
        if count == 0 || cells < 1.0 {
            return Self::default();
        }
        let pitch_of = |rows: usize| cells / count.div_ceil(rows) as f32;
        let rows = (1..=MOST_ROWS)
            .find(|&rows| pitch_of(rows) >= NARROWEST_PITCH)
            .unwrap_or(MOST_ROWS);
        let per_row = count.div_ceil(rows);
        let row_count = count.div_ceil(per_row);
        let pitch = pitch_of(rows);
        let digits = count.to_string().len() as f32;
        let number_width = digits * font_size::SMALL * 0.6 + spacing::XS;
        let numbered = row_count == 1 && pitch * COLUMN_STEP >= number_width;
        let numbers = if numbered { size::GRAPH_AXIS } else { 0.0 };
        let gaps = (row_count - 1) as f32 * size::CORE_ROW_GAP;
        let height = (((room.height - numbers - gaps) / row_count as f32) / LEVEL_STEP)
            .floor()
            .max(0.0)
            * LEVEL_STEP;
        // On the grid of the boxes, so that no seam shows between two cores.
        let edge = |place: usize| (place as f32 * pitch).round() * COLUMN_STEP;
        let columns = (0..count)
            .map(|core| {
                let place = core % per_row;
                let left = edge(place);
                let row = core.div_euclid(per_row) as f32;
                Rectangle::new(
                    Point::new(SCALE_GUTTER + left, row * (height + size::CORE_ROW_GAP)),
                    Size::new(edge(place + 1) - left - 1.0, height),
                )
            })
            .collect();
        Self { columns, numbered }
    }

    fn core_at(&self, at: Point) -> Option<usize> {
        self.columns.iter().position(|column| {
            let to_the_next = Size::new(column.width + 1.0, column.height);
            Rectangle::new(column.position(), to_the_next).contains(at)
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct CoreData {
    values: Vec<f32>,
    scale: Scale,
    busy: bool,
    background: Color,
    palette: Palette,
}

impl CoreData {
    fn draw(&self, frame: &mut Frame) {
        let room = Size::new(frame.width().floor(), frame.height().floor());
        let layout = Layout::new(self.values.len(), room);
        let stops = graph::ramp(&self.palette, self.busy);
        let grid = graph::grid_line(&self.palette, self.background);
        let ink = graph::label_ink(&self.palette, self.background);
        let mut tops: Vec<f32> = layout.columns.iter().map(|column| column.y).collect();
        tops.dedup();
        let height = layout.columns.first().map_or(0.0, |column| column.height);
        for &top in &tops {
            for y in [top, (top + height / 2.0).round(), top + height - 1.0] {
                frame.fill_rectangle(
                    Point::new(SCALE_GUTTER, y),
                    Size::new((room.width - SCALE_GUTTER).max(0.0), spacing::BORDER_WIDTH),
                    grid,
                );
            }
            let mut boxes = Vec::new();
            for (column, value) in layout.columns.iter().zip(&self.values) {
                if column.y != top {
                    continue;
                }
                let steps = (level(*value, FULL, height) / LEVEL_STEP) as usize;
                let wide = ((column.width + 1.0) / COLUMN_STEP) as usize;
                for step in 1..=steps {
                    let y = top + height - step as f32 * LEVEL_STEP;
                    boxes.extend((0..wide).map(|cell| {
                        let x = column.x + cell as f32 * COLUMN_STEP;
                        Rectangle::new(Point::new(x, y), Size::new(BOX, BOX))
                    }));
                }
            }
            fill_ramp(frame, &boxes, &stops, (top + height, top));
        }
        let half = font_size::SMALL / 2.0 + 1.0;
        if height >= 4.0 * half {
            for (text, y) in [(&self.scale.top, half), (&self.scale.zero, height - half)] {
                frame.fill_text(label(
                    text.clone(),
                    Point::new(SCALE_GUTTER - SCALE_TEXT_GAP, y),
                    ink,
                    Horizontal::Right.into(),
                ));
            }
        }
        if layout.numbered {
            for (core, column) in layout.columns.iter().enumerate() {
                frame.fill_text(label(
                    (core + 1).to_string(),
                    Point::new(
                        column.x + column.width / 2.0,
                        column.y + column.height + size::GRAPH_AXIS / 2.0,
                    ),
                    ink,
                    Horizontal::Center.into(),
                ));
            }
        }
    }
}

#[derive(Default)]
struct CoreState {
    cache: canvas::Cache,
    drawn: RefCell<Option<CoreData>>,
}

#[derive(Debug)]
struct CoreProgram {
    data: CoreData,
}

impl<M> canvas::Program<M> for CoreProgram {
    type State = CoreState;

    fn draw(
        &self,
        state: &CoreState,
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

/// The text beside the pointer, on a canvas of its own so that it lies above the numbers.
#[derive(Debug)]
struct HoverProgram {
    texts: Vec<String>,
    background: Color,
    palette: Palette,
}

impl<M> canvas::Program<M> for HoverProgram {
    /// Whether the pointer was over the cores.
    type State = bool;

    fn update(
        &self,
        over: &mut bool,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let canvas::Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) =
            event
        else {
            return None;
        };
        let now = cursor.is_over(bounds);
        let redraw = now || *over;
        *over = now;
        redraw.then(canvas::Action::request_redraw)
    }

    fn draw(
        &self,
        _over: &bool,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let layout = Layout::new(self.texts.len(), bounds.size());
        if let Some(pointer) = cursor.position_in(bounds) {
            let text = layout
                .core_at(pointer)
                .and_then(|core| self.texts.get(core));
            if let Some(said) = text {
                draw_hover(
                    &mut frame,
                    said.clone(),
                    pointer,
                    self.background,
                    &self.palette,
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

/// The area of `values` (0 to 100 per core), filling the room they get; `texts` words each
/// core for the pointer.
pub fn core_bars<'a, M: 'a>(
    values: &[f32],
    texts: &[String],
    scale: Scale,
    busy: bool,
    background: Color,
    palette: &Palette,
) -> Element<'a, M> {
    let bars = CoreProgram {
        data: CoreData {
            values: values.to_vec(),
            scale,
            busy,
            background,
            palette: *palette,
        },
    };
    let hover = HoverProgram {
        texts: texts.to_vec(),
        background,
        palette: *palette,
    };
    stack![
        Canvas::new(bars).width(Length::Fill).height(Length::Fill),
        Canvas::new(hover).width(Length::Fill).height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_cores_are_one_area_without_a_seam() {
        let layout = Layout::new(12, Size::new(370.0, 160.0));
        assert!(layout.numbered);
        assert!(layout.columns.windows(2).all(|pair| match pair {
            [left, right] => left.x + left.width + 1.0 == right.x,
            _ => false,
        }));
        let widths = layout.columns.iter().map(|column| column.width);
        let widest = widths.clone().fold(0.0, f32::max);
        let narrowest = widths.fold(f32::INFINITY, f32::min);
        assert!(widest - narrowest <= COLUMN_STEP, "{narrowest} to {widest}");
    }

    #[test]
    fn many_cores_break_into_rows_without_numbers_and_stay_inside() {
        for count in [64, 128] {
            let layout = Layout::new(count, Size::new(270.0, 160.0));
            assert_eq!(layout.columns.len(), count);
            assert!(!layout.numbered);
            assert!(layout.columns.iter().any(|column| column.y > 0.0));
            assert!(layout
                .columns
                .iter()
                .all(|column| column.x + column.width <= 270.0));
            assert!(layout
                .columns
                .iter()
                .all(|column| column.y + column.height <= 160.0));
        }
    }

    #[test]
    fn the_pointer_finds_its_core_also_in_the_second_row() {
        let layout = Layout::new(64, Size::new(370.0, 160.0));
        let last = layout.columns.last().copied().unwrap_or_default();
        assert_eq!(layout.core_at(last.center()), Some(63));
        assert_eq!(layout.core_at(Point::new(10.0, 10.0)), None);
    }

    #[test]
    fn no_core_no_bar() {
        assert!(Layout::new(0, Size::new(300.0, 100.0)).columns.is_empty());
    }
}
