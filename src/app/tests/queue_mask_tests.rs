use crate::app::*;
use ncrs_ops::source_identity::QueuedIdentities;
use ncrs_ops::{QueueMessage, Waiting};

/// A copy that runs and two archives that wait behind it.
fn app_with_waiting_jobs() -> App {
    let mut app = App::with_environment(Environment::isolated()).0;
    app.panels.left.path = PathBuf::from("/left");
    app.panels.right.path = PathBuf::from("/right");
    app.panels.left.entries = vec![crate::fs::FileEntry {
        name: "film.mkv".into(),
        path: PathBuf::from("/left/film.mkv"),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: 1,
        modified: None,
        folder_size: None,
        details: Default::default(),
    }];
    let _started = app.start_transfer(TransferKind::Copy);
    for name in ["/left/a.zip", "/left/b.zip"] {
        app.ops.waiting.push_back(Waiting::Extract {
            archives: vec![PathBuf::from(name)],
            side: PanelSide::Left,
            identities: QueuedIdentities::known(Vec::new()),
        });
    }
    app.ops.transfer_mask_visible = false;
    app
}

fn press(app: &mut App, key: Key, modifiers: Modifiers) {
    let Some(message) = route_key(&app.prompt_key_state(), key.clone(), modifiers) else {
        panic!("{key:?} did nothing");
    };
    let _task = app.update(message);
}

fn press_queue_key(app: &mut App) {
    press(
        app,
        Key::Character("j".into()),
        Modifiers::COMMAND | Modifiers::ALT,
    );
}

#[tokio::test]
async fn escape_closes_the_queue_and_leaves_the_running_job_alone() {
    let mut app = app_with_waiting_jobs();
    press_queue_key(&mut app);
    assert_eq!(app.prompt_key_state().top_modal(), Some(Modal::Queue));

    press(&mut app, Key::Named(Named::Escape), Modifiers::default());

    assert!(app.ops.queue_mask.is_none());
    assert!(app.jobs.is_busy(), "Escape stopped the copy");
    assert_eq!(app.ops.waiting.len(), 2);
}

#[tokio::test]
async fn the_key_that_opens_the_queue_closes_it_again() {
    let mut app = app_with_waiting_jobs();
    press_queue_key(&mut app);
    press_queue_key(&mut app);
    assert!(app.ops.queue_mask.is_none());
}

#[tokio::test]
async fn backspace_takes_out_the_waiting_job_and_then_stops_the_running_one() {
    let mut app = app_with_waiting_jobs();
    press_queue_key(&mut app);
    press(&mut app, Key::Named(Named::End), Modifiers::default());
    press(&mut app, Key::Named(Named::Backspace), Modifiers::default());
    assert!(matches!(
        app.ops.waiting.make_contiguous(),
        [Waiting::Extract { archives, .. }] if archives == &[PathBuf::from("/left/a.zip")]
    ));
    assert!(app.ops.transfer.is_some());

    press(&mut app, Key::Named(Named::Home), Modifiers::default());
    press(&mut app, Key::Named(Named::Delete), Modifiers::default());
    assert!(app.ops.transfer.is_none(), "the copy was stopped");
    assert!(
        app.ops.queue_is_paused() && app.ops.archive_write.is_none(),
        "the waiting job stays until the user continues"
    );
    assert_eq!(app.ops.waiting.len(), 1);

    press(&mut app, Key::Character("c".into()), Modifiers::default());
    assert!(!app.ops.queue_is_paused());
    assert!(
        app.ops.waiting.is_empty() && app.ops.starting.is_some(),
        "Continue let the next job be checked for its start"
    );
}

#[tokio::test]
async fn the_job_line_opens_the_queue_only_while_jobs_wait() {
    let mut app = app_with_waiting_jobs();
    assert_eq!(
        app.job_press(),
        Some(Message::Ops(OpsMessage::Queue(QueueMessage::Open)))
    );
    app.ops.waiting.clear();
    assert_eq!(
        app.job_press(),
        Some(Message::Ops(OpsMessage::TransferDialog(
            TransferDialogMessage::ShowProgress
        )))
    );
}
