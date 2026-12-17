use crate::app::*;
use crate::fs::FileEntry;
use crate::messages::StoreMessage;
use iced::widget::text_editor;
use ncrs_store::{Entitlement, FullKind};
use std::ffi::OsString;

fn app_with_a_file(entitlement: Entitlement) -> App {
    let mut app = App::with_environment(Environment::isolated()).0;
    app.panels.left.path = PathBuf::from("/left");
    app.panels.right.path = PathBuf::from("/right");
    app.panels.left.entries = vec![FileEntry {
        name: OsString::from("a.txt"),
        path: PathBuf::from("/left/a.txt"),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: 1,
        modified: None,
        folder_size: None,
        details: Default::default(),
    }];
    app.store.set_entitlement(entitlement);
    app
}

fn refusal(app: &App, reason: Option<Msg>) -> String {
    ncrs_i18n::fill_template(
        app.lang.text(Msg::StoreLockedPress),
        &[("{reason}", reason.map_or("", |msg| app.lang.text(msg)))],
    )
    .trim_start()
    .to_owned()
}

#[tokio::test]
async fn an_expired_trial_holds_f5_back_and_the_notice_opens_the_page() {
    let mut app = app_with_a_file(Entitlement::Expired);

    drop(app.update(Message::Transfer(TransferKind::Copy)));

    assert!(app.ops.transfer_dialog.is_none(), "the dialog opened");
    let sentence = app
        .store
        .locked_dialog()
        .map(str::to_owned)
        .expect("the first refusal asks");
    assert!(
        sentence.starts_with("“a.txt” was not copied."),
        "{sentence}"
    );
    assert!(
        app.job_error.is_none(),
        "the dialog replaces the status line"
    );
    assert_eq!(app.dialog_focus, ncrs_settings::trial_ended::LATER_FOCUS);

    drop(app.update(Message::Store(StoreMessage::LockedLater)));
    assert!(app.store.locked_dialog().is_none());
    drop(app.update(Message::Transfer(TransferKind::Copy)));
    assert!(app.store.locked_dialog().is_none(), "once per session");
    assert_eq!(app.job_error.as_deref(), Some(refusal(&app, None).as_str()));
    assert_eq!(
        app.job_error_press,
        Some(Message::Store(StoreMessage::OpenPage))
    );

    drop(app.update(Message::Store(StoreMessage::OpenPage)));
    let state = app.settings.page.as_ref().unwrap();
    assert_eq!(
        settings_ui::shown_feature(&app.settings_view(state)),
        Some(crate::messages::SettingsFeature::FullVersion)
    );
}

#[tokio::test]
async fn a_trial_that_was_not_started_names_the_way_in() {
    let mut app = app_with_a_file(Entitlement::TrialNotStarted);

    drop(app.update(Message::Transfer(TransferKind::Move)));

    assert!(app.ops.transfer_dialog.is_none());
    assert_eq!(
        app.job_error.as_deref(),
        Some(refusal(&app, Some(Msg::StoreLockedNotStarted)).as_str())
    );
}

#[tokio::test]
async fn a_running_trial_and_a_purchase_let_f5_through() {
    for entitlement in [
        Entitlement::Trial { days_left: 3 },
        Entitlement::Full(FullKind::Purchased),
        Entitlement::Unrestricted,
    ] {
        let mut app = app_with_a_file(entitlement);

        drop(app.update(Message::Transfer(TransferKind::Copy)));

        assert!(app.job_error.is_none(), "{entitlement:?}");
        assert!(app.ops.transfer_dialog.is_some(), "{entitlement:?}");
    }
}

#[tokio::test]
async fn a_locked_app_still_browses_and_searches() {
    let mut app = app_with_a_file(Entitlement::Expired);

    drop(app.update(Message::OpenSearch));

    assert!(app.job_error.is_none());
}

fn typing() -> Message {
    Message::Notes(ncrs_notes::Message::Edited(text_editor::Action::Edit(
        text_editor::Edit::Insert('a'),
    )))
}

