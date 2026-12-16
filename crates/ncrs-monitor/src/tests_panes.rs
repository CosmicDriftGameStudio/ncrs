//! The two handles of the page: how far they go, what a key does on them and
//! what the row count and the picture follow.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::{Point, Size};
use iced_test::Simulator;
use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
use ncrs_ui_kit::splitter::{Resized, SplitMessage};
use ncrs_ui_kit::theme::{self, size};

use super::{ctx_at, drive, many_tasks, open_state, view_ctx, WINDOW};
use crate::layout::{top_band_content, visible_rows, TOP_BAND_HEIGHT, TOP_BAND_MIN};
use crate::panes::Layout;
use crate::*;

fn ctx_with(saved: SavedPanes, window: Size) -> Ctx {
    Ctx {
        window_size: window,
        panes: saved,
        ..ctx_at(std::time::Instant::now())
    }
}

/// Presses the handle, drags the pointer from `from` to `to` and lets go.
fn drag(state: &mut State, split: Split, from: Point, to: Point, ctx: &Ctx) -> Option<Action> {
    let _ = update(
        state,
        MonitorMessage::Split(SplitMessage::Pressed(split)),
        ctx,
    );
    for point in [from, to] {
        let _ = update(
            state,
            MonitorMessage::Split(SplitMessage::Moved(point)),
            ctx,
        );
    }
    update(state, MonitorMessage::Split(SplitMessage::Released), ctx).1
}

fn resized(split: Split, size: Option<u16>) -> Option<Action> {
    Some(Action::PaneResized(Resized { id: split, size }))
}

fn facts(state: &State) -> KeyFacts {
    KeyFacts::of(state, false, false)
}

fn press(state: &mut State, named: Named, modifiers: Modifiers, ctx: &Ctx) -> Option<Action> {
    let key = Key::Named(named);
    let Some(MonitorKey::Message(message)) = monitor_key(&key, modifiers, facts(state)) else {
        return None;
    };
    update(state, message, ctx).1
}

#[test]
fn the_side_band_goes_as_wide_as_the_tasks_keep_their_minimum() {
    let mut state = open_state(many_tasks(5));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    let action = drag(
        &mut state,
        Split::Side,
        Point::new(468.0, 300.0),
        Point::new(5000.0, 300.0),
        &ctx,
    );
    let widest = WINDOW.width - size::SPLITTER - size::MIDDLE_MIN_COLUMNS;
    assert_eq!(action, resized(Split::Side, Some(widest as u16)));
}

#[test]
fn the_side_band_goes_down_to_the_width_the_rows_need() {
    let mut state = open_state(many_tasks(5));
    let saved = SavedPanes {
        side: Some(600),
        top: None,
    };
    let ctx = ctx_with(saved, WINDOW);
    let action = drag(
        &mut state,
        Split::Side,
        Point::new(600.0, 300.0),
        Point::new(0.0, 300.0),
        &ctx,
    );
    assert_eq!(action, resized(Split::Side, Some(468)));
}

#[test]
fn the_top_band_goes_as_tall_as_the_tasks_keep_their_minimum_and_no_lower_than_its_content() {
    let mut state = open_state(many_tasks(5));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    let tallest =
        WINDOW.height - size::TITLE_BAR - size::STATUS_BAR - size::SPLITTER - size::MIDDLE_MIN_ROWS;
    let action = drag(
        &mut state,
        Split::Top,
        Point::new(300.0, 174.0),
        Point::new(300.0, 5000.0),
        &ctx,
    );
    assert_eq!(action, resized(Split::Top, Some(tallest as u16)));
    let tall = SavedPanes {
        top: Some(400),
        ..SavedPanes::default()
    };
    let lowered = drag(
        &mut state,
        Split::Top,
        Point::new(300.0, 174.0),
        Point::new(300.0, -5000.0),
        &ctx_with(tall, WINDOW),
    );
    assert_eq!(lowered, resized(Split::Top, Some(TOP_BAND_MIN as u16)));
}

#[test]
fn a_double_click_sets_a_handle_back_and_only_tells_the_app_when_it_was_moved() {
    let mut state = open_state(many_tasks(5));
    let saved = SavedPanes {
        side: Some(600),
        top: None,
    };
    let ctx = ctx_with(saved, WINDOW);
    let reset = |on: &mut State, split| {
        update(on, MonitorMessage::Split(SplitMessage::Reset(split)), &ctx).1
    };
    assert_eq!(reset(&mut state, Split::Side), resized(Split::Side, None));
    assert_eq!(reset(&mut state, Split::Top), None);
}

