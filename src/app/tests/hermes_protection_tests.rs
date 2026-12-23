use iced_test::futures::futures::StreamExt as _;
use iced_test::runtime::{task, Action};
use ncrs_config::config::SourceSetting;
use ncrs_intake::{LocationMode, LocationTransfer, OnNoText, OnSeveralTargets, SortSource};
use tempfile::TempDir;

use crate::app::*;
use crate::config::FilingLocation;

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

fn location(path: &str, mode: LocationMode, is_target: bool) -> FilingLocation {
    FilingLocation {
        path: PathBuf::from(path),
        mode,
        images: false,
        is_target,
        transfer: Default::default(),
        continuous: false,
    }
}

#[derive(Debug)]
struct NoCredentialStore;

impl KeyStore for NoCredentialStore {
    fn load(&self) -> Result<Option<Vec<u8>>, ncrs_index::KeyStoreError> {
        Err(ncrs_index::KeyStoreError::Unavailable("none".to_owned()))
    }

    fn store_new(&self, _key: &[u8]) -> Result<(), ncrs_index::KeyStoreError> {
        Err(ncrs_index::KeyStoreError::Unavailable("none".to_owned()))
    }

    fn replace(&self, _key: &[u8]) -> Result<(), ncrs_index::KeyStoreError> {
        Err(ncrs_index::KeyStoreError::Unavailable("none".to_owned()))
    }

    fn delete(&self) -> Result<(), ncrs_index::KeyStoreError> {
        Ok(())
    }
}

/// Finds nothing, and cannot keep a new key.
#[derive(Debug)]
struct RefusingStore;

impl KeyStore for RefusingStore {
    fn load(&self) -> Result<Option<Vec<u8>>, ncrs_index::KeyStoreError> {
        Ok(None)
    }

    fn store_new(&self, _key: &[u8]) -> Result<(), ncrs_index::KeyStoreError> {
        Err(ncrs_index::KeyStoreError::Unavailable("locked".to_owned()))
    }

    fn replace(&self, _key: &[u8]) -> Result<(), ncrs_index::KeyStoreError> {
        Err(ncrs_index::KeyStoreError::Unavailable("locked".to_owned()))
    }

    fn delete(&self) -> Result<(), ncrs_index::KeyStoreError> {
        Ok(())
    }
}

fn index_in(dir: &TempDir) -> PathBuf {
    dir.path().join("data").join("index.db")
}

/// Hermes over a module that really opened the index at `db`.
fn app_over_index(db: &Path, store: Arc<dyn KeyStore + Send + Sync>) -> App {
    let (mut module, start) = FilingModule::start(
        &Filing {
            enabled: true,
            ..Filing::default()
        },
        Some(db.to_path_buf()),
        Arc::clone(&store),
    )
    .unwrap();
    if let Some(opening) = start {
        drop(module.update(opening.run()));
    }
    let mut app = App::with_fixed_panels();
    app.hermes.filing = Some(module);
    app.hermes.index_path = Some(db.to_path_buf());
    app.hermes.key_store = Some(ncrs_hermes_ui::KeyStoreHandle(store));
    app
}

fn plain_index(db: &Path) {
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    drop(ncrs_index::Index::create_plain(db).unwrap());
}

fn overview_message(message: HermesOverviewMessage) -> Message {
    Message::HermesOverview(message)
}

fn facts_of(app: &App) -> OverviewFacts {
    app.overview_facts()
}

#[test]
fn encrypting_is_offered_for_a_plain_index_with_a_credential_store_only() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    plain_index(&db);

    let with_store = app_over_index(&db, Arc::new(ncrs_index::InMemoryKeyStore::empty()));
    assert!(facts_of(&with_store).can_encrypt);

    let without_store = app_over_index(&db, Arc::new(NoCredentialStore));
    assert!(!facts_of(&without_store).can_encrypt);
    assert!(facts_of(&without_store).can_start_over);
}

#[tokio::test]
async fn encrypting_shows_the_recovery_key_on_a_card() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    plain_index(&db);
    let store = Arc::new(ncrs_index::InMemoryKeyStore::empty());
    let mut app = app_over_index(&db, Arc::clone(&store) as Arc<dyn KeyStore + Send + Sync>);

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::EncryptNow),
    )
    .await;

    let module = app.hermes.filing.as_ref().unwrap();
    assert!(matches!(module.phase(), Phase::ShowRecoveryKey { .. }));
    assert!(!ncrs_index::Index::file_is_plain(&db).unwrap());
    assert!(store.snapshot().is_some());
}

