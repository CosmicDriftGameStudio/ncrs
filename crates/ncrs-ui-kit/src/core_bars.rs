//! One bar per processor core, in the steps and colors of the history graphs. The two kinds of
//! cores stand apart; many cores break into rows.

use std::cell::RefCell;

use iced::widget::canvas::{self, Canvas, Frame, Geometry};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::history_graph::{level, LEVEL_STEP};
use crate::palette::Palette;
use crate::theme::graph::{self, fill_ramp, path_of};
use crate::theme::size;

/// Bars narrower than this break into one more row.
const NARROWEST: f32 = 4.0;
const MOST_ROWS: usize = 4;
const FULL: f32 = 100.0;

/// Where the bar of each core stands. `split_after` is the number of cores of the first kind.
fn bar_areas(count: usize, split_after: Option<usize>, room: Size) -> Vec<Rectangle> {
    if count == 0 {
        return Vec::new();
    }
    let split = split_after.filter(|split| *split > 0 && *split < count);
    let extra = size::CORE_KIND_GAP - size::CORE_GAP;
    let kind_room = if split.is_some() { extra } else { 0.0 };
    let width_of = |rows: usize, gap: f32| {
        let per_row = count.div_ceil(rows) as f32;
        ((room.width - kind_room - (per_row - 1.0) * gap) / per_row).floor()
    };
    let rows = (1..=MOST_ROWS)
        .find(|rows| width_of(*rows, size::CORE_GAP) >= NARROWEST)
        .unwrap_or(MOST_ROWS);
    let gap = if width_of(rows, size::CORE_GAP) >= NARROWEST {
        size::CORE_GAP
    } else {
        1.0
    };
    let width = width_of(rows, gap).max(1.0);
    let per_row = count.div_ceil(rows);
    let row_count = count.div_ceil(per_row);
    let height = ((room.height - (row_count - 1) as f32 * size::CORE_ROW_GAP) / row_count as f32)
        .floor()
        .max(0.0);
    (0..count)
        .map(|core| {
            let row = core.div_euclid(per_row);
            let first = row * per_row;
            let past_split = split.is_some_and(|kind| core >= kind && first < kind);
            let x = (core - first) as f32 * (width + gap) + if past_split { extra } else { 0.0 };
            let y = row as f32 * (height + size::CORE_ROW_GAP);
            Rectangle::new(Point::new(x, y), Size::new(width, height))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
struct CoreData {
    values: Vec<f32>,
    split_after: Option<usize>,
    busy: bool,
    background: Color,
    palette: Palette,
}

impl CoreData {
    fn draw(&self, frame: &mut Frame) {
        let room = Size::new(frame.width().floor(), frame.height().floor());
        let areas = bar_areas(self.values.len(), self.split_after, room);
        let stops = graph::ramp(&self.palette, self.busy);
        let empty = graph::empty_core(&self.palette, self.background);
        let mut rows: Vec<(f32, f32, Vec<Rectangle>)> = Vec::new();
        for (area, value) in areas.iter().zip(&self.values) {
            frame.fill_rectangle(area.position(), area.size(), empty);
            if rows.last().is_none_or(|row| row.0 < area.y) {
                rows.push((area.y, area.height, Vec::new()));
            }
            let used = level(*value, FULL, area.height);
            if let Some((_, _, filled)) = rows.last_mut() {
                filled.push(Rectangle::new(
                    Point::new(area.x, area.y + area.height - used),
                    Size::new(area.width, used),
                ));
            }
        }
        for (top, height, filled) in rows {
            fill_ramp(frame, &filled, &stops, (top + height, top), 1.0);
            let mut gaps = Vec::new();
            // The gap is the last pixel of each step, counted from the foot of the row.
            let mut y = top + height - 1.0 - LEVEL_STEP;
            while y >= top {
                gaps.push(Rectangle::new(
                    Point::new(0.0, y),
                    Size::new(room.width, 1.0),
                ));
                y -= LEVEL_STEP;
            }
            frame.fill(&path_of(&gaps), self.background);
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

/// The bars of `values` (0 to 100 per core), filling the room they get.
pub fn core_bars<'a, M: 'a>(
    values: &[f32],
    split_after: Option<usize>,
    busy: bool,
    background: Color,
    palette: &Palette,
) -> Element<'a, M> {
    Canvas::new(CoreProgram {
        data: CoreData {
            values: values.to_vec(),
            split_after,
            busy,
            background,
            palette: *palette,
        },
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_kinds_stand_apart_in_one_row() {
        let areas = bar_areas(12, Some(4), Size::new(500.0, 100.0));
        assert!(areas.iter().all(|area| area.y == 0.0));
        let gap = |left: usize| areas[left + 1].x - areas[left].x - areas[left].width;
        assert_eq!(gap(2), 5.0);
        assert_eq!(gap(3), 18.0);
    }

    #[test]
    fn many_cores_break_into_rows_and_stay_inside() {
        for count in [64, 128] {
            let areas = bar_areas(count, Some(8), Size::new(300.0, 100.0));
            assert_eq!(areas.len(), count);
            assert!(areas.iter().any(|area| area.y > 0.0));
            assert!(areas.iter().all(|area| area.width >= NARROWEST));
            assert!(areas.iter().all(|area| area.x + area.width <= 300.0));
            assert!(areas.iter().all(|area| area.y + area.height <= 100.0));
        }
    }

    #[test]
    fn no_core_no_bar() {
        assert!(bar_areas(0, None, Size::new(300.0, 100.0)).is_empty());
    }
}