#[test]
fn a_saved_size_survives_a_window_too_small_for_it() {
    let saved = SavedPanes {
        side: Some(800),
        top: Some(300),
    };
    let small = Size::new(700.0, 400.0);
    let layout = Layout::new(small, saved);
    let state = open_state(many_tasks(5));
    assert_eq!(layout.side_width(&state), 468.0);
    assert!(layout.top_height(&state) < 300.0);
    assert_eq!(layout.pane(Split::Side).saved, Some(800));
    let roomy = Layout::new(Size::new(1740.0, 1130.0), saved);
    assert_eq!(roomy.side_width(&state), 800.0);
    assert_eq!(roomy.top_height(&state), 300.0);
}

#[test]
fn without_dragging_the_handles_stand_where_the_bands_always_were() {
    let state = open_state(many_tasks(5));
    let at = |width: f32| Layout::new(Size::new(width, 900.0), SavedPanes::default());
    assert_eq!(at(1000.0).side_width(&state), 420.0 + 48.0);
    assert_eq!(at(1200.0).side_width(&state), 420.0 + 48.0);
    assert_eq!(at(1740.0).side_width(&state), 590.0 + 48.0);
    assert_eq!(at(1200.0).top_height(&state), TOP_BAND_HEIGHT);
}

#[test]
fn a_taller_top_band_leaves_fewer_rows_and_the_cursor_stays_in_view() {
    let mut state = open_state(many_tasks(80));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    let _ = update(&mut state, MonitorMessage::Last, &ctx);
    let before = visible_rows(WINDOW.height, TOP_BAND_HEIGHT);
    let _ = update(
        &mut state,
        MonitorMessage::Split(SplitMessage::Pressed(Split::Top)),
        &ctx,
    );
    for y in [174.0, 374.0] {
        let _ = update(
            &mut state,
            MonitorMessage::Split(SplitMessage::Moved(Point::new(300.0, y))),
            &ctx,
        );
    }
    let layout = Layout::new(WINDOW, SavedPanes::default());
    let shown = layout.top_height(&state);
    assert_eq!(
        shown,
        TOP_BAND_HEIGHT + 200.0,
        "the drag is shown while it lasts"
    );
    let rows = visible_rows(WINDOW.height, shown);
    assert!(rows < before);
    let first = state.window.offset(state.order.len(), rows);
    assert!((first..first + rows).contains(&state.cursor_index));
}

#[test]
fn tab_walks_over_the_drives_and_both_handles_and_back_and_shift_tab_goes_the_other_way() {
    let mut state = open_state(many_tasks(5));
    state.test_put_drives(vec![drive("data", "/Volumes/data", "apfs")]);
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    let stops = |on: &State| (on.drive_focus, on.bar_focus);
    for expected in [
        (Some(0), None),
        (None, Some(Split::Side)),
        (None, Some(Split::Top)),
        (None, None),
    ] {
        press(&mut state, Named::Tab, Modifiers::empty(), &ctx);
        assert_eq!(stops(&state), expected);
    }
    press(&mut state, Named::Tab, Modifiers::SHIFT, &ctx);
    assert_eq!(stops(&state), (None, Some(Split::Top)));
    press(&mut state, Named::Tab, Modifiers::SHIFT, &ctx);
    press(&mut state, Named::Tab, Modifiers::SHIFT, &ctx);
    assert_eq!(stops(&state), (Some(0), None));
}

#[test]
fn the_arrows_move_the_handle_that_has_the_keys_and_the_app_is_told() {
    let mut state = open_state(many_tasks(5));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    state.bar_focus = Some(Split::Top);
    assert_eq!(
        press(&mut state, Named::ArrowDown, Modifiers::empty(), &ctx),
        resized(Split::Top, Some(TOP_BAND_HEIGHT as u16 + 16))
    );
    state.bar_focus = Some(Split::Side);
    assert_eq!(
        press(&mut state, Named::ArrowRight, Modifiers::SHIFT, &ctx),
        resized(Split::Side, Some(468 + 64))
    );
    let saved = SavedPanes {
        side: Some(700),
        top: None,
    };
    let saved_ctx = ctx_with(saved, WINDOW);
    assert_eq!(
        press(&mut state, Named::Home, Modifiers::empty(), &saved_ctx),
        resized(Split::Side, None)
    );
}

