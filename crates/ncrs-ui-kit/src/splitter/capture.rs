//! The layer that follows the pointer while something is dragged.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Shell, Widget};
use iced::keyboard::key::{Key, Named};
use iced::mouse::{self, Interaction};
use iced::{keyboard, touch, window, Element, Event, Length, Point, Rectangle, Size};

use super::Axis;

struct DragCapture<'a, M> {
    interaction: Interaction,
    on_move: Box<dyn Fn(Point) -> M + 'a>,
    on_release: M,
    on_cancel: M,
}

/// A layer over the whole view while a bar is dragged: the pointer moves and
/// the release are seen wherever the pointer is, also beside the layer and
/// outside the window. A `mouse_area` hears only what happens over it, so a
/// button let go elsewhere would leave the bar stuck to the pointer. A window
/// that loses the focus ends the drag too. Escape gives the drag up and goes no
/// further, or the page below would close. The points count from the corner of
/// the layer.
pub fn drag_capture<'a, M: Clone + 'a>(
    axis: Axis,
    on_move: impl Fn(Point) -> M + 'a,
    on_release: M,
    on_cancel: M,
) -> Element<'a, M> {
    Element::new(DragCapture {
        interaction: match axis {
            Axis::Columns => Interaction::ResizingHorizontally,
            Axis::Rows => Interaction::ResizingVertically,
        },
        on_move: Box::new(on_move),
        on_release,
        on_cancel,
    })
}

impl<M: Clone, Theme, Renderer: iced::advanced::Renderer> Widget<M, Theme, Renderer>
    for DragCapture<'_, M>
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position })
            | Event::Touch(touch::Event::FingerMoved { position, .. }) => {
                let corner = layout.bounds().position();
                let at = Point::new(position.x - corner.x, position.y - corner.y);
                shell.publish((self.on_move)(at));
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
            | Event::Window(window::Event::Unfocused) => shell.publish(self.on_release.clone()),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) => {
                shell.publish(self.on_cancel.clone());
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> Interaction {
        if cursor.is_over(layout.bounds()) {
            self.interaction
        } else {
            Interaction::None
        }
    }
}
