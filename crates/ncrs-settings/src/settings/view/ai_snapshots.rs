//! The AI page, the Usage page and the cards of the models as pictures. Named
//! for CI, which compares pixels only on macOS.

mod ui_tests {
    use std::path::{Path, PathBuf};

    use chrono::NaiveDate;
    use iced::Size;
    use iced_test::Simulator;
    use ncrs_ai::{DayUsage, ModelUsage, Totals, UsageSummary};
    use ncrs_config::config::Filing;
    use ncrs_config::SettingsFeature;
    use ncrs_i18n::Language;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use ncrs_ui_kit::theme;

    use crate::ai_model::AiModelCard;
    use crate::facts::{DocumentsFacts, FavouritesFacts, ReposScanFacts};
    use crate::ocr_models::OcrModelsCard;
    use crate::settings::view::{page, SettingsView};
    use crate::settings::SettingsState;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    const SERVER: &str = "[modules.filing.ai]\nenabled = true\nprovider = \"http\"\n\
                          endpoint = \"https://api.example.com/v1\"\nmodel = \"gpt-5\"\n\
                          consented_inbox = [\"https://api.example.com\"]\n\
                          consented_folders = [\"https://api.example.com\"]\n";

    fn state_of(source: &str) -> SettingsState {
        SettingsState::new(
            false,
            Ok(Box::new(ncrs_config::config::from_text(source).unwrap())),
            false,
        )
    }

