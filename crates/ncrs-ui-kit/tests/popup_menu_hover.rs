//! The app drops a menu hover while the pointer has not moved since a key press, and
//! that check can run before the pointer is updated. So the row sends its hover on
//! every movement inside it, not only when the cursor enters.

#![allow(
    clippy::tests_outside_test_module,
    reason = "an integration test file: the tests are the file"
)]

use iced::{mouse, Element, Event, Point, Settings, Size};
use iced_test::Simulator;
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::popup_menu::menu_item;

#[derive(Debug, Clone, PartialEq)]
enum Menu {
    Pressed,
    Hovered,
}

fn hovers_after(enabled: bool, moves: &[Point]) -> usize {
    let palette = ThemePreset::Cosmic.palette();
    let item: Element<'_, Menu> = menu_item(
        "Open",
        false,
        enabled.then_some(Menu::Pressed),
        Some(Menu::Hovered),
        &palette,
    );
    let mut simulator = Simulator::with_size(Settings::default(), Size::new(300.0, 100.0), item);
    for &point in moves {
        simulator.point_at(point);
        let _ = simulator.simulate([Event::Mouse(mouse::Event::CursorMoved { position: point })]);
    }
    simulator
        .into_messages()
        .filter(|message| *message == Menu::Hovered)
        .count()
}

#[test]
fn every_movement_inside_an_enabled_item_sends_a_hover() {
    let enter = Point::new(20.0, 10.0);
    let first = hovers_after(true, &[enter]);
    let after_two_more = hovers_after(
        true,
        &[enter, Point::new(22.0, 10.0), Point::new(24.0, 10.0)],
    );
    assert_eq!(after_two_more, first + 2);
}

#[test]
fn a_disabled_item_sends_no_hover() {
    assert_eq!(
        hovers_after(false, &[Point::new(20.0, 10.0), Point::new(22.0, 10.0)]),
        0
    );
}
