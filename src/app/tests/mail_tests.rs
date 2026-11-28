//! The Mail tab in the app: its key, what the app does when nothing can be read, and the
//! accounts that change under an open tab.

use crate::app::*;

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