#[tokio::test]
async fn a_failed_encryption_keeps_the_plain_index_open_and_says_why() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    plain_index(&db);
    let mut app = app_over_index(&db, Arc::new(RefusingStore));

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::EncryptNow),
    )
    .await;

    let module = app.hermes.filing.as_ref().unwrap();
    assert_eq!(module.phase(), &Phase::Ready);
    assert!(module.protection_note().is_some());
    assert!(ncrs_index::Index::file_is_plain(&db).unwrap());
    assert!(facts_of(&app).protection_note.is_some());
    assert!(facts_of(&app).can_encrypt, "the user may try again");
}

fn encrypted_index_with_sidecars(db: &Path, store: &ncrs_index::InMemoryKeyStore) {
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    drop(ncrs_index::Index::create_encrypted(db, store).unwrap());
    std::fs::write(db.with_file_name("index.db.encrypting"), b"half").unwrap();
    std::fs::write(db.with_file_name("index.db.bak"), b"mine").unwrap();
}

#[tokio::test]
async fn starting_over_asks_first_and_cancelling_removes_nothing() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    let store = Arc::new(ncrs_index::InMemoryKeyStore::empty());
    encrypted_index_with_sidecars(&db, &store);
    let mut app = app_over_index(&db, Arc::clone(&store) as Arc<dyn KeyStore + Send + Sync>);

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::AskStartOver),
    )
    .await;
    assert!(app.start_over_dialog);
    assert_eq!(app.dialog_button_count(), 2);
    assert_eq!(
        app.dialog_focus,
        crate::ui::hermes_overview::START_OVER_CANCEL_FOCUS
    );
    settle(
        &mut app,
        overview_message(HermesOverviewMessage::CancelStartOver),
    )
    .await;

    assert!(!app.start_over_dialog);
    assert!(db.exists() && db.with_file_name("index.db.encrypting").exists());
    assert!(store.snapshot().is_some());

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::AskStartOver),
    )
    .await;
    drop(app.activate_dialog_button());
    assert!(
        !app.start_over_dialog,
        "Enter on the default button cancels"
    );
    assert!(db.exists());
}

#[test]
fn escape_cancels_the_question_before_anything_else() {
    let prompt = PromptKeyState {
        start_over_dialog: true,
        ..PromptKeyState::default()
    };
    assert_eq!(
        card_close_message(&prompt),
        Some(overview_message(HermesOverviewMessage::CancelStartOver))
    );
}

#[tokio::test]
async fn confirming_removes_the_index_files_and_the_key_and_starts_afresh() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    let store = Arc::new(ncrs_index::InMemoryKeyStore::empty());
    encrypted_index_with_sidecars(&db, &store);
    let mut app = app_over_index(&db, Arc::clone(&store) as Arc<dyn KeyStore + Send + Sync>);
    // Absolute on every system: the config refuses a location that is not, and "/home/…" has no drive on Windows.
    let inbox = dir.path().join("inbox").display().to_string();
    let target = dir.path().join("target").display().to_string();
    let config_path = dir.path().join("config.toml");
    std::fs::write(
        &config_path,
        format!(
            "[modules.filing]\nenabled = true\n\n\
             [[modules.filing.locations]]\npath = '{inbox}'\nmode = \"inbox\"\n\n\
             [[modules.filing.locations]]\npath = '{target}'\nmode = \"archive\"\ntarget = true\n"
        ),
    )
    .unwrap();
    app.config_path = Some(config_path);
    app.hermes.filing_config = Filing {
        enabled: true,
        locations: vec![
            location(&inbox, LocationMode::Inbox, false),
            location(&target, LocationMode::Archive, true),
        ],
        ..Filing::default()
    };

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::AskStartOver),
    )
    .await;
    settle(
        &mut app,
        overview_message(HermesOverviewMessage::ConfirmStartOver),
    )
    .await;

    assert!(!app.start_over_dialog);
    assert!(
        app.hermes.index_setup.is_some(),
        "the new index waits for the choice in the setup dialog"
    );
    let enter = route_key(
        &app.prompt_key_state(),
        Key::Named(Named::Enter),
        Modifiers::empty(),
    );
    settle(&mut app, enter.expect("the setup dialog takes Enter")).await;
    assert!(!db.with_file_name("index.db.encrypting").exists());
    assert!(db.with_file_name("index.db.bak").exists());
    let module = app.hermes.filing.as_ref().unwrap();
    assert!(
        matches!(module.phase(), Phase::ShowRecoveryKey { .. }),
        "phase {:?}, setup {:?}, creation error {:?}",
        module.phase(),
        app.hermes.index_setup,
        module.index_creation_error()
    );
    assert!(store.snapshot().is_some(), "a new key was kept");
    assert_eq!(
        app.hermes.filing_config.locations.len(),
        2,
        "the config locations stay"
    );
}