#[tokio::test]
async fn editing_a_note_waits_for_the_full_version_but_moving_the_cursor_does_not() {
    let mut locked = app_with_a_file(Entitlement::Expired);
    drop(locked.update(typing()));
    assert!(locked.store.locked_dialog().is_some());
    drop(locked.update(Message::Store(StoreMessage::LockedLater)));
    drop(locked.update(typing()));
    assert_eq!(
        locked.job_error.as_deref(),
        Some(refusal(&locked, None).as_str())
    );

    let mut moving = app_with_a_file(Entitlement::Expired);
    drop(moving.update(Message::Notes(ncrs_notes::Message::Edited(
        text_editor::Action::Move(text_editor::Motion::Left),
    ))));
    assert!(moving.job_error.is_none());

    let mut trial = app_with_a_file(Entitlement::Trial { days_left: 9 });
    drop(trial.update(typing()));
    assert!(trial.job_error.is_none());
}

#[tokio::test]
async fn running_a_hermes_plan_waits_for_the_full_version() {
    let run = || {
        Message::FilingView(ncrs_filing_view::Message::File(
            ncrs_intake::LocationTransfer::Move,
        ))
    };

    let mut locked = app_with_a_file(Entitlement::TrialNotStarted);
    drop(locked.update(run()));
    assert_eq!(
        locked.job_error.as_deref(),
        Some(refusal(&locked, Some(Msg::StoreLockedNotStarted)).as_str())
    );

    let mut trial = app_with_a_file(Entitlement::Trial { days_left: 9 });
    drop(trial.update(run()));
    assert!(trial.job_error.is_none());
}

#[tokio::test]
async fn answering_an_open_question_waits_for_the_full_version_but_deciding_in_a_plan_does_not() {
    let answer = || Message::FilingView(ncrs_filing_view::Message::QuestionConfirm);
    let with_session = |once: bool| {
        let mut app = app_with_a_file(Entitlement::Expired);
        app.filing_view.session = Some(ncrs_filing_view::Session::new(
            ncrs_intake::SortSource {
                path: PathBuf::from("/scans"),
                include: String::new(),
                exclude: String::new(),
                targets: Vec::new(),
                watch: !once,
                transfer: ncrs_intake::LocationTransfer::Copy,
                no_text: ncrs_intake::OnNoText::Ask,
                several: ncrs_intake::OnSeveralTargets::Ask,
                own_volume: None,
            },
            once,
        ));
        app
    };

    let mut watched = with_session(false);
    drop(watched.update(answer()));
    assert!(watched.store.locked_dialog().is_some());
    drop(watched.update(Message::Store(StoreMessage::LockedLater)));
    drop(watched.update(answer()));
    assert_eq!(
        watched.job_error.as_deref(),
        Some(refusal(&watched, None).as_str())
    );

    let mut plan = with_session(true);
    drop(plan.update(answer()));
    assert!(plan.job_error.is_none());
}

#[test]
fn the_status_bar_reminds_in_the_last_days_and_after_the_trial() {
    let hint = |entitlement| {
        App::with_fixed_panels()
            .with_entitlement(entitlement)
            .store_badge()
            .map(|badge| badge.text)
    };
    let lang = Language::default();
    assert_eq!(hint(Entitlement::Trial { days_left: 9 }), None);
    assert_eq!(hint(Entitlement::Full(FullKind::Purchased)), None);
    assert_eq!(
        hint(Entitlement::Trial { days_left: 2 }),
        Some(lang.text(Msg::StoreBadgeTrial).replace("{days}", "2"))
    );
    assert_eq!(
        hint(Entitlement::Expired),
        Some(lang.text(Msg::StoreBadgeExpired).to_owned())
    );
}