#[test]
fn escape_on_a_handle_gives_the_keys_back_to_the_tasks_and_does_not_close_the_page() {
    let mut state = open_state(many_tasks(5));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    state.bar_focus = Some(Split::Side);
    let _ = update(&mut state, MonitorMessage::Escape, &ctx);
    assert_eq!(state.bar_focus, None);
    assert!(state.is_open());
}

/// The page at the window size of the acceptance pictures, 80 tasks, two drives.
fn matches_panes_picture(saved: SavedPanes, name: &str) {
    let window = Size::new(1740.0, 1130.0);
    let mut state = open_state(many_tasks(80));
    state.test_put_drives(vec![
        drive("Macintosh HD", "/", "apfs"),
        drive("Backup", "/Volumes/Backup", "apfs"),
    ]);
    let ctx = ViewCtx {
        window_size: window,
        panes: saved,
        ..view_ctx()
    };
    let palette = ncrs_ui_kit::palette::ThemePreset::DEFAULT.palette();
    let content = iced::widget::container(view(&state, ctx))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(theme::root(&palette));
    let mut simulator = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        window,
        content,
    );
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .unwrap();
    assert!(matches, "{name} differs from its image");
}

#[test]
fn a_page_dragged_wide_and_tall_matches_its_picture() {
    let saved = SavedPanes {
        side: Some(760),
        top: Some(230),
    };
    matches_panes_picture(saved, "system-page-panes-dragged");
}

#[test]
fn a_page_dragged_as_small_as_it_goes_matches_its_picture() {
    let saved = SavedPanes {
        side: Some(1),
        top: Some(1),
    };
    matches_panes_picture(saved, "system-page-panes-smallest");
}

#[test]
fn a_page_with_the_narrowest_task_table_still_names_the_programs() {
    let saved = SavedPanes {
        side: Some(u16::MAX),
        top: None,
    };
    matches_panes_picture(saved, "system-page-panes-narrow-tasks");
}

#[test]
fn a_page_as_it_opens_matches_its_picture() {
    matches_panes_picture(SavedPanes::default(), "system-page-panes-default");
}

#[test]
fn a_lower_top_band_drops_the_host_line_then_the_detail_line_and_a_taller_one_makes_the_bars_taller(
) {
    let full = top_band_content(TOP_BAND_HEIGHT);
    assert!(full.host_line && full.detail_line);
    assert!(full.bar_height < 9.0, "the usual bar at the usual height");
    let taller = top_band_content(TOP_BAND_HEIGHT + 100.0);
    assert!(taller.host_line && taller.detail_line);
    assert!((taller.bar_height - full.bar_height - 100.0).abs() < 0.01);
    let without_host = top_band_content(TOP_BAND_HEIGHT - 30.0);
    assert!(!without_host.host_line && without_host.detail_line);
    let least = top_band_content(TOP_BAND_MIN);
    assert!(!least.host_line && !least.detail_line);
    assert!(least.bar_height < 9.0, "no room is wasted on the bars");
}

#[test]
fn the_hint_of_a_handle_names_only_the_arrows_that_move_it() {
    let text = |split: Split| ncrs_i18n::Language::English.text(split.status_text());
    assert!(text(Split::Top).contains('\u{2191}') && !text(Split::Top).contains('\u{2190}'));
    assert!(text(Split::Side).contains('\u{2190}') && !text(Split::Side).contains('\u{2191}'));
}

#[test]
fn a_click_on_the_page_takes_the_keys_from_a_handle_and_a_tick_does_not() {
    let mut state = open_state(many_tasks(5));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    state.bar_focus = Some(Split::Top);
    let _ = update(&mut state, MonitorMessage::Tick, &ctx);
    assert_eq!(state.bar_focus, Some(Split::Top));
    let _ = update(&mut state, MonitorMessage::ToggleGroups, &ctx);
    assert_eq!(state.bar_focus, None);
}

#[test]
fn a_click_on_a_task_takes_the_keys_from_the_drives() {
    let mut state = open_state(many_tasks(5));
    let ctx = ctx_with(SavedPanes::default(), WINDOW);
    state.drive_focus = Some(0);
    let _ = update(&mut state, MonitorMessage::SelectRow(1), &ctx);
    assert_eq!(state.drive_focus, None);
}
