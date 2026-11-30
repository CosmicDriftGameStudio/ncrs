use iced_test::futures::futures::StreamExt as _;
use iced_test::runtime::{task, Action};
use tempfile::TempDir;

use crate::app::*;

/// Delivers `message` and everything the tasks it starts report.
async fn settle(app: &mut App, message: Message) {
    let mut queue = vec![message];
    while let Some(next) = queue.pop() {
        let Some(mut stream) = task::into_stream(app.update(next)) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let Action::Output(reported) = action {
                if !matches!(reported, Message::NoticeExpired(_)) {
                    queue.push(reported);
                }
            }
        }
    }
}

async fn press(app: &mut App, key: Named) {
    let message = route_key(
        &app.prompt_key_state(),
        Key::Named(key),
        Modifiers::empty(),
    );
    settle(app, message.expect("the dialog takes the key")).await;
}

/// The first start: no config, no index, the module has looked for it.
async fn first_start(folder: &TempDir) -> App {
    let mut app = App::with_fixed_panels();
    let config_path = folder.path().join("config.toml");
    std::fs::write(&config_path, "").unwrap();
    app.config_path = Some(config_path);
    app.hermes.filing_config.first_run = true;
    app.hermes.filing = Some(FilingModule::in_phase_with_locations_at(
        Phase::AskEncryption {
            encrypted: true,
            busy: false,
            error: None,
        },
        folder.path().join("data").join("index.db"),
    ));
    settle(
        &mut app,
        Message::Filing(ncrs_filing::filing::FilingMessage::ChooseEncrypted(true)),
    )
    .await;
    app
}

#[tokio::test]
async fn the_first_start_opens_the_dialog_and_the_keys_choose_unencrypted() {
    let folder = TempDir::new().unwrap();
    let mut app = first_start(&folder).await;
    assert!(app.hermes.index_setup.is_some());
    assert!(app.dialog_is_open());

    press(&mut app, Named::ArrowRight).await;
    press(&mut app, Named::Enter).await;

    let module = app.hermes.filing.as_ref().unwrap();
    assert_eq!(module.index_encryption(), Some(false));
    assert!(matches!(module.phase(), Phase::Ready));
    assert!(app.hermes.index_setup.is_none());
    assert!(folder.path().join("data").join("index.db").exists());
    assert!(!app.hermes.filing_config.first_run);
}

#[tokio::test]
async fn escape_leaves_the_first_start_dialog_and_creates_nothing() {
    let folder = TempDir::new().unwrap();
    let mut app = first_start(&folder).await;

    press(&mut app, Named::Escape).await;

    assert!(app.hermes.index_setup.is_none());
    assert!(!folder.path().join("data").join("index.db").exists());
    assert!(app.hermes.filing_config.first_run);
}
