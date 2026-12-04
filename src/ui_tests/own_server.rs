//! Snapshots of the own AI server: the KI page and the Usage page.

use iced_test::Simulator;
use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

use super::app_simulator as simulator;
use crate::app::App;
use crate::i18n::Language;
use crate::messages::{Message, SettingsFeature, SettingsMessage};
use ncrs_settings::AiCheckResult;

fn matches_snapshot(app: &App, name: &str) {
    let matches = simulator(app)
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .expect("snapshot comparison");
    assert!(matches, "the tab does not match tests/snapshots/{name}.png");
}

fn both_languages(app: impl Fn() -> App, name: &str) {
    matches_snapshot(&app().in_language(Language::German), &format!("{name}_de"));
    matches_snapshot(&app().in_language(Language::English), &format!("{name}_en"));
}

fn settings_with(feature: SettingsFeature, source: &str) -> App {
    App::with_settings_file(feature, Ok(crate::config::from_text(source).unwrap()))
}

#[test]
fn an_own_ai_server_after_a_test_offers_its_models_in_a_dropdown() {
    both_languages(
        || {
            let mut app = settings_with(
                SettingsFeature::Ai,
                "[modules.filing.ai]\nprovider = \"http\"\n\
                 endpoint = \"http://localhost:11434\"\nmodel = \"qwen2.5:7b\"\n\n\
                 [theme]\npreset = \"cosmic\"\n",
            );
            // The test starts a request task, which needs a runtime to be built; it is dropped unrun.
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let _entered = runtime.enter();
            drop(app.update(Message::Settings(SettingsMessage::TestAiServer)));
            drop(app.update(Message::Settings(SettingsMessage::AiChecked {
                endpoint: "http://localhost:11434".to_owned(),
                result: AiCheckResult::Listed(vec![
                    "qwen2.5:7b".to_owned(),
                    "llama3.1:8b".to_owned(),
                    "mistral:7b".to_owned(),
                ]),
            })));
            app
        },
        "settings_ai_server_models",
    );
}

fn remote_server_app(consented: &str) -> App {
    settings_with(
        SettingsFeature::Ai,
        &format!(
            "[modules.filing.ai]\nprovider = \"http\"\n\
             endpoint = \"https://api.example.com/v1\"\nmodel = \"gpt-5\"\n{consented}\n\
             [theme]\npreset = \"cosmic\"\n"
        ),
    )
}

#[test]
fn a_server_on_another_computer_not_allowed_yet_matches_its_snapshots() {
    both_languages(|| remote_server_app(""), "settings_ki_remote_not_allowed");
}

#[test]
fn a_server_on_another_computer_that_is_allowed_matches_its_snapshots() {
    both_languages(
        || {
            remote_server_app(
                "consented_inbox = [\"https://api.example.com\"]\n\
                 consented_archive = [\"https://api.example.com\"]\n\
                 consented_folders = [\"https://api.example.com\"]\n\
                 consented_mail = [\"https://api.example.com\"]\n",
            )
        },
        "settings_ki_remote_allowed",
    );
}

fn usage_page_app() -> App {
    use chrono::TimeZone as _;
    let now = chrono::Local
        .with_ymd_and_hms(2026, 11, 9, 12, 0, 0)
        .unwrap();
    let record = |day: u32, model: &str, tokens_in: u64, cost: Option<f64>| {
        ncrs_ai::UsageRecord {
            time: chrono::Local
                .with_ymd_and_hms(2026, 11, day, 9, 0, 0)
                .unwrap()
                .with_timezone(&chrono::Utc),
            model: model.to_owned(),
            usage: ncrs_ai::Usage {
                tokens_in,
                tokens_out: tokens_in.div_euclid(10),
                cached: tokens_in.div_euclid(2),
                cost,
            },
        }
        .to_line()
    };
    let lines = [
        record(2, "gpt-5-mini", 41_000, Some(0.12)),
        record(3, "gpt-5-mini", 18_500, Some(0.05)),
        record(5, "gpt-5", 92_000, Some(1.4)),
        record(6, "gpt-5", 64_000, None),
        record(8, "qwen2.5:7b", 120_000, None),
        record(9, "gpt-5-mini", 30_000, Some(0.09)),
    ];
    let summaries = [7, 30, 90]
        .iter()
        .map(|&days| {
            (
                days,
                ncrs_ai::summarize(lines.iter().map(String::as_str), days, now),
            )
        })
        .collect();
    let mut app = settings_with(
        SettingsFeature::Usage,
        "[modules.filing.ai]\nprovider = \"http\"\n\
         endpoint = \"https://api.example.com/v1\"\nmodel = \"gpt-5\"\nconsented_origins = [\"https://api.example.com\"]\n\n\
         [theme]\npreset = \"cosmic\"\n",
    );
    drop(app.update(Message::Settings(SettingsMessage::UsageLoaded(
        summaries, None,
    ))));
    app
}

#[test]
fn the_usage_page_matches_its_snapshots() {
    both_languages(usage_page_app, "settings_usage");
}

