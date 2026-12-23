//! The dialog "Regeln vorschlagen" for mail, rendered headless at the size of
//! a real window with 3 accounts, 4 new proposals, 9 taken and 4 turned down.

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
    use std::collections::BTreeSet;

    use chrono::{NaiveDate, TimeZone as _, Utc};
    use iced::{Element, Size};
    use iced_test::Simulator;
    use ncrs_config::palette::Palette;
    use ncrs_filing::sorting::{
        MailExample, MailMisfit, MailSuggestion, MailSuggestions, MisfitReason, ModelNote,
    };
    use ncrs_hermes_ui::suggest::{Found, MailTab, Suggest, SuggestFor};
    use ncrs_hermes_ui::ui::mail_suggest::dialog;
    use ncrs_hermes_ui::Message;
    use ncrs_i18n::Language;
    use ncrs_index::{
        Condition, ConditionKind, MailSuggestionKey, MailSuggestionRecord, MailSuggestionState,
        RuleConditions, RuleSpec, TargetId,
    };
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    /// Name, account id, sender address, target, pattern, folder afterwards,
    /// mails that lie so, all mails.
    type Sender = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
        u32,
        u32,
    );
    const SENDERS: [Sender; 8] = [
        (
            "Amazon.de Bestellungen",
            "gmail",
            "bestellung@amazon.example",
            "T1 Rechnungen",
            "{year}/{date} {sender} {kind} {number}.pdf",
            Some("Bestellungen"),
            48,
            50,
        ),
        (
            "Praxis Dr. Albers",
            "privat",
            "empfang@praxis-albers.example",
            "T4 Gesundheit",
            "{year}/{date} {sender} {kind}.pdf",
            None,
            5,
            8,
        ),
        (
            "Hausverwaltung Kühn",
            "privat",
            "info@hv-kuehn.example",
            "T6 Wohnung",
            "{year}/{date} {sender} {kind}.pdf",
            None,
            17,
            20,
        ),
        (
            "heise Newsletter",
            "privat",
            "newsletter@heise.example",
            "T1 Rechnungen",
            "{year}/{date} {sender}.pdf",
            Some("Papierkorb"),
            61,
            64,
        ),
        (
            "Booking.com Buchungen",
            "gmail",
            "buchung@booking.example",
            "T5 Reisen",
            "{year}/{date} {sender}.pdf",
            None,
            9,
            9,
        ),
        (
            "IKEA Rechnungen",
            "gmail",
            "rechnung@ikea.example",
            "T1 Rechnungen",
            "{year}/{date} {sender}.pdf",
            None,
            9,
            9,
        ),
        (
            "ADAC Beiträge",
            "privat",
            "beitrag@adac.example",
            "T3 Versicherung",
            "{year}/{date} {sender}.pdf",
            None,
            9,
            9,
        ),
        (
            "Lohnabrechnung",
            "privat",
            "lohn@firma.example",
            "T2 Kontoauszüge",
            "{year}/{date} {sender}.pdf",
            None,
            9,
            9,
        ),
    ];

    fn key(at: usize) -> MailSuggestionKey {
        MailSuggestionKey {
            account: SENDERS[at].1.to_owned(),
            sender: SENDERS[at].2.to_owned(),
        }
    }

    fn example(year: i32, month: u32, day: u32, subject: &str, folder: &str) -> MailExample {
        MailExample {
            sent_at: NaiveDate::from_ymd_opt(year, month, day),
            subject: subject.to_owned(),
            folder: folder.to_owned(),
        }
    }

    fn suggestion(at: usize) -> MailSuggestion {
        let (name, _, address, target, pattern, move_to, matching, total) = SENDERS[at];
        MailSuggestion {
            spec: RuleSpec {
                name: Some(name.to_owned()),
                conditions: RuleConditions::all_of(vec![
                    Condition::new(ConditionKind::MailFrom, address),
                    Condition::new(ConditionKind::Account, key(at).account),
                ]),
                extract_number: None,
                extract_date: None,
                extract_amount: None,
                kind: None,
                tags: BTreeSet::new(),
                filing_pattern: pattern.to_owned(),
                confirmed: false,
                enabled: true,
            },
            sender_name: name.to_owned(),
            name: name.to_owned(),
            target: TargetId::new(&target.split(' ').next().unwrap().to_lowercase()).unwrap(),
            move_to_folder: move_to.map(str::to_owned),
            example: None,
            filed_in: vec![format!("{}/2026", target.split_once(' ').unwrap().1)],
            matching,
            total,
            examples: vec![
                example(2026, 11, 21, "Ihre Bestellung 302-4471", "/Rechnungen/2026"),
                example(2026, 11, 8, "Ihre Bestellung 302-9915", "/Rechnungen/2026"),
                example(2026, 10, 17, "Ihre Bestellung 302-1180", "/Rechnungen/2026"),
                example(2025, 12, 12, "Ihre Bestellung 302-6604", "/Rechnungen/2025"),
            ],
            misfits: vec![
                MailMisfit {
                    mail: example(2026, 8, 3, "Ihre Rücksendung …", "Posteingang"),
                    reason: MisfitReason::NoAttachment,
                },
                MailMisfit {
                    mail: example(2025, 2, 14, "Neue Anmeldung bei …", "Posteingang"),
                    reason: MisfitReason::NoAttachment,
                },
            ],
            key: key(at),
        }
    }

    fn decided(at: usize, day: u32) -> MailSuggestionRecord {
        MailSuggestionRecord {
            state: MailSuggestionState::Taken,
            key: key(at),
            name: SENDERS[at].0.to_owned(),
            rule: None,
            decided_at: Utc.with_ymd_and_hms(2026, 11, day, 9, 0, 0).unwrap(),
        }
    }

    fn found() -> MailSuggestions {
        MailSuggestions {
            fresh: (0..4).map(suggestion).collect(),
            taken: (0..8)
                .map(|at| decided(at % 4, 10 + u32::try_from(at).unwrap()))
                .collect(),
            dismissed: (4..8).map(|at| decided(at, 12)).collect(),
            accounts: 3,
            mails_read: 5720,
            learned_since: NaiveDate::from_ymd_opt(2026, 10, 2),
            rules_existing: 11,
            model: ModelNote::Used,
        }
    }

    fn open(tab: MailTab) -> Suggest {
        let mut state = Suggest::new(SuggestFor::Mail, 0);
        state.loaded(Found::Mail(Box::new(found())));
        state.mail_tab = tab;
        state.account_names = vec![
            ("privat".to_owned(), "Privat".to_owned()),
            ("gmail".to_owned(), "Gmail".to_owned()),
            ("firma".to_owned(), "Firma".to_owned()),
        ];
        state
    }

    fn picture_of(name: &str, state: &Suggest, lang: Language) {
        let named = |id: &TargetId| {
            SENDERS
                .iter()
                .map(|sender| sender.3)
                .find(|label| label.to_lowercase().starts_with(id.as_str()))
                .unwrap_or("?")
                .to_owned()
        };
        let palette = Palette::default();
        let view: Element<'_, Message> = dialog(state, &named, WINDOW, lang, &palette);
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
    fn the_new_proposals_with_the_reasoning_of_the_first() {
        picture_of("mail-suggest-new", &open(MailTab::New), Language::German);
    }

    #[test]
    fn the_taken_rules() {
        picture_of(
            "mail-suggest-taken",
            &open(MailTab::Taken),
            Language::German,
        );
    }

    #[test]
    fn the_turned_down_senders() {
        picture_of(
            "mail-suggest-dismissed",
            &open(MailTab::Dismissed),
            Language::German,
        );
    }

    #[test]
    fn the_question_before_a_rule_that_deletes_mail_is_taken() {
        let mut state = open(MailTab::New);
        state.ticks = vec![true, false, true, true];
        state.cursor = 3;
        assert!(matches!(
            state.mail_take(),
            ncrs_hermes_ui::suggest::MailTake::AskFirst
        ));
        picture_of("mail-suggest-delete-question", &state, Language::German);
    }
}
