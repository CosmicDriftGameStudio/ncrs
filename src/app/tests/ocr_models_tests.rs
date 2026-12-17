use std::sync::atomic::{AtomicUsize, Ordering};

use crate::app::*;

/// Only the tests that never press Download use the counting one.
static DOWNLOADS: AtomicUsize = AtomicUsize::new(0);

fn counting_download(_: &Path, _: &AtomicU64) -> Result<(), DownloadError> {
    DOWNLOADS.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

fn quiet_download(_: &Path, _: &AtomicU64) -> Result<(), DownloadError> {
    Ok(())
}

fn send(app: &mut App, message: OcrModelsMessage) {
    drop(app.update(Message::OcrModels(message)));
}

fn app_with_data_folder() -> App {
    let mut app = App::with_fixed_panels();
    app.hermes.index_path = Some(PathBuf::from("/example/data/index.db"));
    app.download_ocr_models = quiet_download;
    app
}

fn route(app: &App, key: Named) -> Option<Message> {
    route_key(
        &app.prompt_key_state(),
        Key::Named(key),
        Modifiers::default(),
    )
}

#[test]
fn the_palette_entry_opens_the_card_and_nothing_is_downloaded() {
    let before = DOWNLOADS.load(Ordering::SeqCst);
    let mut app = app_with_data_folder();
    app.download_ocr_models = counting_download;
    drop(app.update(Message::CommandPalette(CommandPaletteMessage::Toggle)));
    drop(app.update(Message::CommandPalette(
        CommandPaletteMessage::QueryChanged("text recognition".to_owned()),
    )));
    drop(app.update(Message::CommandPalette(CommandPaletteMessage::Run)));

    let card = app.ocr_models_for_test().unwrap();
    assert_eq!(
        card.target(),
        Some(Path::new("/example/data/ocr-models")),
        "the folder next to the index"
    );
    assert!(!card.is_downloading());
    assert!(app.blocking_overlay_is_open());
    assert_eq!(DOWNLOADS.load(Ordering::SeqCst), before);
}

#[test]
fn cancel_and_escape_close_the_card_without_a_download() {
    let before = DOWNLOADS.load(Ordering::SeqCst);
    let mut app = app_with_data_folder();
    app.download_ocr_models = counting_download;
    send(&mut app, OcrModelsMessage::Open);
    assert_eq!(
        route(&app, Named::Escape),
        Some(Message::OcrModels(OcrModelsMessage::Close))
    );
    assert_eq!(
        route(&app, Named::Enter),
        Some(Message::DialogActivate),
        "Enter presses the focused button"
    );

    drop(app.update(Message::DialogActivate));
    assert!(
        app.ocr_models_for_test().is_none(),
        "Cancel has the focus when it opens"
    );
    assert_eq!(DOWNLOADS.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn the_download_button_starts_one_download_only() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    send(&mut app, OcrModelsMessage::Download);
    assert!(app.ocr_models_for_test().unwrap().is_downloading());

    send(&mut app, OcrModelsMessage::Close);
    assert!(
        app.ocr_models_for_test().is_some(),
        "closing waits while the files are written"
    );
}

#[tokio::test]
async fn a_finished_download_keeps_the_card_and_says_what_happened() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    send(&mut app, OcrModelsMessage::Download);
    let generation = app.settings.ocr_models_generation;
    send(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation,
            result: Ok(()),
        },
    );
    let card = app.ocr_models_for_test().unwrap();
    assert!(card.is_finished(), "the card stays and says what happened");
    assert_eq!(card.progress(), None, "the bar goes away with the download");
}

#[tokio::test]
async fn the_ocr_bar_ticks_only_while_the_download_runs() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    assert!(!app.settings.ocr_models_download_runs());
    send(&mut app, OcrModelsMessage::Download);
    assert!(app.settings.ocr_models_download_runs());
    let generation = app.settings.ocr_models_generation;
    send(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation,
            result: Ok(()),
        },
    );
    assert!(!app.settings.ocr_models_download_runs());
}

