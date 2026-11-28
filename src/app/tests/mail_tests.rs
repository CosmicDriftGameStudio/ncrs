//! The Mail tab in the app: its key, what the app does when nothing can be read, and the
//! accounts that change under an open tab.

use crate::app::*;
use iced::{event, keyboard, Event};

fn command_alt() -> Modifiers {
    Modifiers::COMMAND | Modifiers::ALT
}

#[tokio::test]
async fn the_key_of_the_tab_asks_to_open_it() {
    let app = App::with_fixed_panels();
    let pressed = route_key(
        &app.prompt_key_state(),
        Key::Character("m".into()),
        command_alt(),
    );
    assert_eq!(pressed, Some(Message::OpenMail));
}

#[tokio::test]
async fn without_an_index_the_tab_stays_closed_and_says_why() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenMail));
    assert!(app.mail.is_none());
    assert_eq!(app.shown_tab, ShownTab::Panels);
    assert!(app.job_error.is_some());
}

#[tokio::test]
async fn a_file_without_an_index_has_no_mail_and_the_status_says_so() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::ShowMailOfFile(PathBuf::from("/tmp/invoice.pdf"))));
    assert!(app.mail.is_none());
    assert!(app.notice.is_some());
}

#[tokio::test]
async fn new_accounts_replace_the_old_ones_and_open_nothing() {
    let mut app = App::with_fixed_panels();
    drop(app.replace_mail_accounts(Vec::new()));
    assert!(app.mail_accounts.is_empty());
    assert!(app.mail.is_none());
}

#[tokio::test]
async fn a_tap_of_option_alone_opens_the_menu_of_the_mail_row() {
    let mut app = App::with_fixed_panels();
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Mail;
    app.publish_key_state();
    let held = |held: Modifiers| Event::Keyboard(keyboard::Event::ModifiersChanged(held));
    assert_eq!(
        app.input
            .lock()
            .handle(&held(Modifiers::ALT), event::Status::Ignored),
        None
    );
    let tapped = app
        .input
        .lock()
        .handle(&held(Modifiers::empty()), event::Status::Ignored);
    assert_eq!(
        tapped,
        Some(Message::Mail(ncrs_mail_view::Message::OpenMenuKey))
    );
}

#[tokio::test]
async fn the_key_for_sending_files_by_mail_asks_for_the_form() {
    let app = App::with_fixed_panels();
    let pressed = route_key(
        &app.prompt_key_state(),
        Key::Character("e".into()),
        Modifiers::COMMAND | Modifiers::ALT,
    );
    assert_eq!(pressed, Some(Message::SendByMail));
}

#[tokio::test]
async fn sending_files_by_mail_without_an_index_leaves_the_tab_closed() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::SendByMail));
    assert!(app.mail.is_none());
}

fn app_with_mail_tab() -> App {
    let mut app = App::with_fixed_panels();
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Mail;
    app.publish_key_state();
    app
}

#[tokio::test]
async fn the_mail_tab_keeps_its_function_keys_from_the_panel_commands() {
    let app = app_with_mail_tab();
    for (key, modifiers) in [
        (Key::Named(Named::F1), Modifiers::ALT),
        (Key::Named(Named::F3), Modifiers::empty()),
        (Key::Named(Named::F5), Modifiers::empty()),
        (Key::Named(Named::F6), Modifiers::empty()),
        (Key::Named(Named::F8), Modifiers::empty()),
    ] {
        let pressed = route_key(&app.prompt_key_state(), key.clone(), modifiers);
        assert!(
            matches!(pressed, Some(Message::Mail(_))),
            "{key:?} {modifiers:?}: {pressed:?}"
        );
    }
    let availability = app.menu_state().availability;
    assert!(!availability.enables(KeyAction::DriveMenuLeft));
    assert!(!availability.enables(KeyAction::Copy));
    assert!(!availability.enables(KeyAction::Move));
    assert!(!availability.enables(KeyAction::Delete));
    assert!(availability.enables(KeyAction::Quit));
}