    fn matches_image<M: 'static>(content: iced::Element<'_, M>, name: &str) {
        let palette = ThemePreset::DEFAULT.palette();
        let framed = iced::widget::container(content)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(theme::root(&palette));
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            framed,
        );
        let matches = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}.png"))
            .unwrap();
        assert!(matches, "{name} differs from its image");
    }

    fn shot(state: &SettingsState, shown: impl Into<Option<SettingsFeature>>, name: &str) {
        let filing = Filing::default();
        let palette = ThemePreset::DEFAULT.palette();
        let view = SettingsView {
            state,
            preset: ThemePreset::DEFAULT,
            vscode_theme: None,
            filing: &filing,
            servers: &[],
            protection: None,
            home: Path::new("/home/test"),
            keys_changed: 0,
            updates_listed: true,
            entitlement: ncrs_store::Entitlement::Unrestricted,
            full_price: None,
            facts: DocumentsFacts::default(),
            favourites: FavouritesFacts::default(),
            repos_scan: ReposScanFacts::default(),
            lang: Language::German,
            palette: &palette,
            window_width: 1200.0,
            nav_width: None,
        };
        matches_image(page(shown.into(), &view), name);
    }

    /// The list of pages dragged wide: the page keeps its width and the bar sits between them.
    #[test]
    fn the_list_of_pages_dragged_wide_looks_the_same() {
        let state = state_of(SERVER);
        let filing = Filing::default();
        let palette = ThemePreset::DEFAULT.palette();
        let view = SettingsView {
            state: &state,
            preset: ThemePreset::DEFAULT,
            vscode_theme: None,
            filing: &filing,
            servers: &[],
            protection: None,
            home: Path::new("/home/test"),
            keys_changed: 0,
            updates_listed: true,
            entitlement: ncrs_store::Entitlement::Unrestricted,
            full_price: None,
            facts: DocumentsFacts::default(),
            favourites: FavouritesFacts::default(),
            repos_scan: ReposScanFacts::default(),
            lang: Language::German,
            palette: &palette,
            window_width: WINDOW.width,
            nav_width: Some(620),
        };
        matches_image(
            crate::settings::view::view(&view),
            "settings-nav-dragged-wide",
        );
    }

    #[test]
    fn a_search_that_finds_nothing_says_for_what() {
        let mut state = state_of("");
        state.query = " drucker ".to_owned();
        shot(&state, None, "settings-search-no-match");
    }

    #[test]
    fn the_consent_rows_of_the_ai_page_look_the_same() {
        let mut state = state_of(SERVER);
        shot(&state, SettingsFeature::Ai, "settings-ai-consent");
        state.set_consent_details(ncrs_ai::ConsentPurpose::Inbox, true);
        shot(&state, SettingsFeature::Ai, "settings-ai-consent-details");
    }

    /// The state of the design: the row of the filed documents chosen and open.
    #[test]
    fn the_chosen_open_consent_row_looks_the_same() {
        let mut state = state_of(SERVER);
        state.set_consent_details(ncrs_ai::ConsentPurpose::Archive, true);
        state.focus = crate::focus::Focus::in_rows(9);
        shot(
            &state,
            SettingsFeature::Ai,
            "settings-ai-consent-chosen-open",
        );
    }

    fn totals(requests: u64, tokens_in: u64, tokens_out: u64, cost: f64) -> Totals {
        Totals {
            requests,
            tokens_in,
            tokens_out,
            cached: tokens_in.div_euclid(3),
            priced_requests: requests,
            priced_tokens: tokens_in + tokens_out,
            cost,
        }
    }

    fn usage() -> UsageSummary {
        let days = (0..14)
            .map(|day: u32| DayUsage {
                date: NaiveDate::from_ymd_opt(2026, 11, 10 + day).unwrap(),
                tokens: vec![
                    u64::from(day * 9 % 7 + 1) * 20_000,
                    u64::from(day * 5 % 4) * 15_000,
                    u64::from(day % 3) * 9_000,
                    u64::from((day % 5).div_euclid(4)) * 30_000,
                ],
            })
            .collect();
        UsageSummary {
            totals: totals(412, 900_000, 140_000, 4.2),
            by_model: vec![
                ModelUsage {
                    model: "gpt-5".to_owned(),
                    totals: totals(250, 500_000, 80_000, 3.1),
                },
                ModelUsage {
                    model: "qwen3.5-4b".to_owned(),
                    totals: totals(120, 300_000, 40_000, 0.0),
                },
                ModelUsage {
                    model: "mistral-small".to_owned(),
                    totals: totals(32, 100_000, 20_000, 1.1),
                },
                ModelUsage {
                    model: "llama3.1:8b".to_owned(),
                    totals: totals(15, 80_000, 10_000, 0.0),
                },
                ModelUsage {
                    model: "phi-4".to_owned(),
                    totals: totals(8, 40_000, 6_000, 0.0),
                },
            ],
            chart_models: vec![
                "gpt-5".to_owned(),
                "qwen3.5-4b".to_owned(),
                "mistral-small".to_owned(),
            ],
            days,
        }
    }

    #[test]
    fn the_usage_page_looks_the_same() {
        let mut state = state_of(SERVER);
        state.usage_days = 30;
        state.usage = Some(vec![(30, usage())]);
        state.usage_day = Some(9);
        shot(&state, SettingsFeature::Usage, "settings-usage");
        state.usage_day_table_open = true;
        shot(&state, SettingsFeature::Usage, "settings-usage-day-table");
    }

    #[test]
    fn the_cards_of_the_models_look_the_same() {
        let palette = ThemePreset::DEFAULT.palette();
        let dir = Some(PathBuf::from(
            "/home/test/Library/Application Support/ncrs/ai-models",
        ));
        let mut ai = AiModelCard::installed(dir.clone()).offering_turn_on(true);
        let closed = crate::ai_model::view::view(&ai, 0, WINDOW, Language::German, &palette);
        matches_image(closed, "settings-ai-model-installed");
        ai.set_details(true);
        let open = crate::ai_model::view::view(&ai, 0, WINDOW, Language::German, &palette);
        matches_image(open, "settings-ai-model-installed-details");

        let mut ocr = OcrModelsCard::installed(dir);
        ocr.set_details(true);
        let ocr_open = crate::ocr_models::view::view(&ocr, 0, WINDOW, Language::German, &palette);
        matches_image(ocr_open, "settings-ocr-models-installed-details");
    }
}
