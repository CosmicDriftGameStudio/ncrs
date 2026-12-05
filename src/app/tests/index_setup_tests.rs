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
    let message = route_key(&app.prompt_key_state(), Key::Named(key), Modifiers::empty());
    settle(app, message.expect("the dialog takes the key")).await;
}

/// The first start as main.rs makes it: an empty data folder with no config
/// and a key file beside the index, and everything the start tasks report.
async fn first_start(folder: &TempDir) -> App {
    let data = folder.path().join("data");
    let environment = Environment {
        config_path: Some(folder.path().join("config.toml")),
        index_path: Some(data.join("index.db")),
        key_store: Arc::new(ncrs_index::FileKeyStore::new(
            folder.path().join("index.key"),
        )),
        ..Environment::isolated()
    };
    let (mut app, start) = App::with_environment(environment);
    let mut stream = task::into_stream(start).expect("the start has tasks");
    let mut reported = Vec::new();
    while let Some(action) = stream.next().await {
        if let Action::Output(message) = action {
            reported.push(message);
        }
    }
    for message in reported {
        settle(&mut app, message).await;
    }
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

/// A start whose config switches Hermes off, with or without an index file
/// made before: what a user has who turned it off.
async fn switched_off_start(folder: &TempDir) -> App {
    std::fs::write(
        folder.path().join("config.toml"),
        "[hermes]\nenabled = false\n",
    )
    .unwrap();
    first_start(folder).await
}

fn index_file(folder: &TempDir) -> std::path::PathBuf {
    folder.path().join("data").join("index.db")
}

/// The page the entry point is on: mail is only there with a source, and its
/// empty-index notice carries the button; the search view must be open.
fn open_the_page_of(app: &mut App, name: &str) {
    if name == "search" {
        drop(app.open_search());
    }
    if name == "mail tab" {
        app.mail_source = Some(super::support::mail_source::one_mail_source());
        app.mail = Some(ncrs_mail_view::State::new(
            ncrs_mail_view::Scope::AllInboxes,
            ncrs_mail_view::Mode::List,
        ));
    }
}

fn entry_points() -> [(&'static str, Message); 3] {
    [
        (
            "mail tab",
            Message::Mail(ncrs_mail_view::Message::StartHermes),
        ),
        ("search", Message::Search(SearchMessage::SetUpIndex)),
        (
            "settings",
            Message::Settings(SettingsMessage::OpenIndexSetup),
        ),
    ]
}

#[tokio::test]
async fn every_entry_point_opens_the_dialog_when_hermes_is_off_and_no_index_exists() {
    for (name, message) in entry_points() {
        let folder = TempDir::new().unwrap();
        let mut app = switched_off_start(&folder).await;
        assert!(app.hermes.filing.is_none(), "{name}: the module is off");
        assert!(app.hermes.index_setup.is_none(), "{name}");

        open_the_page_of(&mut app, name);
        settle(&mut app, message).await;
        assert!(app.hermes.index_setup.is_some(), "{name}: the dialog opens");

        press(&mut app, Named::ArrowRight).await;
        press(&mut app, Named::Enter).await;

        assert!(app.hermes.index_setup.is_none(), "{name}");
        let module = app
            .hermes
            .filing
            .as_ref()
            .expect("the choice switches Hermes on");
        assert_eq!(module.index_encryption(), Some(false), "{name}");
        assert!(matches!(module.phase(), Phase::Ready), "{name}");
        assert!(index_file(&folder).exists(), "{name}: the index is made");
    }
}

#[tokio::test]
async fn an_existing_plain_index_is_switched_on_again_and_not_offered_a_new_choice() {
    for (name, message) in entry_points() {
        let folder = TempDir::new().unwrap();
        let mut first = first_start(&folder).await;
        press(&mut first, Named::ArrowRight).await;
        press(&mut first, Named::Enter).await;
        let made = std::fs::read(index_file(&folder)).unwrap();
        drop(first);

        let mut app = switched_off_start(&folder).await;
        assert!(app.hermes.filing.is_none(), "{name}");
        open_the_page_of(&mut app, name);
        settle(&mut app, message).await;

        assert!(
            app.hermes.index_setup.is_none(),
            "{name}: no choice is offered"
        );
        let module = app.hermes.filing.as_ref().expect("Hermes is on again");
        assert_eq!(
            module.index_encryption(),
            Some(false),
            "{name}: still plain"
        );
        assert!(matches!(module.phase(), Phase::Ready), "{name}");
        assert!(app.hermes.filing_config.enabled, "{name}");
        assert!(
            std::fs::read(index_file(&folder))
                .unwrap()
                .starts_with(&made[..16]),
            "{name}"
        );
    }
}