#[tokio::test]
async fn confirming_without_the_question_does_nothing() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    plain_index(&db);
    let mut app = app_over_index(&db, Arc::new(ncrs_index::InMemoryKeyStore::empty()));

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::ConfirmStartOver),
    )
    .await;

    assert!(db.exists());
    assert_eq!(app.hermes.filing.as_ref().unwrap().phase(), &Phase::Ready);
}

#[tokio::test]
async fn a_dismissed_key_card_shows_as_a_missing_key() {
    let dir = TempDir::new().unwrap();
    let db = index_in(&dir);
    encrypted_index_with_sidecars(&db, &ncrs_index::InMemoryKeyStore::empty());
    let mut app = app_over_index(&db, Arc::new(ncrs_index::InMemoryKeyStore::empty()));
    drop(app.update(Message::Filing(FilingMessage::Dismiss)));

    let facts = facts_of(&app);
    assert_eq!(facts.module, ModuleState::KeyMissing);
    assert_eq!(facts.protection, Protection::Encrypted);
    assert!(facts.can_start_over);

    settle(
        &mut app,
        overview_message(HermesOverviewMessage::EnterRecoveryKey),
    )
    .await;
    assert!(matches!(
        app.hermes.filing.as_ref().unwrap().phase(),
        Phase::AskRecoveryKey { .. }
    ));
}

async fn settle_task(app: &mut App, first: Task<Message>) {
    let mut queue = vec![first];
    while let Some(next) = queue.pop() {
        let Some(mut stream) = task::into_stream(next) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let Action::Output(reported) = action {
                if !matches!(reported, Message::NoticeExpired(_)) {
                    queue.push(app.update(reported));
                }
            }
        }
    }
}

fn environment_in(dir: &TempDir, store: Arc<dyn KeyStore + Send + Sync>) -> Environment {
    Environment {
        config_path: Some(dir.path().join("config.toml")),
        index_path: Some(index_in(dir)),
        key_store: store,
        ..Environment::isolated()
    }
}

async fn started_in(environment: Environment) -> App {
    let (mut app, start) = App::restored(environment, SessionState::default());
    app.delays = Delays::NONE;
    settle_task(&mut app, start).await;
    app
}

fn config_in(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join("config.toml")).unwrap_or_default()
}

fn phase_of(app: &App) -> &Phase {
    app.hermes.filing.as_ref().unwrap().phase()
}

#[tokio::test]
async fn launching_with_a_silent_config_writes_nothing_and_only_offers_the_setup() {
    let dir = TempDir::new().unwrap();
    let store = Arc::new(ncrs_index::InMemoryKeyStore::empty());
    let app = started_in(environment_in(
        &dir,
        Arc::clone(&store) as Arc<dyn KeyStore + Send + Sync>,
    ))
    .await;

    assert!(config_in(&dir).is_empty(), "{}", config_in(&dir));
    assert!(app
        .hermes
        .filing
        .as_ref()
        .is_some_and(|module| module.asks_encryption()));
    assert!(app.hermes.index_setup.is_some());
    assert!(!index_in(&dir).exists());
    assert!(store.snapshot().is_none());
}

#[tokio::test]
async fn a_restart_keeps_a_plain_index_plain() {
    let dir = TempDir::new().unwrap();
    plain_index(&index_in(&dir));
    std::fs::write(
        dir.path().join("config.toml"),
        "[modules.filing]\nenabled = true\n",
    )
    .unwrap();
    let app = started_in(environment_in(
        &dir,
        Arc::new(ncrs_index::InMemoryKeyStore::empty()),
    ))
    .await;

    assert_eq!(phase_of(&app), &Phase::Ready);
    assert!(ncrs_index::Index::file_is_plain(&index_in(&dir)).unwrap());
    assert_eq!(facts_of(&app).protection, Protection::Plain);
}

