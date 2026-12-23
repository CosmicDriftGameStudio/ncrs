//! A shortcut types no letter into a text field, AltGr characters still do
//! (vendor/iced_widget/NCRS-PATCH.md).

use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{text_editor, text_input};
use iced::{Element, Event, Point, Settings, Size};
use iced_test::simulator::click;
use iced_test::Simulator;

fn press(letter: &str, held: Modifiers) -> Event {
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

fn sent_after<Sent>(field: Element<'_, Sent>, event: Event) -> Vec<Sent> {
    let mut simulator = Simulator::with_size(Settings::default(), Size::new(300.0, 40.0), field);
    simulator.point_at(Point::new(150.0, 20.0));
    let _ = simulator.simulate(click());
    let _ = simulator.simulate([event]);
    simulator.into_messages().collect()
}

fn typed_into_a_line(letter: &str, held: Modifiers) -> Vec<String> {
    let field = text_input("", "abc").on_input(|typed| typed);
    sent_after(field.into(), press(letter, held))
}

fn edits_of_a_text(letter: &str, held: Modifiers) -> usize {
    let content = text_editor::Content::with_text("abc");
    let field = text_editor(&content).on_action(|action| action);
    sent_after(field.into(), press(letter, held))
        .iter()
        .filter(|action| action.is_edit())
        .count()
}

#[test]
fn a_shortcut_types_no_letter() {
    let held = Modifiers::COMMAND | Modifiers::SHIFT;

    assert_eq!(typed_into_a_line("k", held), Vec::<String>::new());
    assert_eq!(edits_of_a_text("k", held), 0);
}

#[test]
fn an_alt_gr_character_still_types() {
    let held = Modifiers::CTRL | Modifiers::ALT;

    assert_eq!(typed_into_a_line("@", held), vec!["abc@".to_owned()]);
    assert_eq!(edits_of_a_text("@", held), 1);
}
