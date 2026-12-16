use std::path::{Path, PathBuf};
use std::time::Instant;

use iced::keyboard::Modifiers;
use iced::{Point, Size};
use ncrs_core::PanelSide;
use ncrs_i18n::Language;
use ncrs_ui_kit::splitter::{Direction, Resized, SplitMessage, SplitState, Step};
use ncrs_ui_kit::theme::size;

use super::*;
use crate::action::Action;
use crate::ctx::{ColumnSettings, Ctx};
use crate::message::PanelMessage;
use crate::panel::PanelState;
use crate::state::Panels;
use crate::update::update;

const WIDE: f32 = 1740.0;

fn panels() -> Panels {
    Panels::new(
        PanelState::new(PathBuf::from("/")),
        PanelState::new(PathBuf::from("/")),
        PanelSide::Left,
    )
}

fn send(
    panels: &mut Panels,
    width: f32,
    saved: Option<u16>,
    message: SplitMessage<Bar>,
) -> Vec<Action> {
    let clock = Instant::now;
    let session_home = |_: &ncrs_fs::remote::ServerId| None;
    let ctx = Ctx {
        columns: ColumnSettings::STANDARD,
        has_hermes_column: false,
        visible_rows: 20,
        window_size: Size::new(width, 1130.0),
        left_panel_width: saved,
        modifiers: Modifiers::empty(),
        is_context_click: false,
        pointer: Point::ORIGIN,
        overlay_is_open: false,
        context_menu_is_open: false,
        clock: &clock,
        nearest_existing_directory: |_| None,
        lang: Language::English,
        home: Path::new("/"),
        session_home: &session_home,
        saved_servers: &[],
    };
    update(panels, PanelMessage::Split(message), &ctx).1
}

fn drag(panels: &mut Panels, width: f32, saved: Option<u16>, from: f32, to: f32) -> Vec<Action> {
    send(panels, width, saved, SplitMessage::Pressed(Bar::Between));
    send(
        panels,
        width,
        saved,
        SplitMessage::Moved(Point::new(from, 10.0)),
    );
    send(
        panels,
        width,
        saved,
        SplitMessage::Moved(Point::new(to, 10.0)),
    );
    send(panels, width, saved, SplitMessage::Released)
}

#[test]
fn without_a_saved_width_each_panel_has_half_of_what_the_bar_leaves() {
    let split = SplitState::default();
    for width in [900.0, 1203.0, WIDE, 2560.0] {
        let left = panel_width(&split, PanelSide::Left, width, None);
        let right = panel_width(&split, PanelSide::Right, width, None);
        assert!((left - right).abs() <= 1.0, "{width}: {left} vs {right}");
        assert_eq!(left + right + size::SPLITTER, width);
        assert_eq!(
            panel_left(&split, PanelSide::Right, width, None),
            left + size::SPLITTER
        );
    }
}

#[test]
fn dragging_to_the_far_right_leaves_the_right_panel_its_minimum() {
    let mut panels = panels();
    let actions = drag(&mut panels, WIDE, None, 800.0, 5000.0);
    let max = (WIDE - size::SPLITTER - PANEL_MIN) as u16;
    assert_eq!(
        actions,
        vec![Action::PaneResized(Resized {
            id: Bar::Between,
            size: Some(max)
        })]
    );
    let right = panel_width(&panels.split, PanelSide::Right, WIDE, Some(max));
    assert_eq!(right, PANEL_MIN);
}

#[test]
fn dragging_to_the_far_left_leaves_the_left_panel_its_minimum() {
    let mut panels = panels();
    let actions = drag(&mut panels, WIDE, None, 800.0, -5000.0);
    assert_eq!(
        actions,
        vec![Action::PaneResized(Resized {
            id: Bar::Between,
            size: Some(PANEL_MIN as u16)
        })]
    );
}

#[test]
fn while_the_bar_is_dragged_both_panels_follow_the_pointer() {
    let mut panels = panels();
    send(&mut panels, WIDE, None, SplitMessage::Pressed(Bar::Between));
    send(
        &mut panels,
        WIDE,
        None,
        SplitMessage::Moved(Point::new(865.0, 0.0)),
    );
    send(
        &mut panels,
        WIDE,
        None,
        SplitMessage::Moved(Point::new(965.0, 0.0)),
    );
    let left = panel_width(&panels.split, PanelSide::Left, WIDE, None);
    let right = panel_width(&panels.split, PanelSide::Right, WIDE, None);
    let half = ((WIDE - size::SPLITTER) / 2.0).floor();
    assert_eq!(left, half + 100.0);
    assert_eq!(left + right + size::SPLITTER, WIDE);
}

#[test]
fn a_double_click_on_the_bar_brings_back_the_middle() {
    let mut panels = panels();
    let saved = Some(1000);
    let actions = send(&mut panels, WIDE, saved, SplitMessage::Reset(Bar::Between));
    assert_eq!(
        actions,
        vec![Action::PaneResized(Resized {
            id: Bar::Between,
            size: None
        })]
    );
    let half = panel_width(&panels.split, PanelSide::Left, WIDE, None);
    assert_eq!(half, ((WIDE - size::SPLITTER) / 2.0).floor());
}

#[test]
fn a_saved_width_survives_a_window_that_is_too_small_for_it() {
    let split = SplitState::default();
    let saved = Some(1100);
    let small = 900.0;
    let left = panel_width(&split, PanelSide::Left, small, saved);
    let right = panel_width(&split, PanelSide::Right, small, saved);
    assert_eq!(right, PANEL_MIN.max(small - size::SPLITTER - left));
    assert!(right >= PANEL_MIN - 1.0);
    // The saved value itself is only what the caller holds: the large window shows it again.
    assert_eq!(panel_width(&split, PanelSide::Left, WIDE, saved), 1100.0);
}

#[test]
fn a_nudge_moves_the_bar_by_one_step_and_asks_to_save_it() {
    let mut panels = panels();
    let half = ((WIDE - size::SPLITTER) / 2.0).floor() as u16;
    let actions = send(
        &mut panels,
        WIDE,
        None,
        SplitMessage::Nudge(Bar::Between, Step::Fine, Direction::Wider),
    );
    assert_eq!(
        actions,
        vec![Action::PaneResized(Resized {
            id: Bar::Between,
            size: Some(half + 16)
        })]
    );
}

#[test]
fn a_press_on_the_bar_starts_neither_a_file_drag_nor_a_column_change() {
    let mut panels = panels();
    send(&mut panels, WIDE, None, SplitMessage::Pressed(Bar::Between));
    assert!(panels.drag.is_none());
    assert!(panels.header_press.is_none());
    assert!(panels.split.is_dragging());
}
