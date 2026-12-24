//! A full-window page that scrolls vertically (the file viewer, the notes), and
//! the scroll steps its keys take.

use iced::advanced::widget::operation::{scrollable, Outcome};
use iced::advanced::widget::{Id, Operation};
use iced::widget::scrollable::{AbsoluteOffset, Direction, RelativeOffset, Scrollbar};
use iced::widget::{container, scrollable as scrollable_widget, Column, Scrollable, Space};
use iced::{Element, Length, Padding, Rectangle, Task, Vector};

use crate::frame::{SCROLLBAR_MARGIN, SCROLLBAR_WIDTH};
use crate::theme::spacing;

/// `content` in a vertical scrollable of `id` that fills the room, set in from
/// the window edge by `PAGE_PADDING`.
pub fn page_scroll<'a, M: 'a>(id: &'static str, content: Element<'a, M>) -> Element<'a, M> {
    page_scroll_padded(id, content, Padding::from([spacing::XL, spacing::XXL]))
}

/// [`page_scroll`] with another margin around the content.
pub fn page_scroll_padded<'a, M: 'a>(
    id: &'static str,
    content: Element<'a, M>,
    padding: Padding,
) -> Element<'a, M> {
    page_scrollable(id, content, padding).into()
}

/// [`page_scroll_padded`] whose bar floats in the right margin, so a column head above the page
/// lines up with the columns whether the bar is shown or not.
pub fn page_scroll_floating<'a, M: 'a>(
    id: &'static str,
    content: Element<'a, M>,
    padding: Padding,
) -> Element<'a, M> {
    page_scrollable(id, content, padding)
        .direction(Direction::Vertical(
            Scrollbar::new()
                .width(SCROLLBAR_WIDTH)
                .scroller_width(SCROLLBAR_WIDTH)
                .margin(SCROLLBAR_MARGIN),
        ))
        .into()
}

/// [`page_scroll`] that reports how far down the user has scrolled it, in
/// pixels. A scroll by task (`scroll_to`, [`scroll_page_by`]) is not reported.
pub fn page_scroll_tracked<'a, M: 'a>(
    id: &'static str,
    content: Element<'a, M>,
    on_scroll: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    page_scrollable(id, content, Padding::from([spacing::XL, spacing::XXL]))
        .on_scroll(move |viewport| on_scroll(viewport.absolute_offset().y))
        .into()
}

/// Rows built above and below the ones in view.
const ROWS_AROUND: usize = 24;

/// The part of a long list that is built.
#[derive(Debug, Clone, Copy)]
pub struct RowWindow {
    pub count: usize,
    pub row_height: f32,
    /// How far down the list is scrolled, in pixels.
    pub offset: f32,
    /// At least the height of the list on the screen.
    pub height: f32,
}

impl RowWindow {
    fn built(self) -> std::ops::Range<usize> {
        let visible = (self.height / self.row_height).ceil() as usize;
        let top = (self.offset.max(0.0) / self.row_height) as usize;
        let top_row = top.min(self.count.saturating_sub(visible));
        top_row.saturating_sub(ROWS_AROUND)..(top_row + visible + ROWS_AROUND).min(self.count)
    }
}

/// [`page_scroll_tracked`] for a list of many rows of one height: only those
/// near the scroll position are built. Every scroll, by task too, has to end up
/// in [`RowWindow::offset`].
pub fn page_rows<'a, M: 'a>(
    id: &'static str,
    window: RowWindow,
    row: impl Fn(usize) -> Element<'a, M>,
    on_scroll: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    let built = window.built();
    let room = |rows: usize| Space::new().height(rows as f32 * window.row_height);
    let rows = Column::new()
        .push(room(built.start))
        .extend(built.clone().map(row))
        .push(room(window.count - built.end))
        .width(Length::Fill);
    page_scroll_tracked(id, rows.into(), on_scroll)
}

fn page_scrollable<'a, M: 'a>(
    id: &'static str,
    content: Element<'a, M>,
    padding: Padding,
) -> Scrollable<'a, M> {
    scrollable_widget(container(content).padding(padding))
        .direction(Direction::Vertical(
            Scrollbar::new()
                .width(SCROLLBAR_WIDTH)
                .scroller_width(SCROLLBAR_WIDTH)
                .margin(SCROLLBAR_MARGIN)
                .spacing(0.0),
        ))
        .id(id)
        .width(Length::Fill)
        .height(Length::Fill)
}

/// Moves the page `id` by `delta` pixels, down when positive.
pub fn scroll_page_by<T: Send + 'static>(id: &'static str, delta: f32) -> Task<T> {
    iced::advanced::widget::operate(scrollable::scroll_by(
        Id::new(id),
        AbsoluteOffset { x: 0.0, y: delta },
    ))
}

/// Moves a page down by `delta`, or reports `at_end` where there is nothing left below.
struct ScrollDownOr<T> {
    scroll: Id,
    delta: f32,
    at_end: T,
    left_below: Option<f32>,
}

impl<T: Clone + Send + 'static> Operation<T> for ScrollDownOr<T> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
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
            self.left_below = Some(content_bounds.height - bounds.height - translation.y);
        }
    }

    fn finish(&self) -> Outcome<T> {
        match self.left_below {
            None => Outcome::None,
            // Under a pixel is a rounding rest, not a line to read.
            Some(left) if left < 1.0 => Outcome::Some(self.at_end.clone()),
            Some(_) => Outcome::Chain(Box::new(scrollable::scroll_by(
                self.scroll.clone(),
                AbsoluteOffset {
                    x: 0.0,
                    y: self.delta,
                },
            ))),
        }
    }
}