#[tokio::test]
async fn a_failed_download_stays_on_the_card_and_can_be_tried_again() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    send(&mut app, OcrModelsMessage::Download);
    let generation = app.settings.ocr_models_generation;
    send(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation,
            result: Err(DownloadError::Network(FetchError::Timeout)),
        },
    );
    let card = app.ocr_models_for_test().unwrap();
    assert!(!card.is_downloading());
    assert_eq!(
        card.error(),
        Some(&DownloadError::Network(FetchError::Timeout))
    );
    send(&mut app, OcrModelsMessage::Download);
    assert!(app.ocr_models_for_test().unwrap().is_downloading());
}

#[test]
fn an_answer_for_a_closed_card_is_dropped() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    let stale = app.settings.ocr_models_generation;
    send(&mut app, OcrModelsMessage::Close);
    send(&mut app, OcrModelsMessage::Open);
    send(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation: stale,
            result: Ok(()),
        },
    );
    assert!(app.ocr_models_for_test().is_some());
    assert_eq!(app.notice_for_test(), None);
}

#[test]
fn without_a_data_folder_the_button_says_why() {
    let mut app = App::with_fixed_panels();
    app.hermes.index_path = None;
    send(&mut app, OcrModelsMessage::Open);
    send(&mut app, OcrModelsMessage::Download);
    let card = app.ocr_models_for_test().unwrap();
    assert_eq!(card.error(), Some(&DownloadError::NoDataFolder));
    assert!(!card.is_downloading());
}

#[test]
fn it_is_not_opened_over_another_modal() {
    let mut app = app_with_data_folder();
    drop(app.update(Message::CommandPalette(CommandPaletteMessage::Toggle)));
    send(&mut app, OcrModelsMessage::Open);
    assert!(app.ocr_models_for_test().is_none());
}

fn settled_actions(app: &mut App, message: OcrModelsMessage) -> Vec<ncrs_settings::Action> {
    app.with_settings(|settings, ctx| {
        ncrs_settings::update(settings, ncrs_settings::Message::OcrModels(message), ctx)
    })
    .1
}

fn reads_textless_again(actions: &[ncrs_settings::Action]) -> bool {
    actions
        .iter()
        .any(|action| matches!(action, ncrs_settings::Action::ReadTextlessAgain))
}

#[tokio::test]
async fn a_finished_download_asks_for_the_documents_without_text_to_be_read_again() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    send(&mut app, OcrModelsMessage::Download);
    let generation = app.settings.ocr_models_generation;
    let actions = settled_actions(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation,
            result: Ok(()),
        },
    );
    assert!(reads_textless_again(&actions));
}

#[tokio::test]
async fn a_failed_or_outdated_download_reads_nothing_again() {
    let mut app = app_with_data_folder();
    send(&mut app, OcrModelsMessage::Open);
    send(&mut app, OcrModelsMessage::Download);
    let generation = app.settings.ocr_models_generation;
    let outdated = settled_actions(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation: generation.wrapping_add(1),
            result: Ok(()),
        },
    );
    let failed = settled_actions(
        &mut app,
        OcrModelsMessage::Downloaded {
            generation,
            result: Err(DownloadError::Network(
                crate::open_vsx::FetchError::Network("offline".to_owned()),
            )),
        },
    );
    assert!(!reads_textless_again(&outdated));
    assert!(!reads_textless_again(&failed));
}

#[tokio::test]
async fn the_documents_found_without_text_are_queued_without_a_question() {
    let mut app = app_with_data_folder();
    app.hermes.filing_config.locations = vec![crate::config::FilingLocation {
        path: PathBuf::from("/home/test/Scans"),
        mode: ncrs_intake::LocationMode::Inbox,
        images: false,
        is_target: false,
        transfer: Default::default(),
        continuous: false,
    }];
    let found = (0..3)
        .map(|n| PathBuf::from(format!("/home/test/Scans/scan{n}.pdf")))
        .collect();
    drop(
        app.update(Message::HermesFile(HermesFileMessage::TextlessFound(Ok(
            found,
        )))),
    );
    assert!(app.confirm_again_for_test().is_none());
}

