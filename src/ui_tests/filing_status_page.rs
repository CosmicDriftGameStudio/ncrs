use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use ncrs_pipeline::{ErrorEntry, RunnerState, Snapshot, StepSnapshot, Task};

use super::*;
use crate::messages::FilingStatusMessage;

pub(in crate::ui_tests) const PDF_MISSING: &str = if cfg!(target_os = "macos") {
    "The PDF reader is missing, so PDFs are not searched. Reinstall ncrs from the App Store or with Homebrew."
} else if cfg!(target_os = "windows") {
    "The PDF reader is missing, so PDFs are not searched. Reinstall ncrs with the installer."
} else {
    "The PDF reader is missing, so PDFs are not searched. Reinstall ncrs with your package manager."
};

/// Marc's window: the page needs the room for its list and the pane beside it.
const WINDOW: iced::Size = iced::Size::new(1740.0, 1130.0);

fn simulator(app: &App) -> Simulator<'_, Message, iced::Theme> {
    Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        WINDOW,
        app.view(),
    )
}

fn taken_at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn snapshot(state: RunnerState, waiting: usize, left: usize) -> Snapshot {
    let mut snapshot = Snapshot::off();
    snapshot.state = state;
    snapshot.worker_target = 2;
    snapshot.left_pipeline = left;
    snapshot.steps = vec![StepSnapshot {
        name: "probe",
        waiting,
        done: 0,
        failed: 0,
        unchanged: 0,
    }];
    snapshot
}

fn page(snapshot: Snapshot) -> App {
    App::with_filing_status_page(snapshot, taken_at()).with_window_size_for_test(WINDOW)
}

fn shows(app: &App, label: &str) -> bool {
    simulator(app).find(label).is_ok()
}

fn inbox_file(name: &str) -> PathBuf {
    PathBuf::from("/home/test/Scans").join(name)
}

fn error_at(name: &str, message: &str, minutes_ago: u64, sequence: u64) -> ErrorEntry {
    ErrorEntry {
        file: inbox_file(name),
        task: Task::Step("probe"),
        message: message.to_owned(),
        at: taken_at() - Duration::from_secs(60 * minutes_ago),
        sequence,
    }
}

/// Files of every reason the page sorts by; one of them failed twice.
fn many_errors() -> Vec<ErrorEntry> {
    let crashed = "the app crashed while reading this file";
    let no_text = "no text could be read";
    let rows = [
        ("scan-0042.pdf", crashed, 5),
        ("Kontoauszug-2024-11.pdf", crashed, 300),
        ("Mietvertrag.pdf", crashed, 1500),
        ("foto-001.jpg", no_text, 20),
        ("foto-002.jpg", no_text, 21),
        ("zettel.png", no_text, 22),
        ("steuer.pdf", "index not open", 60),
        ("rechnung.pdf", "index not open", 61),
        ("brief.pdf", "cannot be checked", 90),
        ("ohne-eintrag.pdf", "the file has no document", 100),
        ("auch-ohne.pdf", "the file has no document", 101),
    ];
    let mut errors: Vec<ErrorEntry> = rows
        .into_iter()
        .enumerate()
        .map(|(at, (name, message, minutes))| error_at(name, message, minutes, at as u64))
        .collect();
    // The page lists the newest entry first, so the last one is the first of its group.
    errors.reverse();
    errors.insert(0, error_at("scan-0042.pdf", crashed, 130, 20));
    errors
}

fn excluded_files() -> Vec<PathBuf> {
    ["alt-1.pdf", "alt-2.pdf", "Entwurf.docx"]
        .map(inbox_file)
        .to_vec()
}

fn two_errors() -> Vec<ErrorEntry> {
    vec![
        error_at("scan-0042.pdf", "no text could be read", 2, 0),
        error_at(
            "company-a-invoice.pdf",
            "the step stopped unexpectedly",
            1,
            1,
        ),
    ]
}

/// The page as it opens, with the keyboard on a file: row 0 is the button for all, then each
/// group head is followed by its files when it is open. Only the first group is open.
fn open_page(errors: Vec<ErrorEntry>, row: usize) -> App {
    listing(errors).with_cursor_on_row(row)
}

fn listing(errors: Vec<ErrorEntry>) -> App {
    let mut with_errors = snapshot(RunnerState::Idle, 0, 0);
    with_errors.errors = errors;
    page(with_errors)
        .with_excluded_files(excluded_files())
        .with_read_error_size(inbox_file("scan-0042.pdf"), 14_200_000)
}

