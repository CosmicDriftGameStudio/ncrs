//! The mail boards as the whole app window shows them: "From the file to the mail and back",
//! "Learn", "Watch" and "After an action", at 1740×1130, German, Cosmic.

use super::support::acceptance_c::*;
use crate::app::*;
use ncrs_files::MenuMessage;

#[tokio::test]
async fn file_mail_board_panels_with_footers() {
    let app = file_mail_app();
    matches_board_snapshot(&app, "acceptance_c_file_mail_panels");
}

fn drive(app: &mut App, messages: impl IntoIterator<Item = Message>) {
    for message in messages {
        drop(app.update(message));
    }
}

#[tokio::test]
async fn file_mail_board_menu_on_mail_dazu_zeigen() {
    let mut app = file_mail_app();
    let down = || Message::Files(MenuMessage::ContextMenuMove(1));
    drive(
        &mut app,
        [
            Message::Files(MenuMessage::ContextMenuKey),
            down(),
            down(),
            down(),
            down(),
        ],
    );
    matches_board_snapshot(&app, "acceptance_c_file_mail_menu");
}

#[tokio::test]
async fn file_mail_board_menu_with_the_hermes_submenu() {
    let mut app = file_mail_app();
    app.hermes.pipeline = Some(a_running_pipeline());
    drop(app.update(Message::Files(MenuMessage::ContextMenuKey)));
    let menu = app.panels.context_menu.as_mut().unwrap();
    assert!(menu.select_submenu(crate::context_menu::SubmenuKind::Hermes));
    drop(app.update(Message::Files(MenuMessage::ContextMenuOpenSub)));
    assert!(app.panels.context_menu.as_ref().unwrap().submenu_is_open());
    matches_board_snapshot(&app, "acceptance_c_file_mail_menu_hermes");
}

#[tokio::test]
async fn file_mail_board_boxes_say_why_the_mail_cannot_be_shown() {
    for (state, mail_box) in the_six_boxes() {
        let mut app = file_mail_app();
        show_box_of_file_under_cursor(&mut app, mail_box);
        matches_board_snapshot(&app, &format!("acceptance_c_file_mail_box_{state}"));
    }
}

#[tokio::test]
async fn file_mail_board_mail_opens_as_a_tab_next_to_the_file() {
    use super::support::acceptance_a::{self as board, BoardClock};
    let mut board_source = board::all_inboxes_board();
    let filing = board_source
        .bodies
        .get_mut(&board::id(5))
        .and_then(|body| body.filing.as_mut());
    if let Some(waiting_body) = filing {
        waiting_body.rule = Some(ncrs_index::RuleId::unused_in(&[]));
    }
    let source = board_source.shared();
    let mut app = file_mail_app();
    app.wall_clock = std::sync::Arc::new(BoardClock);
    app.mail_source = Some(std::sync::Arc::clone(&source));
    drop(app.mail_from_file_looked_up(Some(ncrs_mail_view::MailRef {
        id: board::id(5),
        account: board::PRIVAT.to_owned(),
        folder: board::INBOX.to_owned(),
    })));
    drop(app.update_mail(ncrs_mail_view::run_job(
        source.as_ref(),
        ncrs_mail_view::Job::Boxes,
    )));
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), list)));
    drop(app.update_mail(ncrs_mail_view::run_job(
        source.as_ref(),
        ncrs_mail_view::Job::Body(board::id(5)),
    )));
    matches_board_snapshot(&app, "acceptance_c_file_mail_tab");
}