#[tokio::test]
async fn an_index_whose_key_is_missing_asks_for_it_by_itself() {
    let dir = TempDir::new().unwrap();
    encrypted_index_with_sidecars(&index_in(&dir), &ncrs_index::InMemoryKeyStore::empty());
    std::fs::write(
        dir.path().join("config.toml"),
        "[modules.filing]\nenabled = true\n",
    )
    .unwrap();
    let app = started_in(environment_in(
        &dir,
        Arc::new(ncrs_index::InMemoryKeyStore::empty()),
    ))
    .await;

    assert!(matches!(phase_of(&app), Phase::AskRecoveryKey { .. }));
    assert!(app.hermes.filing.as_ref().unwrap().has_card());
}

fn found_in(location_dir: &str, count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|n| PathBuf::from(location_dir).join(format!("scan{n}.pdf")))
        .collect()
}

fn app_with_a_watched_source() -> App {
    let mut app = App::with_fixed_panels();
    app.hermes.filing_config.sources = vec![SourceSetting {
        source: SortSource {
            path: PathBuf::from("/home/test/Scans"),
            include: String::new(),
            exclude: String::new(),
            targets: Vec::new(),
            watch: true,
            transfer: LocationTransfer::Move,
            no_text: OnNoText::Ask,
            several: OnSeveralTargets::Ask,
            own_volume: Some(false),
        },
        paused: None,
    }];
    app
}

#[tokio::test]
async fn several_files_in_a_watched_source_ask_before_they_are_processed_again() {
    let mut app = app_with_a_watched_source();
    let found = found_in("/home/test/Scans", 3);

    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::ProcessAgainFound(Ok(found.clone()))),
    )
    .await;

    assert_eq!(app.confirm_again_for_test(), Some(&found));
    assert!(app.notice_for_test().is_none(), "nothing is queued yet");
}

#[tokio::test]
async fn cancelling_the_question_queues_nothing() {
    let mut app = app_with_a_watched_source();
    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::ProcessAgainFound(Ok(found_in(
            "/home/test/Scans",
            3,
        )))),
    )
    .await;

    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::CancelProcessAgain),
    )
    .await;

    assert!(app.confirm_again_for_test().is_none());
    assert!(app.notice_for_test().is_none());
}

#[tokio::test]
async fn confirming_the_question_queues_the_files() {
    let mut app = app_with_a_watched_source();
    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::ProcessAgainFound(Ok(found_in(
            "/home/test/Scans",
            3,
        )))),
    )
    .await;

    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::ConfirmProcessAgain),
    )
    .await;

    assert!(app.confirm_again_for_test().is_none());
    // No pipeline runs in this app: the queueing was tried and said so.
    assert!(app.notice_for_test().is_some());
}

#[tokio::test]
async fn a_question_that_arrives_while_one_is_open_waits_behind_it() {
    let mut app = app_with_a_watched_source();
    let again = found_in("/home/test/Scans", 3);
    let textless = found_in("/home/test/Scans", 201);
    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::ProcessAgainFound(Ok(again.clone()))),
    )
    .await;

    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::TextlessFound(Ok(textless.clone()))),
    )
    .await;

    assert_eq!(app.confirm_again_for_test(), Some(&again));
    assert_eq!(
        app.confirm_again_kind_for_test(),
        Some(ncrs_hermes_ui::ConfirmAgainKind::ProcessAgain)
    );

    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::ConfirmProcessAgain),
    )
    .await;

    // No pipeline runs: only the "process again" path tells so, the reading path stays silent.
    assert!(app.notice_for_test().is_some());
    assert_eq!(app.confirm_again_for_test(), Some(&textless));
    assert_eq!(
        app.confirm_again_kind_for_test(),
        Some(ncrs_hermes_ui::ConfirmAgainKind::ReadTextless)
    );

    settle(
        &mut app,
        Message::HermesFile(HermesFileMessage::CancelProcessAgain),
    )
    .await;

    assert!(app.confirm_again_for_test().is_none());
}

#[tokio::test]
async fn one_file_or_files_outside_watched_sources_are_processed_without_a_question() {
    let mut app = app_with_a_watched_source();
    for found in [
        found_in("/home/test/Scans", 1),
        found_in("/home/test/Archive", 3),
    ] {
        settle(
            &mut app,
            Message::HermesFile(HermesFileMessage::ProcessAgainFound(Ok(found))),
        )
        .await;
        assert!(app.confirm_again_for_test().is_none());
    }
}
