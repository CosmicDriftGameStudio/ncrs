//! One Escape closes a dialog of Hermes, also from inside one of its fields,
//! which capture the key before the key routing sees it.

use crate::app::*;
use crate::messages::SettingsFeature;
use ncrs_hermes_ui::message::{SortingMessage, TargetsMessage};

fn press_escape_in_a_field(app: &mut App) {
    app.publish_key_state();
    let escape = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Escape),
        modified_key: Key::Named(Named::Escape),
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::default(),
        repeat: false,
        text: None,
    });
    let answer = app.input.lock().handle(&escape, event::Status::Captured);
    if let Some(message) = answer {
        drop(app.update(message));
    }
}

fn ready_app() -> App {
    let mut app = App::with_fixed_panels();
    app.hermes.filing = Some(FilingModule::in_phase_with_locations(Phase::Ready));
    app.hermes.sorting = Some(Default::default());
    app
}

fn send(app: &mut App, message: ncrs_hermes_ui::Message) {
    drop(app.update(Message::from(message)));
}

fn open_source_dialog(app: &mut App) {
    send(
        app,
        ncrs_hermes_ui::Message::Sorting(SortingMessage::AddSource),
    );
    assert!(app.hermes.source_dialog.is_some());
}

#[tokio::test]
async fn one_escape_closes_the_source_dialog_over_the_panels() {
    let mut app = ready_app();
    open_source_dialog(&mut app);
    let active = app.panels.active;

    press_escape_in_a_field(&mut app);

    assert!(app.hermes.source_dialog.is_none());
    assert_eq!(app.shown_tab, ShownTab::Panels);
    assert_eq!(app.panels.active, active);
}

#[tokio::test]
async fn one_escape_closes_the_source_dialog_over_the_settings_and_keeps_the_page() {
    let mut app = ready_app().showing_setting(SettingsFeature::Hermes);
    open_source_dialog(&mut app);

    press_escape_in_a_field(&mut app);

    assert!(app.hermes.source_dialog.is_none());
    assert!(app.settings_shown(), "the settings closed with the dialog");
}

#[tokio::test]
async fn one_escape_closes_only_the_target_dialog_over_the_source_dialog() {
    let mut app = ready_app();
    open_source_dialog(&mut app);
    send(
        &mut app,
        ncrs_hermes_ui::Message::Targets(TargetsMessage::Add),
    );
    assert!(app.hermes.target_dialog.is_some());

    press_escape_in_a_field(&mut app);

    assert!(app.hermes.target_dialog.is_none());
    assert!(app.hermes.source_dialog.is_some());
}

#[test]
fn one_escape_closes_the_rule_dialog_over_the_settings_with_the_focus_in_the_rows() {
    let mut page = crate::rules_page::RulesPage::new();
    page.loaded(Default::default());
    page.begin_new_in(ncrs_index::TargetId::main());
    let mut app = App::with_rules(page);
    let focus = ncrs_settings::focus::Focus::in_rows(0);
    app.settings.page.as_mut().unwrap().focus = focus;

    press_escape_in_a_field(&mut app);

    assert!(!app.rules_for_test().unwrap().dialog_is_open());
    assert!(app.settings_shown(), "the settings closed with the dialog");
    assert_eq!(app.settings.page.as_ref().unwrap().focus, focus);
}
