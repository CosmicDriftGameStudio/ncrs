//! The chat with a suggested mail text and with the question for the missing
//! model, at the window size Marc works in, rendered headless.

mod common;

// The CI runs `ui_tests` only on macOS, where the reference images were made.
#[cfg(test)]
mod ui_tests {
    use chrono::{Local, TimeZone as _};
    use iced::Size;
    use iced_test::Simulator;
    use ncrs_ai::LocalModelStatus;
    use ncrs_hermes_chat::{start_mail_draft, view, MailDraftFacts, Message, ViewCtx};
    use ncrs_i18n::Language;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use crate::common::Talk;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    fn started() -> Talk {
        let mut talk = Talk::in_dir(tempfile::tempdir().unwrap(), &["archive"], &["inbox"]);
        let facts = MailDraftFacts {
            account: "firma".to_owned(),
            from: "Firma rechnungen@firma.example".to_owned(),
            to: "Kunde Petersen <einkauf@petersen-technik.example>".to_owned(),
            subject: "Re: Angebot Wartungsvertrag".to_owned(),
            replied_text: Some("Bitte bestätigen Sie uns kurz den Starttermin.".to_owned()),
            attachment_names: vec![
                "2026-11-24 Auftragsbestätigung Wartungsvertrag Petersen.pdf".to_owned(),
            ],
            has_text: true,
        };
        let _task = start_mail_draft(&mut talk.state, facts, &talk.ctx);
        talk
    }

    fn matches_picture(talk: &Talk, reference: &str) -> bool {
        let palette = ThemePreset::Cosmic.palette();
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::German,
            palette: &palette,
            now: Local.with_ymd_and_hms(2031, 1, 1, 12, 0, 0).unwrap(),
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(&talk.state, ctx).map(|message: Message| message),
        );
        simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(reference)
            .unwrap()
    }

    #[test]
    fn the_card_with_the_suggested_text() {
        let mut talk = started();
        talk.model.push_draft(Ok(
            "Guten Tag Herr Petersen,\n\nvielen Dank für das unterschriebene Angebot. Den Start der Wartung bestätige ich Ihnen gern für Montag, 04.01.2027. Die Auftragsbestätigung liegt bei.\n\nViele Grüße\nIhr Wartungsteam",
        ));
        talk.type_text(
            "Bestätig Petersen den Start am 04.01., die Auftragsbestätigung hängt schon dran.",
        );
        assert!(matches_picture(&talk, "tests/snapshots/mail-draft-card"));
    }

    #[test]
    fn the_question_for_the_missing_model() {
        let mut talk = started();
        talk.model.set_status(LocalModelStatus::NotDownloaded);
        talk.type_text(
            "Bestätig Petersen den Start am 04.01., die Auftragsbestätigung hängt schon dran.",
        );
        assert!(matches_picture(
            &talk,
            "tests/snapshots/mail-draft-no-model"
        ));
    }
}