/// [`open_page`] after Shift+Right: every group is open.
fn open_page_with_every_group_open(errors: Vec<ErrorEntry>, row: usize) -> App {
    listing(errors)
        .with_every_read_error_group_open()
        .with_cursor_on_row(row)
}

fn messages_after_click(app: &App, label: &str) -> Vec<Message> {
    let mut sim = simulator(app);
    sim.click(label).expect("the clicked label");
    sim.into_messages()
        .filter(is_action)
        .map(without_focus)
        .collect()
}

fn page_message(message: FilingStatusMessage) -> Message {
    Message::FilingStatus(message)
}

#[test]
fn a_missing_pdf_library_is_a_box_with_the_searched_path_cut_in_the_middle() {
    let long = PathBuf::from(format!(
        "/Applications/Some Application/Contents/Frameworks/{}/lib/libpdfium.dylib",
        "deeply-nested-folder/".repeat(6)
    ));
    for (language, name) in [
        (Language::English, "inspection_pdf_missing_en"),
        (Language::German, "inspection_pdf_missing_de"),
    ] {
        let app = page(snapshot(RunnerState::Idle, 0, 0))
            .in_language(language)
            .with_pdf_library_missing(long.clone());
        let matches = simulator(&app)
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}.png"))
            .expect("snapshot comparison");
        assert!(
            matches,
            "the page does not match tests/snapshots/{name}.png"
        );
    }
}

#[test]
fn the_read_errors_match_their_snapshots() {
    for (language, name, errors) in [
        (Language::English, "read_errors_en", many_errors()),
        (Language::German, "read_errors_de", many_errors()),
        (Language::English, "read_errors_none_en", Vec::new()),
        (Language::German, "read_errors_none_de", Vec::new()),
    ] {
        let app = if errors.is_empty() {
            page(snapshot(RunnerState::Idle, 0, 0))
        } else {
            // The first file of the group that crashed.
            open_page(errors, 2)
        }
        .in_language(language);
        let matches = simulator(&app)
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}.png"))
            .expect("snapshot comparison");
        assert!(
            matches,
            "the page does not match tests/snapshots/{name}.png"
        );
    }
}

#[test]
fn the_page_opens_with_the_first_group_only_and_shows_the_reason_once_per_group() {
    let mut with_errors = snapshot(RunnerState::Idle, 0, 0);
    with_errors.errors = many_errors();
    let app = page(with_errors).with_excluded_files(excluded_files());

    assert!(shows(&app, "Crashed while reading"));
    assert!(shows(&app, "Excluded from Hermes"));
    // The summary line is rich text, which the simulator cannot find; the snapshot of the page
    // shows it. Its count of files a new try may solve is the one the button names.
    assert!(shows(&app, "Process all again (3)"));
    assert!(shows(&app, "Kontoauszug-2024-11.pdf"));
    assert!(!shows(&app, "foto-001.jpg"));
    assert!(!shows(&app, "No file failed to read"));
}

#[test]
fn a_file_is_listed_once_with_its_tries_and_the_detail_names_what_can_be_done() {
    // Without the one file that cannot be checked, no group head offers the same label.
    let mut errors = many_errors();
    errors.retain(|error| error.file != inbox_file("brief.pdf"));
    let app = open_page(errors, 2);

    assert!(shows(&app, "Kontoauszug-2024-11.pdf"));
    assert_eq!(
        messages_after_click(&app, "Process again"),
        [page_message(FilingStatusMessage::ProcessFilesAgain(vec![
            inbox_file("scan-0042.pdf")
        ]))]
    );
    assert_eq!(
        messages_after_click(&app, "Exclude from Hermes"),
        [page_message(FilingStatusMessage::ExcludeFiles(vec![
            inbox_file("scan-0042.pdf")
        ]))]
    );
}

#[test]
fn a_group_has_its_own_button_and_the_group_without_text_loads_the_second_recognition() {
    let app = open_page(many_errors(), 2);

    assert_eq!(
        messages_after_click(&app, "Process all 3 again"),
        [page_message(FilingStatusMessage::ProcessGroupAgain(
            ncrs_hermes_ui::read_errors::ReadErrorGroup::Crashed
        ))]
    );
    assert_eq!(
        messages_after_click(&app, "Load second text recognition\u{2026}"),
        [page_message(FilingStatusMessage::LoadOcrModels)]
    );
    assert_eq!(
        messages_after_click(&app, "Exclude both from Hermes"),
        [page_message(FilingStatusMessage::ExcludeFiles(vec![
            inbox_file("ohne-eintrag.pdf"),
            inbox_file("auch-ohne.pdf"),
        ]))]
    );
}

