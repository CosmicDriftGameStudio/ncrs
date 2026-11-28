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
        MailDecided, MailExample, MailMisfit, MailSuggestion, MailSuggestions, MisfitReason,
        ModelNote,
    };
    use ncrs_hermes_ui::suggest::{Found, MailTab, Suggest, SuggestFor};
    use ncrs_hermes_ui::ui::mail_suggest::dialog;
    use ncrs_hermes_ui::Message;
    use ncrs_i18n::Language;
    use ncrs_index::{
        Condition, ConditionKind, MailSuggestionKey, RuleConditions, RuleSpec, TargetId,
    };
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);
    const ACCOUNTS: [&str; 3] = [
        "anna@privat.example",
        "anna@arbeit.example",
        "familie@web.example",
    ];
    const SENDERS: [(&str, &str, &str, &str, &str); 9] = [
        (
            "Stadtwerke Muster",
            "service@stadtwerke-muster.example",
            "Wohnung/Energie",
            "Wohnung/Energie/{year}/{year}{month}{day}_{kind}.pdf",
            "Belege",
        ),
        (
            "Muster-Kita",
            "verwaltung@muster-kita.example",
            "Kita",
            "Kita/{year}/{year}{month}{day}_{kind}.pdf",
            "Kita",
        ),
        (
            "Praxis Beispiel",
            "empfang@praxis-beispiel.example",
            "Gesundheit",
            "Gesundheit/{year}/{year}{month}{day}_{sender}.pdf",
            "Belege",
        ),
        (
            "Elektro Beispiel",
            "rechnung@elektro-beispiel.example",
            "Garantie",
            "Garantie/{year}/{year}{month}{day}_{sender}.pdf",
            "Belege",
        ),
        (
            "Turnverein Muster",
            "kasse@turnverein-muster.example",
            "Verein",
            "Verein/{year}/{year}{month}{day}_{kind}.pdf",
            "Verein",
        ),
        (
            "Reisebüro Muster",
            "buchung@reisebuero-muster.example",
            "Urlaub",
            "Urlaub/{year}/{year}{month}{day}_{sender}.pdf",
            "Reisen",
        ),
        (
            "Beispiel AG",
            "police@beispiel-ag.example",
            "Versicherung",
            "Versicherung/{year}/{year}{month}{day}_{kind}.pdf",
            "Belege",
        ),
        (
            "Schule Muster",
            "sekretariat@schule-muster.example",
            "Schule",
            "Schule/{year}/{year}{month}{day}_{kind}.pdf",
            "Schule",
        ),
        (
            "Bank Muster",
            "kontoauszug@bank-muster.example",
            "Bank",
            "Bank/{year}/{year}{month}{day}_{kind}.pdf",
            "Belege",
        ),
    ];

    fn key(at: usize) -> MailSuggestionKey {
        MailSuggestionKey {
            account: ACCOUNTS[at % ACCOUNTS.len()].to_owned(),
            sender: SENDERS[at].1.to_owned(),
        }
    }

    fn example(day: u32, subject: &str, folder: &str) -> MailExample {
        MailExample {
            sent_at: NaiveDate::from_ymd_opt(2026, 7, day),
            subject: subject.to_owned(),
            folder: folder.to_owned(),
        }
    }

    fn suggestion(at: usize) -> MailSuggestion {
        let (name, address, folder, pattern, move_to) = SENDERS[at];
        let key = key(at);
        MailSuggestion {
            spec: RuleSpec {
                name: Some(name.to_owned()),
                conditions: RuleConditions::all_of(vec![
                    Condition::new(ConditionKind::MailFrom, address),
                    Condition::new(ConditionKind::Account, key.account.clone()),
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
            target: TargetId::new("t1").unwrap(),
            move_to_folder: Some(move_to.to_owned()),
            example: Some(
                pattern
                    .replace("{year}", "2026")
                    .replace("{month}{day}", "0714"),
            ),
            filed_in: vec![format!("{folder}/2026"), format!("{folder}/2025")],
            matching: 11 - u32::try_from(at).unwrap(),
            total: 12,
            examples: vec![
                example(3, "Rechnung Juni", "Belege"),
                example(9, "Ihre Rechnung", "Belege"),
                example(14, "Rechnung Juli", "Belege"),
                example(21, "Rechnung August", "Belege"),
            ],
            misfits: vec![MailMisfit {
                mail: example(18, "Wartungstermin am Freitag", "INBOX"),
                reason: MisfitReason::NoAttachment,
            }],
            key,
        }
    }

    fn decided(at: usize) -> MailDecided {
        MailDecided {
            key: key(at),
            name: SENDERS[at].0.to_owned(),
            rule: None,
            decided_at: Utc
                .with_ymd_and_hms(2026, 7, 10 + u32::try_from(at).unwrap(), 9, 0, 0)
                .unwrap(),
        }
    }

    fn found() -> MailSuggestions {
        MailSuggestions {
            fresh: (0..4).map(suggestion).collect(),
            taken: (0..9).map(decided).collect(),
            dismissed: (4..8).map(decided).collect(),
            accounts: 3,
            mails_read: 1204,
            learned_since: NaiveDate::from_ymd_opt(2026, 3, 2),
            rules_existing: 14,
            model: ModelNote::Used,
        }
    }

    fn picture(name: &str, tab: MailTab, lang: Language) {
        let mut state = Suggest::new(SuggestFor::Mail, 0);
        state.loaded(Found::Mail(Box::new(found())));
        state.mail_tab = tab;
        let named = |_: &TargetId| "T1 Dokumente".to_owned();
        let palette = Palette::default();
        let view: Element<'_, Message> = dialog(&state, &named, WINDOW, lang, &palette);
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
        picture("mail-suggest-new", MailTab::New, Language::German);
    }

    #[test]
    fn the_taken_rules() {
        picture("mail-suggest-taken", MailTab::Taken, Language::German);
    }

    #[test]
    fn the_turned_down_senders() {
        picture(
            "mail-suggest-dismissed",
            MailTab::Dismissed,
            Language::German,
        );
    }
}
