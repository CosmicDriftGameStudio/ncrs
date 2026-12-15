//! A tab as the app runs it, for tests: the view is built again after every
//! message and the widget state (the last click of a bar, the scroll
//! positions) is carried over in the cache. A test that builds the view once
//! and sends a few events does not see what the widgets lose between two
//! messages.

use iced::advanced::renderer::Headless;
use iced::advanced::widget::Operation;
use iced::{mouse, Element, Event, Point, Size};
use iced_test::runtime::user_interface::{Cache, UserInterface};

/// A state, its view and update, and what the view sent so far.
pub struct RunningView<State, Message, Renderer, View, Update> {
    state: State,
    seen: Vec<Message>,
    window: Size,
    view: View,
    update: Update,
    renderer: Renderer,
    cache: Option<Cache>,
    cursor: mouse::Cursor,
}

impl<State, Message, Renderer, View, Update> std::fmt::Debug
    for RunningView<State, Message, Renderer, View, Update>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningView").finish_non_exhaustive()
    }
}

impl<State, Message, Renderer, View, Update> RunningView<State, Message, Renderer, View, Update>
where
    Message: Clone,
    Renderer: Headless + iced::advanced::Renderer,
    View: for<'a> Fn(&'a State) -> Element<'a, Message, iced::Theme, Renderer>,
    Update: FnMut(&mut State, Message),
{
    /// The renderer is the software one, so the test needs no graphics card;
    /// `None` where the build has none.
    pub async fn new(state: State, window: Size, view: View, update: Update) -> Option<Self> {
        let renderer =
            Renderer::new(crate::APP_FONT, iced::Pixels(16.0), Some("tiny-skia")).await?;
        Some(Self {
            state,
            seen: Vec::new(),
            window,
            view,
            update,
            renderer,
            cache: Some(Cache::default()),
            cursor: mouse::Cursor::Unavailable,
        })
    }

    /// Every message the view sent, in order.
    pub fn seen(&self) -> &[Message] {
        &self.seen
    }

    fn run<R>(
        &mut self,
        act: impl FnOnce(&mut UserInterface<'_, Message, iced::Theme, Renderer>, &mut Renderer) -> R,
    ) -> R {
        let mut interface = UserInterface::build(
            (self.view)(&self.state),
            self.window,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let result = act(&mut interface, &mut self.renderer);
        self.cache = Some(interface.into_cache());
        result
    }

    /// Delivers the events to the freshly built view, then applies what it sent.
    pub fn send(&mut self, events: &[Event]) {
        for event in events {
            if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(*position);
            }
        }
        let cursor = self.cursor;
        let messages = self.run(|interface, renderer| {
            let mut messages = Vec::new();
            let mut clipboard = iced_test::core::clipboard::Null;
            let _ = interface.update(events, cursor, renderer, &mut clipboard, &mut messages);
            messages
        });
        for message in messages {
            self.seen.push(message.clone());
            (self.update)(&mut self.state, message);
        }
    }

    /// Runs a widget operation (reading or setting a scroll position).
    pub fn operate(&mut self, operation: &mut dyn Operation) {
        self.run(|interface, renderer| interface.operate(renderer, operation));
    }

    pub fn at(&mut self, point: Point) {
        self.send(&[Event::Mouse(mouse::Event::CursorMoved { position: point })]);
    }

    pub fn press(&mut self) {
        self.send(&[Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
    }

    pub fn release(&mut self) {
        self.send(&[Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
    }

    /// A double click at `point`: two presses and releases.
    pub fn double_click(&mut self, point: Point) {
        self.at(point);
        for _ in 0..2 {
            self.press();
            self.release();
        }
    }
}
