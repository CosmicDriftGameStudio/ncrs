//! A drag must not rebuild the widget tree: the widgets keep their state (the
//! last click of a bar, the scroll position of a list) from press to release.

use super::*;
use iced::advanced::widget::operation::scrollable;
use iced::advanced::widget::{Id, Operation};
use iced::{mouse, Rectangle, Vector};
use iced_test::runtime::user_interface::{Cache, UserInterface};

/// The tab as the app runs it: the view is built again after every update and
/// the widget state is carried over in the cache.
struct Running {
    state: State,
    renderer: iced::Renderer,
    cache: Option<Cache>,
    cursor: mouse::Cursor,
    seen: Vec<Message>,
}

impl Running {
    async fn new(state: State) -> Self {
        use iced::advanced::renderer::Headless;
        let renderer = <iced::Renderer as Headless>::new(
            ncrs_ui_kit::APP_FONT,
            iced::Pixels(16.0),
            Some("tiny-skia"),
        )
        .await
        .expect("the tiny-skia renderer");
        Self {
            state,
            renderer,
            cache: Some(Cache::default()),
            cursor: mouse::Cursor::Unavailable,
            seen: Vec::new(),
        }
    }

    /// Builds the view as the app does, hands it to `act` and keeps its cache.
    fn run<R>(
        &mut self,
        act: impl FnOnce(
            &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
            &mut iced::Renderer,
        ) -> R,
    ) -> R {
        let palette = ThemePreset::Cosmic.palette();
        let keys = ncrs_git_view::GitKeys::default();
        let keymap = ncrs_config::keymap::Keymap::default();
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::German,
            palette: &palette,
            date_format: DateFormat::Iso,
            window: WINDOW,
            columns: CommitColumns::STANDARD,
            panes: SavedPanes::NONE,
            home: Path::new("/Users/marc"),
            keys: &keys,
            keymap: &keymap,
            pull_default: ncrs_git::PullStrategy::FastForwardOnly,
        };
        let mut interface = UserInterface::build(
            view(&self.state, ctx),
            WINDOW,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let result = act(&mut interface, &mut self.renderer);
        self.cache = Some(interface.into_cache());
        result
    }

    /// Delivers the events to the freshly built view, then applies what it sent.
    fn send(&mut self, events: &[iced::Event]) {
        for event in events {
            if let iced::Event::Mouse(mouse::Event::CursorMoved { position }) = event {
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
        let ctx = Ctx::new(Language::German);
        for message in messages {
            self.seen.push(message.clone());
            drop(update(&mut self.state, message, &ctx));
        }
    }

    fn operate(&mut self, operation: &mut dyn Operation) {
        self.run(|interface, renderer| interface.operate(renderer, operation));
    }

    fn at(&mut self, point: Point) {
        self.send(&[iced::Event::Mouse(mouse::Event::CursorMoved {
            position: point,
        })]);
    }

    fn press(&mut self) {
        self.send(&[iced::Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
    }

    fn release(&mut self) {
        self.send(&[iced::Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
    }
}

struct ScrollOf {
    id: Id,
    at: Option<f32>,
}

impl Operation for ScrollOf {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn scrollable::Scrollable,
    ) {
        if id == Some(&self.id) {
            self.at = Some(translation.y);
        }
    }
}

fn scrolled(running: &mut Running) -> Option<f32> {
    let mut read = ScrollOf {
        id: Id::new("git-sidebar"),
        at: None,
    };
    running.operate(&mut read);
    read.at
}

/// A repository whose sidebar is longer than the window, so that it scrolls.
fn with_long_sidebar() -> State {
    let mut state = repository();
    on_commit(&mut state);
    let (read_refs, _) = state.loads.refs.begin();
    let overview = ncrs_git::RefsOverview {
        main_branch: Some("main".to_owned()),
        local: (0..80)
            .map(|number| branch(&format!("feature/number-{number}"), number == 0, 0, 0))
            .collect(),
        ..ncrs_git::RefsOverview::default()
    };
    drop(update(
        &mut state,
        Message::RefsLoaded(read_refs, Box::new(Ok(overview))),
        &CTX,
    ));
    state
}

fn sidebar_bar() -> Point {
    Point::new(
        ncrs_ui_kit::theme::size::SIDE_PANE + ncrs_ui_kit::theme::size::SPLITTER / 2.0,
        400.0,
    )
}

#[tokio::test]
async fn a_double_click_on_a_bar_resets_it_though_the_view_is_built_again_after_each_message() {
    let mut running = Running::new(with_long_sidebar()).await;
    running.at(sidebar_bar());
    for _ in 0..2 {
        running.press();
        running.release();
    }
    assert!(
        running
            .seen
            .iter()
            .any(|message| matches!(message, Message::Split(SplitMessage::Reset(Split::Sidebar)))),
        "no Reset arrived; got {:?}",
        running
            .seen
            .iter()
            .map(|message| format!("{message:?}"))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_list_keeps_its_scroll_position_while_a_bar_is_dragged() {
    let mut running = Running::new(with_long_sidebar()).await;
    let mut scroll = scrollable::scroll_to(
        Id::new("git-sidebar"),
        iced::widget::scrollable::AbsoluteOffset {
            x: None,
            y: Some(150.0),
        },
    );
    running.operate(&mut scroll);
    let before = scrolled(&mut running);
    assert_eq!(before, Some(150.0), "the fixture sidebar has to scroll");
    running.at(sidebar_bar());
    running.press();
    running.at(Point::new(sidebar_bar().x + 60.0, 400.0));
    running.release();
    assert_eq!(scrolled(&mut running), before);
}