/// Moves the page `id` down by `delta` pixels; at its end nothing moves and `at_end` is sent, so
/// an arrow can lead on from the text to a list under it.
pub fn scroll_page_down_or<T: Clone + Send + 'static>(
    id: &'static str,
    delta: f32,
    at_end: T,
) -> Task<T> {
    iced::advanced::widget::operate(ScrollDownOr {
        scroll: Id::new(id),
        delta,
        at_end,
        left_below: None,
    })
}

/// Jumps to the top of the page `id`, or to its end.
pub fn scroll_page_to_edge<T: Send + 'static>(id: &'static str, end: bool) -> Task<T> {
    iced::advanced::widget::operate(scrollable::snap_to(
        Id::new(id),
        RelativeOffset {
            x: Some(0.0),
            y: Some(if end { 1.0 } else { 0.0 }),
        },
    ))
}

/// Finds where the container `child` starts inside the content of the scrollable `scroll`, and
/// scrolls there in the same step. Layout bounds are in content coordinates, so the scroll offset
/// does not enter.
struct TopOfChild {
    scroll: Id,
    child: Id,
    content_top: Option<f32>,
    child_top: Option<f32>,
}

impl TopOfChild {
    fn top(&self) -> Option<f32> {
        Some(self.child_top? - self.content_top?)
    }
}

impl<T: 'static> Operation<T> for TopOfChild {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.child) {
            self.child_top = Some(bounds.y);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn scrollable::Scrollable,
    ) {
        if id == Some(&self.scroll) {
            self.content_top = Some(content_bounds.y);
        }
    }

    fn finish(&self) -> Outcome<T> {
        let Some(top) = self.top() else {
            return Outcome::None;
        };
        let offset = AbsoluteOffset {
            x: None,
            y: Some(top),
        };
        Outcome::Chain(Box::new(scrollable::scroll_to(self.scroll.clone(), offset)))
    }
}

/// Scrolls the page `scroll` so that the container `child` is at its top. The place is
/// measured from the laid-out page, so rows of any height above it count. Nowhere if
/// `child` is not in the page.
pub fn scroll_to_child<M: Send + 'static>(scroll: &'static str, child: Id) -> Task<M> {
    iced::advanced::widget::operate(TopOfChild {
        scroll: Id::new(scroll),
        child,
        content_top: None,
        child_top: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(count: usize, offset: f32) -> std::ops::Range<usize> {
        RowWindow {
            count,
            row_height: 20.0,
            offset,
            height: 200.0,
        }
        .built()
    }

    #[test]
    fn only_the_rows_near_the_scroll_position_are_built() {
        assert_eq!(built(10_000, 0.0), 0..10 + ROWS_AROUND);
        let middle = built(10_000, 100_000.0);
        assert_eq!(middle, 5_000 - ROWS_AROUND..5_010 + ROWS_AROUND);
    }

    #[test]
    fn the_window_stays_inside_the_list() {
        assert_eq!(built(3, 0.0), 0..3);
        assert_eq!(built(0, 400.0), 0..0);
        assert_eq!(built(100, 1_000_000.0).end, 100);
        assert_eq!(built(100, -50.0).start, 0);
    }

    struct NoScroll;

    impl scrollable::Scrollable for NoScroll {
        fn snap_to(&mut self, _offset: scrollable::RelativeOffset<Option<f32>>) {}
        fn scroll_to(&mut self, _offset: scrollable::AbsoluteOffset<Option<f32>>) {}
        fn scroll_by(
            &mut self,
            _offset: scrollable::AbsoluteOffset,
            _bounds: Rectangle,
            _content_bounds: Rectangle,
        ) {
        }
    }

    fn top_of(child_top: f32) -> Option<f32> {
        let mut operation = TopOfChild {
            scroll: Id::new("page"),
            child: Id::new("hunk"),
            content_top: None,
            child_top: None,
        };
        let measured: &mut dyn Operation<()> = &mut operation;
        measured.scrollable(
            Some(&Id::new("page")),
            Rectangle::new(iced::Point::new(0.0, 40.0), iced::Size::new(300.0, 200.0)),
            Rectangle::new(iced::Point::new(0.0, 40.0), iced::Size::new(300.0, 900.0)),
            Vector::new(0.0, 500.0),
            &mut NoScroll,
        );
        measured.container(
            Some(&Id::new("other")),
            Rectangle::new(iced::Point::new(0.0, 1.0), iced::Size::new(1.0, 1.0)),
        );
        measured.container(
            Some(&Id::new("hunk")),
            Rectangle::new(
                iced::Point::new(0.0, child_top),
                iced::Size::new(300.0, 20.0),
            ),
        );
        assert!(matches!(measured.finish(), Outcome::Chain(_)));
        operation.top()
    }

    fn down_from(offset: f32) -> Outcome<&'static str> {
        let mut operation = ScrollDownOr {
            scroll: Id::new("page"),
            delta: 40.0,
            at_end: "end",
            left_below: None,
        };
        operation.scrollable(
            Some(&Id::new("page")),
            Rectangle::new(iced::Point::ORIGIN, iced::Size::new(300.0, 200.0)),
            Rectangle::new(iced::Point::ORIGIN, iced::Size::new(300.0, 900.0)),
            Vector::new(0.0, offset),
            &mut NoScroll,
        );
        operation.finish()
    }

    #[test]
    fn a_page_goes_down_until_its_end_and_then_says_so() {
        assert!(matches!(down_from(0.0), Outcome::Chain(_)));
        assert!(matches!(down_from(660.0), Outcome::Chain(_)));
        assert!(matches!(down_from(700.0), Outcome::Some("end")));
    }

    #[test]
    fn the_top_of_a_child_is_measured_from_the_top_of_the_content_whatever_the_scroll() {
        assert_eq!(top_of(340.0), Some(300.0));
    }
}
