//! The history of one row of a table: thin columns on a baseline, no frame, no text, no pointer.

use std::cell::RefCell;

use iced::widget::canvas::{self, Canvas, Frame, Geometry};
use iced::{mouse, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::history_graph::Column;
use crate::palette::Palette;
use crate::theme::graph::{self, fill_ramp};
use crate::theme::{size, spacing};

/// One column and the gap after it.
pub const MINI_STEP: f32 = 3.0;
const MINI_WIDTH: f32 = 2.0;
/// A value up to this share of the maximum is not drawn.
const VISIBLE_SHARE: f32 = 0.002;

/// How many columns a cell this wide holds.
pub fn columns_in(width: f32) -> usize {
    (width.max(0.0) / MINI_STEP).floor() as usize
}

fn column_rects(columns: &[Option<Column>], max: f32, room: Size) -> Vec<Rectangle> {
    if max.is_nan() || max <= 0.0 {
        return Vec::new();
    }
    let count = columns.len();
    columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| {
            let value = column.as_ref()?.peak;
            let x = room.width - (count - index) as f32 * MINI_STEP;
            if x < 0.0 || value <= max * VISIBLE_SHARE {
                return None;
            }
            let height = (value / max * room.height)
                .round()
                .min(room.height)
                .max(1.0);
            Some(Rectangle::new(
                Point::new(x, room.height - height),
                Size::new(MINI_WIDTH, height),
            ))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
struct MiniData {
    columns: Vec<Option<Column>>,
    max: f32,
    on_cursor_row: bool,
    palette: Palette,
}

impl MiniData {
    fn draw(&self, frame: &mut Frame) {
        let room = Size::new(frame.width().floor(), frame.height().floor());
        let baseline = if self.on_cursor_row {
            self.palette.dim_text
        } else {
            graph::grid_line(&self.palette, self.palette.panel)
        };
        frame.fill_rectangle(
            Point::new(0.0, room.height - 1.0),
            Size::new(room.width, spacing::BORDER_WIDTH),
            baseline,
        );
        let rects = column_rects(&self.columns, self.max, room);
        match self
            .on_cursor_row
            .then(|| graph::cursor_row_ink(&self.palette))
            .flatten()
        {
            Some(ink) => {
                for rect in rects {
                    frame.fill_rectangle(rect.position(), rect.size(), ink);
                }
            }
            None => fill_ramp(
                frame,
                &rects,
                &graph::ramp(&self.palette, false),
                (room.height, 0.0),
                1.0,
            ),
        }
    }
}

#[derive(Default)]
struct MiniState {
    cache: canvas::Cache,
    drawn: RefCell<Option<MiniData>>,
}

#[derive(Debug)]
struct MiniProgram {
    data: MiniData,
}

impl<M> canvas::Program<M> for MiniProgram {
    type State = MiniState;

    fn draw(
        &self,
        state: &MiniState,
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

/// The history of a table cell, as wide as the cell.
pub fn mini_history<'a, M: 'a>(
    columns: &[Option<Column>],
    max: f32,
    on_cursor_row: bool,
    palette: &Palette,
) -> Element<'a, M> {
    Canvas::new(MiniProgram {
        data: MiniData {
            columns: columns.to_vec(),
            max,
            on_cursor_row,
            palette: *palette,
        },
    })
    .width(Length::Fill)
    .height(Length::Fixed(size::MINI_HISTORY))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(peak: f32) -> Option<Column> {
        Some(Column { mean: 0.0, peak })
    }

    #[test]
    fn columns_stand_flush_right_on_the_baseline() {
        let room = Size::new(9.0, 18.0);
        let rects = column_rects(
            &[column(100.0), None, column(0.5), column(0.0)],
            100.0,
            room,
        );
        assert_eq!(rects.len(), 1);
        assert_eq!(
            rects[0],
            Rectangle::new(Point::new(3.0, 17.0), Size::new(2.0, 1.0))
        );
    }

    #[test]
    fn nothing_measured_draws_nothing() {
        let room = Size::new(30.0, 18.0);
        assert!(column_rects(&[], 100.0, room).is_empty());
        assert!(column_rects(&[None, None], 100.0, room).is_empty());
        assert!(column_rects(&[column(5.0)], 0.0, room).is_empty());
        assert_eq!(columns_in(30.0), 10);
    }
}