#[tokio::test]
async fn enter_in_the_trial_over_dialog_is_later_and_tab_then_enter_buys() {
    let mut app = app_with_a_file(Entitlement::Expired);
    drop(app.update(Message::Transfer(TransferKind::Copy)));
    assert_eq!(app.dialog_button_count(), 3);
    drop(app.activate_dialog_button());
    assert!(app.store.locked_dialog().is_none(), "Enter pressed Later");

    let mut expired_app = app_with_a_file(Entitlement::Expired);
    drop(expired_app.update(Message::Transfer(TransferKind::Move)));
    let sentence = expired_app
        .store
        .locked_dialog()
        .map(str::to_owned)
        .unwrap_or_default();
    assert!(
        sentence.starts_with("One file was not moved."),
        "{sentence}"
    );
    expired_app.dialog_focus = ncrs_settings::trial_ended::BUY_FOCUS;
    drop(expired_app.activate_dialog_button());
    assert!(
        expired_app.store.locked_dialog().is_none(),
        "Buy closes the dialog too"
    );
}

#[tokio::test]
async fn a_trial_that_was_not_started_gets_no_dialog() {
    let mut app = app_with_a_file(Entitlement::TrialNotStarted);
    drop(app.update(Message::Transfer(TransferKind::Copy)));
    assert!(app.store.locked_dialog().is_none());
}

#[tokio::test]
async fn an_expired_trial_holds_back_the_trash_restore_and_the_space_pane_trash() {
    let mut restoring = app_with_a_file(Entitlement::Expired);
    drop(restoring.update(Message::Ops(OpsMessage::Trash(TrashMessage::RestoreLast))));
    assert!(restoring.store.locked_dialog().is_some(), "RestoreLast");

    let mut restoring_rows = app_with_a_file(Entitlement::Expired);
    drop(restoring_rows.update(Message::Ops(OpsMessage::Trash(TrashMessage::Restore))));
    assert!(restoring_rows.store.locked_dialog().is_some(), "Restore");

    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let mut trashing = app_with_a_file(Entitlement::Expired);
    drop(
        trashing.run_space_action(ncrs_space_view::Action::TrashOwn {
            root: work.path().to_path_buf(),
            items: vec![ncrs_filing::execute::OwnTrashItem {
                path: file,
                size: 1,
                modified: None,
            }],
            empty_after: false,
        }),
    );
    assert!(trashing.store.locked_dialog().is_some(), "TrashOwn");

    let mut undoing = app_with_a_file(Entitlement::Expired);
    drop(undoing.undo_own_trash());
    assert!(undoing.store.locked_dialog().is_some(), "UndoTrash");

    let mut trial = app_with_a_file(Entitlement::Trial { days_left: 9 });
    drop(trial.update(Message::Ops(OpsMessage::Trash(TrashMessage::RestoreLast))));
    assert!(trial.store.locked_dialog().is_none());
}

fn app_with_a_store_that_is_asked() -> (App, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::with_environment(Environment::isolated()).0;
    app.store = crate::app::store::StoreState::in_folder(Some(folder.path()));
    app.store.set_entitlement(Entitlement::Expired);
    (app, folder)
}

#[tokio::test]
async fn an_answer_of_an_older_fetch_does_not_overwrite_the_newer_one() {
    let (mut app, _folder) = app_with_a_store_that_is_asked();
    drop(app.start_store());
    drop(app.start_store());
    drop(app.update_store(StoreMessage::Fetched(
        2,
        Entitlement::Full(FullKind::Purchased),
    )));
    drop(app.update_store(StoreMessage::Fetched(1, Entitlement::Expired)));
    assert_eq!(
        app.store_entitlement(),
        Entitlement::Full(FullKind::Purchased)
    );
}

#[tokio::test]
async fn a_restore_that_could_not_ask_the_store_says_so_and_keeps_the_state() {
    let (mut app, _folder) = app_with_a_store_that_is_asked();
    drop(app.start_store());
    drop(app.update_store(StoreMessage::Restored(Err("store: no network".to_owned()))));
    assert_eq!(app.store_entitlement(), Entitlement::Expired);
    let notice = app.notice.clone().unwrap_or_default();
    assert!(notice.contains("no network"), "{notice}");
    assert_ne!(notice, app.lang.text(Msg::StoreRestoreNothing));

    drop(app.update_store(StoreMessage::Fetched(
        1,
        Entitlement::Full(FullKind::Purchased),
    )));
    assert_eq!(
        app.store_entitlement(),
        Entitlement::Full(FullKind::Purchased),
        "the fetch under way is not discarded by the failed restore"
    );
}
