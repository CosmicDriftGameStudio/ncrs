//! The dialog that sets up the index and the recovery-key card after it,
//! rendered headless at the size of a real window.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

// The CI runs `ui_tests` only on macOS, where the reference images were made.
mod ui_tests {
    use iced::{Element, Size};
    use iced_test::Simulator;
    use ncrs_config::palette::Palette;
    use ncrs_filing::filing::{FilingModule, Phase};
    use ncrs_hermes_ui::ui::filing::view as filing_view;
    use ncrs_hermes_ui::ui::index_setup::dialog;
    use ncrs_hermes_ui::{IndexSetup, Message, SetupChoice};
    use ncrs_i18n::Language;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    fn matches_image(view: Element<'_, Message>, name: &str) {
        let matches = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view,
        )
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .unwrap();
        assert!(matches, "{name} differs from its image");
    }

    #[test]
    fn the_setup_dialog_in_english() {
        let setup = IndexSetup::new();
        matches_image(
            dialog(&setup, WINDOW, Language::English, &Palette::default()),
            "index_setup_en",
        );
    }

    #[test]
    fn the_setup_dialog_in_german() {
        let setup = IndexSetup::new();
        matches_image(
            dialog(&setup, WINDOW, Language::German, &Palette::default()),
            "index_setup_de",
        );
    }

    #[test]
    fn the_setup_dialog_with_the_choice_without_an_index() {
        let setup = IndexSetup {
            choice: SetupChoice::NoIndex,
            ..IndexSetup::new()
        };
        matches_image(
            dialog(&setup, WINDOW, Language::German, &Palette::default()),
            "index_setup_none_de",
        );
    }

    #[test]
    fn the_recovery_key_step_after_the_encrypted_choice() {
        let module = FilingModule::in_phase(Phase::ShowRecoveryKey {
            key: FilingModule::varied_recovery_key(),
            group: 0,
            typed: Default::default(),
            mismatch: false,
        });
        let palette = Palette::default();
        let card = filing_view(&module, WINDOW, Language::English, &palette).unwrap();
        matches_image(card, "index_setup_recovery_key_en");
    }
}