#[test]
fn the_button_at_the_top_leaves_out_the_files_that_crashed() {
    let app = open_page(many_errors(), 2);

    assert!(shows(&app, "Process all again (3)"));
}

#[test]
fn an_excluded_file_can_be_included_again_from_the_page() {
    // Row 0 the button for all; five group heads and eleven files come before the head of the
    // excluded group, then its first file.
    let app = open_page_with_every_group_open(many_errors(), 18);

    assert!(shows(&app, "Include in Hermes again"));
    assert_eq!(
        messages_after_click(&app, "Include in Hermes again"),
        [page_message(FilingStatusMessage::IncludeFile(inbox_file(
            "alt-1.pdf"
        )))]
    );
}

#[test]
fn an_error_of_a_mail_attachment_names_the_mail_and_opens_it() {
    let mut with_error = snapshot(RunnerState::Idle, 0, 1);
    with_error.errors = two_errors();
    let plain = page(with_error.clone())
        .with_every_read_error_group_open()
        .with_cursor_on_row(3);
    assert!(!shows(&plain, "Show mail"));
    let app = plain.with_mail_senders(vec![(
        inbox_file("company-a-invoice.pdf"),
        "Dr. Albers Praxis <praxis@albers.example>".to_owned(),
    )]);

    assert_eq!(
        messages_after_click(&app, "Show mail"),
        [page_message(FilingStatusMessage::ErrorMailActivated(
            inbox_file("company-a-invoice.pdf")
        ))]
    );
}

#[test]
fn without_errors_the_page_is_not_missing_but_says_so_in_a_row() {
    let app = page(snapshot(RunnerState::Idle, 0, 0));

    assert!(shows(&app, "No file failed to read"));
    assert!(!shows(&app, "Show file"));
}

#[test]
fn the_status_bar_shows_progress_while_there_is_work_and_opens_the_page() {
    let app = App::with_filing_progress(
        snapshot(RunnerState::Running, 340, 100),
        snapshot(RunnerState::Running, 328, 112),
        taken_at(),
    );

    assert!(shows(&app, "Hermes running \u{b7} 328 waiting"));
    assert_eq!(
        messages_after_click(&app, "Hermes running \u{b7} 328 waiting"),
        [page_message(FilingStatusMessage::Open)]
    );
}

#[test]
fn the_status_bar_says_when_the_pipeline_is_paused() {
    let app = App::with_filing_snapshot(snapshot(RunnerState::Paused, 5, 0), taken_at());

    assert!(shows(&app, "Hermes paused \u{b7} 5 waiting"));
}

#[test]
fn the_status_bar_names_waiting_files_and_failures() {
    let mut failing = snapshot(RunnerState::Running, 0, 0);
    failing.steps[0].failed = 2;
    let app = App::with_filing_snapshot(failing, taken_at()).with_questions(2421);
    assert!(shows(
        &app,
        "Hermes ready \u{b7} 2,421 files wait for your answer \u{b7} 2 failed to read"
    ));
    let german = app.in_language(Language::German);
    assert!(shows(
        &german,
        "Hermes bereit \u{b7} 2.421 Dateien warten auf deine Antwort \u{b7} 2 Lesefehler"
    ));
}

#[test]
fn a_missing_pdf_library_is_the_whole_status_line() {
    let app = App::with_filing_snapshot(snapshot(RunnerState::Running, 5, 0), taken_at())
        .with_pdf_library_missing(PathBuf::from("/opt/pdfium/lib"));
    assert!(shows(&app, PDF_MISSING));
    assert_eq!(
        messages_after_click(&app, PDF_MISSING),
        [page_message(FilingStatusMessage::Open)]
    );
}

#[test]
fn the_status_bar_says_idle_when_nothing_waits_and_nothing_when_off() {
    let idle = App::with_filing_snapshot(snapshot(RunnerState::Idle, 0, 0), taken_at());
    assert!(shows(&idle, "Hermes ready"));
    let off = App::with_filing_snapshot(snapshot(RunnerState::Off, 0, 40), taken_at());
    assert!(!shows(&off, "Hermes ready"));
    assert!(!shows(&off, "Hermes running \u{b7} 40 open"));
}
