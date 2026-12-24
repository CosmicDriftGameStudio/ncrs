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

#[test]
fn one_escape_in_its_field_closes_the_go_to_path_prompt() {
    let mut app = App::with_fixed_panels();
    let parent = std::path::PathBuf::from("/tmp");
    app.ops.prompt = Some(ncrs_ops::prompt::Prompt::go_to_path(parent).on_side(PanelSide::Left));

    press_escape_in_a_field(&mut app);

    assert!(app.ops.prompt.is_none());
}

#[test]
fn one_escape_in_its_field_closes_the_connect_dialog() {
    let server = ServerId::new("marc", "example.org", 22);
    let dialog = ncrs_remote::dialog::ConnectDialog::for_server(1, &server, None);
    let mut app = App::with_connect_dialog(dialog);

    press_escape_in_a_field(&mut app);

    assert!(app.remote_ui.dialog.is_none());
}

#[tokio::test]
async fn an_open_report_keeps_the_keys_and_one_escape_closes_it() {
    let mut app = App::with_saved_queries(crate::saved_queries::fixtures::loaded_list());
    drop(app.update(Message::SavedQueries(SavedQueriesMessage::Edit(0))));
    app.publish_key_state();
    let shortcut_list = crate::app::keys::route_key(
        &app.prompt_key_state(),
        Key::Character("k".into()),
        Modifiers::COMMAND,
    );

    assert!(app.dialog_is_open());
    assert_eq!(shortcut_list, None);

    press_escape_in_a_field(&mut app);

    assert!(!app.hermes.saved_queries.as_ref().unwrap().edit_is_open());
    assert!(app.settings_shown(), "the settings closed with the dialog");
}

#[tokio::test]
async fn one_escape_closes_an_empty_new_report_and_keeps_a_named_one() {
    let mut app = App::with_saved_queries(crate::saved_queries::fixtures::loaded_list());
    drop(app.update(Message::SavedQueries(SavedQueriesMessage::New)));
    assert!(app.dialog_is_open());

    press_escape_in_a_field(&mut app);

    assert!(!app.hermes.saved_queries.as_ref().unwrap().edit_is_open());
    assert!(app.settings_shown(), "the settings closed with the dialog");

    drop(app.update(Message::SavedQueries(SavedQueriesMessage::New)));
    if let Some(list) = app.hermes.saved_queries.as_mut() {
        list.set_name("Invoices".to_owned());
    }
    press_escape_in_a_field(&mut app);

    assert!(app.hermes.saved_queries.as_ref().unwrap().edit_is_open());
}

#[tokio::test]
async fn quitting_reaches_past_the_dialog_of_a_report() {
    for asked in [
        SavedQueriesMessage::Edit(0),
        SavedQueriesMessage::AskDelete(0),
    ] {
        let mut app = App::with_saved_queries(crate::saved_queries::fixtures::loaded_list());
        drop(app.update(Message::SavedQueries(asked)));

        assert_eq!(
            crate::app::keys::route_key(
                &app.prompt_key_state(),
                Key::Named(Named::F10),
                Modifiers::empty(),
            ),
            Some(Message::Quit)
        );
    }
}

#[tokio::test]
async fn the_question_before_a_report_is_deleted_starts_on_cancel() {
    let asked = || {
        let mut app = App::with_saved_queries(crate::saved_queries::fixtures::loaded_list());
        drop(app.update(Message::SavedQueries(SavedQueriesMessage::AskDelete(0))));
        let report_dialog = app.hermes.saved_queries.as_ref().unwrap().dialog();
        assert_eq!(report_dialog, Some(&crate::saved_queries::Dialog::Delete));
        app
    };
    let press = |app: &mut App, key, modifiers| {
        let message =
            crate::app::keys::route_key(&app.prompt_key_state(), Key::Named(key), modifiers);
        if let Some(sent) = message {
            drop(app.update(sent));
        }
    };
    // The app of the test has no index, so a delete that starts leaves its refusal behind.
    let deletes = |app: &App| {
        let reports = app.hermes.saved_queries.as_ref().unwrap();
        reports.busy || reports.shown.problem.is_some()
    };
    assert!(!deletes(&asked()));

    for (key, modifiers) in [
        (Named::Enter, Modifiers::empty()),
        (Named::Enter, Modifiers::COMMAND),
        (Named::Space, Modifiers::empty()),
        (Named::Escape, Modifiers::empty()),
    ] {
        let mut app = asked();
        press(&mut app, key, modifiers);
        assert!(!deletes(&app), "{key:?} {modifiers:?}");
        assert!(app.settings_shown(), "{key:?} {modifiers:?}");
    }

    let mut app = asked();
    press(&mut app, Named::Tab, Modifiers::empty());
    press(&mut app, Named::Enter, Modifiers::empty());
    assert!(deletes(&app), "the other button deletes");
}