fn textless_found(count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|n| PathBuf::from(format!("/home/test/Scans/scan{n}.pdf")))
        .collect()
}

#[tokio::test]
async fn many_documents_found_without_text_ask_before_they_are_read() {
    let mut app = app_with_data_folder();
    let found = textless_found(201);
    drop(
        app.update(Message::HermesFile(HermesFileMessage::TextlessFound(Ok(
            found.clone(),
        )))),
    );
    assert_eq!(app.confirm_again_for_test(), Some(&found));
    assert_eq!(
        app.confirm_again_kind_for_test(),
        Some(ncrs_hermes_ui::ConfirmAgainKind::ReadTextless)
    );
    assert!(app.notice_for_test().is_none(), "nothing is queued yet");

    drop(app.update(Message::HermesFile(HermesFileMessage::ConfirmProcessAgain)));
    assert!(app.confirm_again_for_test().is_none());
    // No pipeline runs in this app. Reading the documents again stays silent when none is queued;
    // the "process again" path would have said "not processable", so this was the reading path.
    assert!(app.notice_for_test().is_none());
    assert!(
        app.session_state().textless_postponed,
        "nothing was queued, so the reminder stays"
    );
}

#[tokio::test]
async fn exactly_the_limit_of_documents_without_text_is_read_without_a_question() {
    let mut app = app_with_data_folder();
    drop(
        app.update(Message::HermesFile(HermesFileMessage::TextlessFound(Ok(
            textless_found(200),
        )))),
    );
    assert!(app.confirm_again_for_test().is_none());
    // The reading path ran (silent without a pipeline); no "process again" notice.
    assert!(app.notice_for_test().is_none());
}

fn found_without_text(app: &mut App, count: usize) {
    drop(
        app.update(Message::HermesFile(HermesFileMessage::TextlessFound(Ok(
            textless_found(count),
        )))),
    );
}

fn answer_the_question(app: &mut App, message: HermesFileMessage) {
    drop(app.update(Message::HermesFile(message)));
}

fn restarted(app: &App) -> App {
    App::restored(Environment::isolated(), app.session_state()).0
}

#[tokio::test]
async fn later_asks_again_at_the_next_start_and_only_once_per_start() {
    let mut app = app_with_data_folder();
    found_without_text(&mut app, 201);
    answer_the_question(&mut app, HermesFileMessage::CancelProcessAgain);
    assert!(app.session_state().textless_postponed);

    let mut next_start = restarted(&app);

    assert!(next_start.hermes.textless_postponed);
    assert!(next_start.hermes.textless_question_due());
    assert!(
        !next_start.hermes.textless_question_due(),
        "a restarted pipeline does not ask a second time"
    );
    found_without_text(&mut next_start, 201);
    assert_eq!(
        next_start.confirm_again_kind_for_test(),
        Some(ncrs_hermes_ui::ConfirmAgainKind::ReadTextless)
    );
}

#[tokio::test]
async fn now_does_not_ask_again_at_the_next_start() {
    let mut app = app_with_data_folder();
    found_without_text(&mut app, 201);
    assert!(
        app.session_state().textless_postponed,
        "quitting with the question open counts as put off"
    );
    answer_the_question(&mut app, HermesFileMessage::ConfirmProcessAgain);
    assert!(
        app.session_state().textless_postponed,
        "no pipeline took the documents: the next start asks again"
    );

    let mut next_start = restarted(&app);

    assert!(next_start.hermes.textless_question_due());
}

#[tokio::test]
async fn an_empty_list_clears_the_postponed_question() {
    let mut app = app_with_data_folder();
    app.hermes.textless_postponed = true;

    found_without_text(&mut app, 0);

    assert!(!app.hermes.textless_postponed);
}

