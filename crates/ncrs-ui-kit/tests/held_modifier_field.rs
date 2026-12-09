//! A field opened by a shortcut (⌘G) appears while ⌘ is still held, so it never
//! sees that modifier go down. The vendored iced text field takes the held
//! modifiers from every key press (vendor/iced_widget/NCRS-PATCH.md).

#![allow(
    clippy::tests_outside_test_module,
    reason = "an integration test file: the tests are the file"
)]

use iced::keyboard::{self, Key, Modifiers};
use iced::{Event, Point, Settings, Size};
use iced_test::simulator::click;
use iced_test::Simulator;

#[derive(Debug, Clone, PartialEq)]
enum Typed {
    Text(String),
}

fn press_with(letter: &str, held: Modifiers) -> Event {
    let key = Key::Character(letter.into());
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: held,
        repeat: false,
        text: Some(letter.into()),
    })
}

fn typed_after(press: Event) -> Vec<Typed> {
    let field: iced::Element<'_, Typed> = iced::widget::text_input("", "abc")
        .on_input(Typed::Text)
        .into();
    let mut simulator = Simulator::with_size(Settings::default(), Size::new(300.0, 40.0), field);
    simulator.point_at(Point::new(150.0, 20.0));
    let _ = simulator.simulate(click());
    let _ = simulator.simulate([press]);
    simulator.into_messages().collect()
}

#[test]
fn a_command_key_in_a_field_that_never_saw_command_go_down_types_no_letter() {
    assert_eq!(typed_after(press_with("a", Modifiers::COMMAND)), Vec::new());
}

#[test]
fn a_plain_key_still_types() {
    assert_eq!(
        typed_after(press_with("a", Modifiers::empty())),
        vec![Typed::Text("abca".to_owned())]
    );
}