#[test]
fn an_own_ai_server_that_answers_with_an_error_shows_its_status_in_the_dialog() {
    let mut app = settings_with(
        SettingsFeature::Ai,
        "[modules.filing.ai]\nprovider = \"http\"\n\
         endpoint = \"http://localhost:11434\"\nmodel = \"qwen2.5:7b\"\n",
    )
    .in_language(Language::English);
    // The test starts a request task, which needs a runtime to be built; it is dropped unrun.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _entered = runtime.enter();
    drop(app.update(Message::Settings(SettingsMessage::TestAiServer)));
    drop(app.update(Message::Settings(SettingsMessage::AiChecked {
        endpoint: "http://localhost:11434".to_owned(),
        result: AiCheckResult::ServerError(500),
    })));

    let shown = ncrs_i18n::fill_template(
        Language::English.text(ncrs_i18n::Msg::SettingsAiTestServerError),
        &[("{status}", "500")],
    );

    simulator(&app).find(shown.as_str()).unwrap();
}

/// Marc's window: the dialogs sit in the middle of this, not of the test size.
const MARCS_WINDOW: iced::Size = iced::Size::new(1740.0, 1130.0);

fn matches_snapshot_in_marcs_window(app: &mut App, name: &str) {
    drop(app.update(Message::WindowResized(MARCS_WINDOW)));
    let matches = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        MARCS_WINDOW,
        app.view(),
    )
    .snapshot(&iced::Theme::Dark)
    .unwrap()
    .matches_reference_image(format!("tests/snapshots/{name}.png"))
    .expect("snapshot comparison");
    assert!(matches, "the tab does not match tests/snapshots/{name}.png");
}

fn from_this_computer(language: Language) -> App {
    settings_with(
        SettingsFeature::Ai,
        "[modules.filing]\nenabled = true\n\n[modules.filing.ai]\nenabled = true\n\
         provider = \"local\"\n\n[theme]\npreset = \"cosmic\"\n",
    )
    .in_language(language)
}

#[test]
fn the_ki_page_with_the_model_on_this_computer_matches_its_snapshots() {
    for (language, name) in [
        (Language::German, "settings_ki_de"),
        (Language::English, "settings_ki_en"),
    ] {
        let mut app = from_this_computer(language);
        matches_snapshot_in_marcs_window(&mut app, name);
    }
}

#[test]
fn the_ki_page_with_the_switch_off_shows_the_chip_hermes_off() {
    for (language, name) in [
        (Language::German, "settings_ki_off_de"),
        (Language::English, "settings_ki_off_en"),
    ] {
        let mut app = settings_with(
            SettingsFeature::Ai,
            "[hermes]\nenabled = false\n\n[theme]\npreset = \"cosmic\"\n",
        )
        .in_language(language);
        matches_snapshot_in_marcs_window(&mut app, name);
    }
}

#[test]
fn a_server_on_another_computer_allowed_for_one_kind_of_data_matches_its_snapshots() {
    both_languages(
        || {
            remote_server_app(
                "consented_inbox = [\"https://api.example.com\"]\n\
                 consented_archive = []\nconsented_folders = []\nconsented_mail = []\n",
            )
        },
        "settings_ki_remote_partly_allowed",
    );
}

#[test]
fn all_three_agreements_of_a_far_server_show_in_a_tall_window() {
    for (language, name) in [
        (Language::German, "settings_ki_remote_all_rows_de"),
        (Language::English, "settings_ki_remote_all_rows_en"),
    ] {
        let mut app = remote_server_app(
            "consented_inbox = [\"https://api.example.com\"]\n\
             consented_archive = []\nconsented_folders = []\nconsented_mail = []\n",
        )
        .in_language(language);
        matches_snapshot_in_marcs_window(&mut app, name);
    }
}

#[test]
fn a_file_with_the_single_agreement_of_before_shows_that_it_was_dropped() {
    for (language, name) in [
        (Language::German, "settings_ki_remote_legacy_dropped_de"),
        (Language::English, "settings_ki_remote_legacy_dropped_en"),
    ] {
        let mut app = remote_server_app("consented_origins = [\"https://api.example.com\"]\n")
            .in_language(language);
        matches_snapshot_in_marcs_window(&mut app, name);
    }
}

#[test]
fn a_chosen_open_row_of_the_agreements_matches_its_snapshots() {
    for (language, name) in [
        (Language::German, "settings_ki_remote_selected_open_de"),
        (Language::English, "settings_ki_remote_selected_open_en"),
    ] {
        let mut app = remote_server_app(
            "consented_inbox = [\"https://api.example.com\"]\n\
             consented_archive = []\nconsented_folders = [\"https://api.example.com\"]\n\
             consented_mail = []\n",
        )
        .in_language(language);
        drop(
            app.update(Message::Settings(SettingsMessage::SetConsentDetails {
                purpose: ncrs_ai::ConsentPurpose::Archive,
                open: true,
            })),
        );
        app.focus_settings_row(9);
        matches_snapshot_in_marcs_window(&mut app, name);
    }
}