#[tokio::test]
async fn a_second_question_replaces_the_one_that_waits() {
    let mut app = app_with_data_folder();
    found_without_text(&mut app, 201);
    let newer = textless_found(250);
    drop(
        app.update(Message::HermesFile(HermesFileMessage::TextlessFound(Ok(
            newer.clone(),
        )))),
    );
    assert_eq!(app.confirm_again_for_test(), Some(&newer));

    answer_the_question(&mut app, HermesFileMessage::CancelProcessAgain);
    assert!(app.confirm_again_for_test().is_none(), "only one was asked");
}

#[tokio::test]
async fn few_documents_without_text_ask_nothing_and_keep_the_reminder_when_nothing_was_queued() {
    let mut app = app_with_data_folder();
    app.hermes.textless_postponed = true;

    found_without_text(&mut app, 200);

    assert!(app.confirm_again_for_test().is_none());
    assert!(app.hermes.textless_postponed);
    assert!(!app.hermes.textless_reading);
}

#[tokio::test]
async fn the_button_asks_on_request_and_the_download_asks_quietly() {
    let mut app = app_with_data_folder();
    let actions = app
        .with_settings(|settings, ctx| {
            ncrs_settings::update(
                settings,
                ncrs_settings::Message::Settings(SettingsMessage::ReadTextless),
                ctx,
            )
        })
        .1;
    assert!(actions
        .iter()
        .any(|action| matches!(action, ncrs_settings::Action::ReadTextlessOnRequest)));
    assert!(!reads_textless_again(&actions));
}

fn found_on_request(app: &mut App, count: usize) {
    drop(app.update(Message::HermesFile(
        HermesFileMessage::TextlessFoundOnRequest(Ok(textless_found(count))),
    )));
}

#[tokio::test]
async fn the_button_says_when_no_document_without_text_was_found() {
    let mut app = app_with_data_folder();
    found_on_request(&mut app, 0);
    assert_eq!(
        app.notice_for_test(),
        Some("No documents without text found.")
    );

    let mut quiet = app_with_data_folder();
    found_without_text(&mut quiet, 0);
    assert!(quiet.notice_for_test().is_none());
}

#[tokio::test]
async fn the_button_asks_the_same_question_for_many_documents() {
    let mut app = app_with_data_folder();
    found_on_request(&mut app, 201);
    assert_eq!(app.confirm_again_for_test(), Some(&textless_found(201)));
    assert_eq!(
        app.confirm_again_kind_for_test(),
        Some(ncrs_hermes_ui::ConfirmAgainKind::ReadTextless)
    );
}

#[tokio::test]
async fn the_button_says_when_nothing_could_be_queued() {
    let mut app = app_with_data_folder();
    found_on_request(&mut app, 3);
    assert_eq!(
        app.notice_for_test(),
        Some("None of the documents without text could be queued for reading.")
    );
}

#[tokio::test]
async fn the_button_says_so_when_the_search_cannot_run() {
    let mut app = app_with_data_folder();
    drop(app.read_textless_again(crate::app::textless::TextlessSearch::OnRequest));
    assert_eq!(
        app.notice_for_test(),
        Some(
            "Documents without text cannot be searched right now: the index or the text recognition is not ready."
        )
    );

    let mut quiet = app_with_data_folder();
    drop(quiet.read_textless_again(crate::app::textless::TextlessSearch::Quiet));
    assert!(quiet.notice_for_test().is_none());
}

#[test]
fn only_scans_are_read_again_after_the_models_arrive() {
    let found: Vec<PathBuf> = [
        "/Scans/a.pdf",
        "/Scans/B.PDF",
        "/Scans/c.jpg",
        "/Scans/d.PNG",
        "/Scans/e.zip",
        "/Scans/f.mp4",
        "/Scans/g.txt",
    ]
    .map(PathBuf::from)
    .to_vec();
    let kept = crate::app::textless::only_what_ocr_reads(found);
    assert_eq!(
        kept,
        [
            "/Scans/a.pdf",
            "/Scans/B.PDF",
            "/Scans/c.jpg",
            "/Scans/d.PNG"
        ]
        .map(PathBuf::from)
    );
}
