//! What the Platz tab could not do is said in its own status bar.

use crate::app::*;
use ncrs_ui_kit::page::keys::{PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

fn tab_says(app: &App, text: &str) -> bool {
    iced_test::Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(1740.0, 1130.0),
        app.space_area(),
    )
    .find(text)
    .is_ok()
}

#[tokio::test]
async fn every_refusal_without_a_license_is_said_in_the_tab() {
    let mut app = App::with_fixed_panels();
    app.store.set_entitlement(ncrs_store::Entitlement::Expired);
    drop(app.update(Message::OpenSpace));

    // The first refusal of a session is the dialog, every later one only a line.
    drop(app.run_space_action(ncrs_space_view::Action::RefusedLocked));
    drop(app.run_space_action(ncrs_space_view::Action::RefusedLocked));
    let said = app.job_error.clone().unwrap();
    assert!(tab_says(&app, &said), "{said}");
}

#[tokio::test]
async fn what_could_not_be_trashed_or_put_back_is_said_in_the_tab() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));

    drop(app.space_trashed(
        app.last_own_delete,
        Vec::new(),
        Some((2, "busy".to_owned())),
        None,
        None,
        false,
    ));
    let trashing = app.job_error.clone().unwrap();
    assert!(tab_says(&app, &trashing), "{trashing}");

    drop(app.space_undone(
        app.last_own_delete,
        crate::messages::SpaceUndo {
            undone: 1,
            left: 3,
            ..Default::default()
        },
    ));
    let undoing = app.job_error.clone().unwrap();
    assert!(tab_says(&app, &undoing), "{undoing}");
}

#[tokio::test]
async fn an_old_failure_leaves_the_tab_with_the_next_step_of_the_cursor() {
    let mut app = App::with_fixed_panels();
    app.set_status_error("the copy failed");
    drop(app.update(Message::OpenSpace));
    assert!(!tab_says(&app, "the copy failed"));

    app.set_status_error("the trash is busy");
    let progress = ncrs_space_view::Message::Done(ncrs_space_view::Done::ScanProgress {
        run: 0,
        progress: Default::default(),
    });
    drop(app.update(Message::Space(progress)));
    assert!(tab_says(&app, "the trash is busy"));
    let down = PageMessage::Key(PageKey::Move(Step::Down));
    drop(app.update(Message::Space(ncrs_space_view::Message::Page(down))));
    assert!(!tab_says(&app, "the trash is busy"));
}
