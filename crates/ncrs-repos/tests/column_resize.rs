//! Dragging the head of a list column: press, move, release.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::fixture;
use iced::{Point, Size};
use ncrs_config::repos::{ReposColumnWidths, ReposSettings};
use ncrs_i18n::Language;
use ncrs_repos::{update, view, Action, Ctx, Message, ReposKeys, State, ViewCtx};
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::repo_row::RepoColumn;
use ncrs_ui_kit::splitter::SplitMessage;
use ncrs_ui_kit::theme::size;

fn drag(fixture: &mut common::Fixture, column: RepoColumn, from: f32, to: f32) -> Vec<Action> {
    fixture.send(Message::Split(SplitMessage::Pressed(column)));
    fixture.send(Message::Split(SplitMessage::Moved(Point::new(from, 0.0))));
    fixture.send(Message::Split(SplitMessage::Moved(Point::new(to, 0.0))));
    fixture.send(Message::Split(SplitMessage::Released))
}

fn widths_of(actions: Vec<Action>) -> ReposColumnWidths {
    let Some(Action::ColumnsResized(widths)) = actions.into_iter().next() else {
        panic!("no widths reported");
    };
    widths
}

#[test]
fn dragging_the_name_edge_right_widens_it_and_reports_the_width_once() {
    let mut fixture = fixture(&["alpha"], 0);
    let actions = drag(&mut fixture, RepoColumn::Name, 400.0, 450.0);

    let wanted = ReposColumnWidths {
        name: Some(310),
        ..ReposColumnWidths::default()
    };
    assert_eq!(actions, vec![Action::ColumnsResized(wanted)]);
    assert!(fixture
        .send(Message::Split(SplitMessage::Released))
        .is_empty());
}

#[test]
fn a_column_behind_the_location_grows_when_its_left_edge_moves_left() {
    let mut fixture = fixture(&["alpha"], 0);
    fixture.ctx.settings.columns.branch = Some(200);
    let widths = widths_of(drag(&mut fixture, RepoColumn::Branch, 900.0, 860.0));
    assert_eq!(widths.branch, Some(240));
    assert_eq!(widths.name, None, "what was not dragged stays unremembered");
}

#[test]
fn a_column_stops_at_the_minimum_the_kit_gives_every_list() {
    let mut fixture = fixture(&["alpha"], 0);
    let widths = widths_of(drag(&mut fixture, RepoColumn::Name, 500.0, -5000.0));
    assert_eq!(widths.name, Some(size::COLUMN_MIN as u16));
}

#[test]
fn a_column_has_no_fixed_maximum_only_the_room_of_the_window() {
    let mut fixture = fixture(&["alpha"], 0);
    let widths = widths_of(drag(&mut fixture, RepoColumn::Name, 0.0, 5000.0));
    let name = f32::from(widths.name.unwrap());
    assert!(name > 400.0, "the room of the window is the limit: {name}");
    assert!(name < 1740.0, "the window is the limit: {name}");
}

#[test]
fn a_press_without_a_move_reports_nothing() {
    let mut fixture = fixture(&["alpha"], 0);
    fixture.send(Message::Split(SplitMessage::Pressed(RepoColumn::Standing)));
    assert!(fixture
        .send(Message::Split(SplitMessage::Released))
        .is_empty());
}

#[test]
fn a_double_click_forgets_the_remembered_width_of_that_column_only() {
    let mut fixture = fixture(&["alpha"], 0);
    fixture.ctx.settings.columns.branch = Some(200);
    fixture.ctx.settings.columns.name = Some(300);
    let actions = fixture.send(Message::Split(SplitMessage::Reset(RepoColumn::Branch)));
    let widths = widths_of(actions);
    assert_eq!(widths.branch, None);
    assert_eq!(widths.name, Some(300));
    fixture.ctx.settings.columns.branch = None;
    assert!(fixture
        .send(Message::Split(SplitMessage::Reset(RepoColumn::Branch)))
        .is_empty());
}

mod running {
    use super::*;

    const WINDOW: Size = Size::new(1740.0, 1130.0);
    type Running = ncrs_ui_kit::running_view::RunningView<
        State,
        Message,
        iced::Renderer,
        fn(&State) -> iced::Element<'_, Message, iced::Theme, iced::Renderer>,
        fn(&mut State, Message),
    >;

    fn settings() -> ReposSettings {
        let mut settings = ReposSettings::default();
        settings.columns.branch = Some(200);
        settings
    }

    fn the_view(state: &State) -> iced::Element<'_, Message, iced::Theme, iced::Renderer> {
        // Leaked once per test: the view borrows what it is given for as long as it lives.
        let palette: &'static ncrs_ui_kit::palette::Palette =
            Box::leak(Box::new(ThemePreset::Cosmic.palette()));
        let keys: &'static ReposKeys = Box::leak(Box::new(ReposKeys::defaults_for(true)));
        let keymap: &'static ncrs_config::keymap::Keymap = Box::leak(Box::default());
        let settings: &'static ReposSettings = Box::leak(Box::new(settings()));
        view(
            state,
            ViewCtx {
                disk_warning: None,
                space_key: "",
                lang: Language::English,
                palette,
                window: WINDOW,
                keys,
                keymap,
                home: None,
                now: common::now(),
                actions_available: true,
                settings,
                panes: ncrs_repos::SavedPanes::default(),
            },
        )
    }

    fn the_update(state: &mut State, message: Message) {
        let mut ctx = Ctx::new(Language::English);
        ctx.settings = settings();
        drop(update(state, message, &ctx));
    }

    /// The left edge of the branch column: the page inset, the columns
    /// after the location and the branch itself, counted from the right.
    fn branch_edge() -> f32 {
        // The standard widths of the three columns after it: 250, 160 and 122.
        WINDOW.width - ncrs_ui_kit::theme::spacing::XXL - 150.0 - 122.0 - 160.0 - 250.0 - 200.0
            + 2.0
    }

    #[tokio::test]
    async fn a_double_click_on_a_column_edge_resets_it_though_the_view_is_built_again_after_each_message(
    ) {
        let fixture = fixture(&["alpha", "beta"], 0);
        let mut running = Running::new(fixture.state, WINDOW, the_view, the_update)
            .await
            .expect("the tiny-skia renderer");
        let hovered = |view: &Running| {
            view.seen().iter().any(|message| {
                matches!(
                    message,
                    Message::Split(SplitMessage::Hover(RepoColumn::Branch))
                )
            })
        };
        let mut y = 0.0;
        while !hovered(&running) && y < 300.0 {
            running.at(Point::new(branch_edge(), y));
            y += 2.0;
        }
        assert!(hovered(&running), "no grip under the column edge");
        let at = Point::new(branch_edge(), y - 2.0);
        running.double_click(at);
        assert!(
            running.seen().iter().any(|message| matches!(
                message,
                Message::Split(SplitMessage::Reset(RepoColumn::Branch))
            )),
            "no Reset arrived; got {:?}",
            running.seen()
        );
    }
}
