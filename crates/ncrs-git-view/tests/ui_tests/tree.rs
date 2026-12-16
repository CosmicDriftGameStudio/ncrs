//! A drag must not rebuild the widget tree: the widgets keep their state (the
//! last click of a bar, the scroll position of a list) from press to release.

use super::*;
use iced::advanced::widget::operation::scrollable;
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Vector};

type Running = ncrs_ui_kit::running_view::RunningView<
    State,
    Message,
    iced::Renderer,
    fn(&State) -> iced::Element<'_, Message, iced::Theme, iced::Renderer>,
    fn(&mut State, Message),
>;

fn the_view(state: &State) -> iced::Element<'_, Message, iced::Theme, iced::Renderer> {
    // Leaked once per test: the view borrows its palette for as long as it lives.
    let palette: &'static ncrs_ui_kit::palette::Palette =
        Box::leak(Box::new(ThemePreset::Cosmic.palette()));
    let keys: &'static ncrs_git_view::GitKeys = Box::leak(Box::default());
    let keymap: &'static ncrs_config::keymap::Keymap = Box::leak(Box::default());
    view(
        state,
        ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::German,
            palette,
            date_format: DateFormat::Iso,
            window: WINDOW,
            columns: CommitColumns::STANDARD,
            panes: SavedPanes::NONE,
            home: Path::new("/Users/marc"),
            keys,
            keymap,
            pull_default: ncrs_git::PullStrategy::FastForwardOnly,
        },
    )
}

fn the_update(state: &mut State, message: Message) {
    drop(update(state, message, &Ctx::new(Language::German)));
}

async fn running(state: State) -> Running {
    Running::new(state, WINDOW, the_view, the_update)
        .await
        .expect("the tiny-skia renderer")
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
    let mut running = running(with_long_sidebar()).await;
    running.double_click(sidebar_bar());
    assert!(
        running
            .seen()
            .iter()
            .any(|message| matches!(message, Message::Split(SplitMessage::Reset(Split::Sidebar)))),
        "no Reset arrived; got {:?}",
        running
            .seen()
            .iter()
            .map(|message| format!("{message:?}"))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_button_let_go_outside_the_window_ends_the_drag() {
    let mut running = running(with_long_sidebar()).await;
    running.at(sidebar_bar());
    running.press();
    running.at(Point::new(sidebar_bar().x + 60.0, 400.0));
    running.at(Point::new(sidebar_bar().x + 80.0, -40.0));
    running.release();
    let split_messages = |view: &Running| {
        view.seen()
            .iter()
            .filter(|message| {
                matches!(
                    message,
                    Message::Split(SplitMessage::Moved(_) | SplitMessage::Released)
                )
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    let sent = split_messages(&running);
    assert!(
        matches!(sent.last(), Some(Message::Split(SplitMessage::Released))),
        "{sent:?}"
    );
    running.at(Point::new(700.0, 500.0));
    assert_eq!(
        split_messages(&running).len(),
        sent.len(),
        "the bar still follows"
    );
}

#[tokio::test]
async fn a_list_keeps_its_scroll_position_while_a_bar_is_dragged() {
    let mut running = running(with_long_sidebar()).await;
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

#[tokio::test]
async fn a_double_click_on_a_column_bar_resets_it_though_the_view_is_built_again_after_each_message(
) {
    use ncrs_ui_kit::git_rows::CommitColumn;

    let mut running = running(on_a_commit()).await;
    let hovered = |view: &Running| {
        view.seen().iter().any(|message| {
            matches!(
                message,
                Message::ColumnSplit(SplitMessage::Hover(CommitColumn::Author))
            )
        })
    };
    let mut found = None;
    'rows: for y in (40..220).step_by(6) {
        for x in (500..1500).step_by(3) {
            running.at(Point::new(x as f32, y as f32));
            if hovered(&running) {
                found = Some(Point::new(x as f32, y as f32));
                break 'rows;
            }
        }
    }
    let at = found.expect("no bar before the author column");
    running.double_click(at);
    assert!(
        running.seen().iter().any(|message| matches!(
            message,
            Message::ColumnSplit(SplitMessage::Reset(CommitColumn::Author))
        )),
        "no Reset arrived; got {:?}",
        running
            .seen()
            .iter()
            .map(|message| format!("{message:?}"))
            .collect::<Vec<_>>()
    );
}

fn on_a_commit() -> State {
    let mut state = repository();
    on_commit(&mut state);
    state
}
