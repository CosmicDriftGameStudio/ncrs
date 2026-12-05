use std::sync::atomic::{AtomicUsize, Ordering};

use crate::app::*;

static DOWNLOADS: AtomicUsize = AtomicUsize::new(0);

fn counting_download(_: &DownloadJob) -> Result<(), AiDownloadError> {
    DOWNLOADS.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

fn quiet_download(_: &DownloadJob) -> Result<(), AiDownloadError> {
    Ok(())
}

fn send(app: &mut App, message: AiModelMessage) {
    drop(app.update(Message::AiModel(message)));
}

fn app_with_data_folder() -> App {
    let mut app = App::with_fixed_panels();
    app.hermes.index_path = Some(PathBuf::from("/example/data/index.db"));
    app.download_ai_model = quiet_download;
    app
}

#[test]
fn the_palette_entry_opens_the_card_and_nothing_is_downloaded() {
    let before = DOWNLOADS.load(Ordering::SeqCst);
    let mut app = app_with_data_folder();
    app.download_ai_model = counting_download;
    drop(app.update(Message::CommandPalette(CommandPaletteMessage::Toggle)));
    drop(app.update(Message::CommandPalette(
        CommandPaletteMessage::QueryChanged("Download AI model".to_owned()),
    )));
    drop(app.update(Message::CommandPalette(CommandPaletteMessage::Run)));

    let card = app.ai_model_for_test().unwrap();
    assert_eq!(
        card.target(),
        Some(Path::new("/example/data/ai-models")),
        "the folder next to the index"
    );
    assert!(!card.is_downloading());
    assert!(app.blocking_overlay_is_open());
    assert_eq!(DOWNLOADS.load(Ordering::SeqCst), before);
}

#[test]
fn escape_closes_the_card_and_enter_presses_cancel() {
    let mut app = app_with_data_folder();
    send(&mut app, AiModelMessage::Open);
    let route = |current: &App, key: Named| {
        route_key(
            &current.prompt_key_state(),
            Key::Named(key),
            Modifiers::default(),
        )
    };
    assert_eq!(
        route(&app, Named::Escape),
        Some(Message::AiModel(AiModelMessage::Close))
    );
    drop(app.update(Message::DialogActivate));
    assert!(app.ai_model_for_test().is_none());
}

#[tokio::test]
async fn the_download_button_starts_one_download_and_closing_waits() {
    let mut app = app_with_data_folder();
    send(&mut app, AiModelMessage::Open);
    send(&mut app, AiModelMessage::Download);
    assert!(app.ai_model_for_test().unwrap().is_downloading());
    send(&mut app, AiModelMessage::Close);
    assert!(app.ai_model_for_test().is_some());
}

#[tokio::test]
async fn a_finished_download_keeps_the_card_and_says_what_happened() {
    let mut app = app_with_data_folder();
    app.hermes.filing_config.ai = crate::config::AiSetting::Off;
    app.hermes.filing_config.enabled = false;
    app.hermes.filing_config.first_run = false;
    send(&mut app, AiModelMessage::Open);
    send(&mut app, AiModelMessage::Download);
    let generation = app.settings.ai_model_generation;
    send(
        &mut app,
        AiModelMessage::Downloaded {
            generation,
            result: Ok(()),
        },
    );
    let card = app.ai_model_for_test().unwrap();
    assert!(card.is_finished(), "the card stays and says what happened");
    assert_eq!(
        card.outcome(),
        Some(InstallOutcome::StillOff),
        "Hermes is switched off, so the model waits"
    );
}

#[tokio::test]
async fn the_bar_ticks_only_while_the_download_runs() {
    let mut app = app_with_data_folder();
    assert!(!app.settings.ai_model_download_runs());
    send(&mut app, AiModelMessage::Open);
    assert!(
        !app.settings.ai_model_download_runs(),
        "an open card alone is idle"
    );
    send(&mut app, AiModelMessage::Download);
    assert!(app.settings.ai_model_download_runs());
    let generation = app.settings.ai_model_generation;
    send(
        &mut app,
        AiModelMessage::Downloaded {
            generation,
            result: Ok(()),
        },
    );
    assert!(
        !app.settings.ai_model_download_runs(),
        "a finished card needs no ticks"
    );
}

#[tokio::test]
async fn a_finished_download_does_not_touch_the_switch_of_hermes() {
    let mut app = app_with_data_folder();
    app.hermes.filing_config.ai = crate::config::AiSetting::Off;
    app.config_path = Some(PathBuf::from("/example/config.toml"));
    send(&mut app, AiModelMessage::Open);
    send(&mut app, AiModelMessage::Download);
    let generation = app.settings.ai_model_generation;
    let task = app.update(Message::AiModel(AiModelMessage::Downloaded {
        generation,
        result: Ok(()),
    }));
    assert_eq!(task.units(), 0, "nothing is written");
    assert_eq!(app.hermes.filing_config.ai, crate::config::AiSetting::Off);
}

#[test]
fn an_answer_for_a_closed_card_is_dropped() {
    let mut app = app_with_data_folder();
    send(&mut app, AiModelMessage::Open);
    let stale = app.settings.ai_model_generation;
    send(&mut app, AiModelMessage::Close);
    send(&mut app, AiModelMessage::Open);
    send(
        &mut app,
        AiModelMessage::Downloaded {
            generation: stale,
            result: Ok(()),
        },
    );
    assert!(app.ai_model_for_test().is_some());
    assert_eq!(app.notice_for_test(), None);
}

#[test]
fn without_a_data_folder_the_button_says_why() {
    let mut app = App::with_fixed_panels();
    app.hermes.index_path = None;
    send(&mut app, AiModelMessage::Open);
    send(&mut app, AiModelMessage::Download);
    let card = app.ai_model_for_test().unwrap();
    assert_eq!(card.error(), Some(&AiDownloadError::NoDataFolder));
    assert!(!card.is_downloading());
}

#[tokio::test]
async fn turning_the_ai_on_from_the_card_writes_the_switch_and_closes_the_card() {
    let mut app = app_with_data_folder();
    app.config_path = Some(PathBuf::from("/example/config.toml"));
    app.settings.ai_model = Some(
        AiModelCard::installed(Some(PathBuf::from("/example/data/ai-models")))
            .offering_turn_on(true),
    );

    let task = app.update(Message::AiModel(AiModelMessage::TurnOn));

    assert!(app.ai_model_for_test().is_none(), "the card is closed");
    assert!(task.units() > 0, "the switch is written");
}

#[test]
fn turning_the_ai_on_without_a_config_file_closes_the_card_and_tells_why() {
    let mut app = app_with_data_folder();
    app.config_path = None;
    app.settings.ai_model = Some(
        AiModelCard::installed(Some(PathBuf::from("/example/data/ai-models")))
            .offering_turn_on(true),
    );

    send(&mut app, AiModelMessage::TurnOn);

    assert!(app.ai_model_for_test().is_none());
    assert!(app.settings.failure.is_some());
}

#[test]
fn the_arrows_unfold_and_fold_the_details_of_the_installed_card() {
    let mut app = app_with_data_folder();
    app.settings.ai_model = Some(AiModelCard::installed(Some(PathBuf::from(
        "/example/data/ai-models",
    ))));
    let route = |current: &App, key: Named| {
        route_key(
            &current.prompt_key_state(),
            Key::Named(key),
            Modifiers::default(),
        )
    };
    let opened = route(&app, Named::ArrowRight).expect("right unfolds");
    assert_eq!(opened, Message::AiModel(AiModelMessage::SetDetails(true)));
    drop(app.update(opened));
    assert!(app.ai_model_for_test().unwrap().details_are_open());
    let closed = route(&app, Named::ArrowLeft).expect("left folds");
    drop(app.update(closed));
    assert!(!app.ai_model_for_test().unwrap().details_are_open());
}

#[test]
fn the_arrows_still_move_the_buttons_of_the_download_card() {
    let mut app = app_with_data_folder();
    send(&mut app, AiModelMessage::Open);
    assert_eq!(
        route_key(
            &app.prompt_key_state(),
            Key::Named(Named::ArrowRight),
            Modifiers::default(),
        ),
        Some(Message::DialogFocus(1))
    );
}
