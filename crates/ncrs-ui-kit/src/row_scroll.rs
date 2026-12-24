//! Keeps the row the keyboard is on fully in view of a scrollable page.

use iced::advanced::widget::operation::{scrollable, Operation, Outcome};
use iced::advanced::widget::Id;
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Rectangle, Task, Vector};

use crate::theme::spacing;

/// The id of the container around the row that has the keyboard focus.
pub const FOCUSED_ROW_ID: &str = "settings-focused-row";

/// The id of the scrollable around the rows of a settings page.
pub const SETTINGS_SCROLL_ID: &str = "settings-page-scroll";

/// How far the scroll has to move so that `row` (in the content's own
/// coordinates) lies within the `viewport_height` high window at `scrolled`;
/// zero when it does.
pub fn scroll_delta(scrolled: f32, viewport_height: f32, row_top: f32, row_height: f32) -> f32 {
    let row_bottom = row_top + row_height;
    if row_top - spacing::M < scrolled {
        // Rows near the top bring the page heading back with them.
        if row_bottom + spacing::M <= viewport_height {
            -scrolled
        } else {
            row_top - spacing::M - scrolled
        }
    } else if row_bottom + spacing::M > scrolled + viewport_height {
        // A row taller than the window shows its top.
        (row_bottom + spacing::M - viewport_height - scrolled).min(row_top - spacing::M - scrolled)
    } else {
        0.0
    }
}

/// Measures and scrolls in one step: a scroll that comes as a task of its own after the measuring
/// moves the page, but nothing draws it before the next key.
struct Measure {
    scroll: Id,
    row: Id,
    viewport: Option<(Rectangle, Rectangle, Vector)>,
    row_bounds: Option<Rectangle>,
}

impl<T: 'static> Operation<T> for Measure {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row) {
            self.row_bounds = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn scrollable::Scrollable,
    ) {
        if id == Some(&self.scroll) {
            self.viewport = Some((bounds, content_bounds, translation));
        }
    }

    fn finish(&self) -> Outcome<T> {
        let delta = match (self.viewport, self.row_bounds) {
            // Another list on the page may have the marked row.
            (Some((viewport, content, translation)), Some(row))
                if content.contains(row.center()) =>
            {
                scroll_delta(
                    translation.y,
                    viewport.height,
                    row.y - content.y,
                    row.height,
                )
            }
            _ => 0.0,
        };
        if delta == 0.0 {
            return Outcome::None;
        }
        let offset = AbsoluteOffset { x: 0.0, y: delta };
        Outcome::Chain(Box::new(scrollable::scroll_by(self.scroll.clone(), offset)))
    }
}

/// Scrolls the scrollable `scroll_id` just far enough that the container
/// with [`FOCUSED_ROW_ID`] is wholly in view.
pub fn focused_row_into_view<T: Send + 'static>(scroll_id: &'static str) -> Task<T> {
    row_into_view(scroll_id, FOCUSED_ROW_ID)
}

/// Like [`focused_row_into_view`] for the container with `row_id`, for pages
/// with several scrollables that each have their own marked row.
pub fn row_into_view<T: Send + 'static>(scroll_id: &'static str, row_id: &'static str) -> Task<T> {
    iced::advanced::widget::operate(Measure {
        scroll: Id::new(scroll_id),
        row: Id::new(row_id),
        viewport: None,
        row_bounds: None,
    })
}

/// The container a page is drawn in, below the bar of the tabs.
pub const PAGE_ID: &str = "page";

struct PageBounds {
    scroll: Id,
    row: Id,
    page: Id,
    page_top: f32,
    scrolled: f32,
    row_bounds: Option<Rectangle>,
}

impl Operation<Option<Rectangle>> for PageBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row) {
            self.row_bounds = Some(bounds);
        }
        if id == Some(&self.page) {
            self.page_top = bounds.y;
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn scrollable::Scrollable,
    ) {
        if id == Some(&self.scroll) {
            self.scrolled = translation.y;
        }
    }

    fn finish(&self) -> Outcome<Option<Rectangle>> {
        Outcome::Some(self.row_bounds.map(|row| Rectangle {
            y: row.y - self.scrolled - self.page_top,
            ..row
        }))
    }
}

/// Where the container `row_id` in the scrollable `scroll_id` lies now, scrolled as it is, from
/// the top of the container [`PAGE_ID`] or of the window without one; `None` when there is no
/// such row.
pub fn row_in_page(scroll_id: &'static str, row_id: &'static str) -> Task<Option<Rectangle>> {
    iced::advanced::widget::operate(PageBounds {
        scroll: Id::new(scroll_id),
        row: Id::new(row_id),
        page: Id::new(PAGE_ID),
        page_top: 0.0,
        scrolled: 0.0,
        row_bounds: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_in_view_does_not_scroll() {
        assert_eq!(scroll_delta(100.0, 400.0, 200.0, 40.0), 0.0);
    }

    #[test]
    fn a_row_below_the_window_scrolls_down_until_its_bottom_shows() {
        let delta = scroll_delta(0.0, 400.0, 500.0, 40.0);
        assert!(delta > 0.0);
        assert!(500.0 + 40.0 <= 400.0 + delta);
    }

    #[test]
    fn a_row_above_the_window_scrolls_up_until_its_top_shows() {
        let delta = scroll_delta(300.0, 400.0, 100.0, 40.0);
        assert!(delta < 0.0);
        assert!(100.0 >= 300.0 + delta);
    }

    #[test]
    fn the_scroll_is_part_of_the_measuring() {
        let window = Rectangle::with_size(iced::Size::new(300.0, 400.0));
        let content = Rectangle {
            height: 900.0,
            ..window
        };
        let outcome_for = |row_left: f32, row_top: f32| -> Outcome<()> {
            Measure {
                scroll: Id::new("page"),
                row: Id::new("row"),
                viewport: Some((window, content, Vector::ZERO)),
                row_bounds: Some(Rectangle {
                    x: row_left,
                    y: row_top,
                    height: 40.0,
                    ..window
                }),
            }
            .finish()
        };
        assert!(matches!(outcome_for(0.0, 200.0), Outcome::None));
        assert!(matches!(outcome_for(0.0, 500.0), Outcome::Chain(_)));
        let beside = outcome_for(400.0, 500.0);
        assert!(matches!(beside, Outcome::None), "a row of another list");
    }

    #[test]
    fn a_row_taller_than_the_window_shows_its_top() {
        let delta = scroll_delta(0.0, 100.0, 500.0, 300.0);
        assert!(500.0 >= delta);
    }
}
