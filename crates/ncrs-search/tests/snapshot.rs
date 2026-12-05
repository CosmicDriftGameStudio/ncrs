//! The search of files and mails together at the window size Marc works in,
//! rendered headless: the origin choice with its counts, the account and
//! mailbox filters, file rows and mail rows in one list.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

// The CI runs `ui_tests` only on macOS, where the reference images were made.
mod ui_tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;

    use chrono::{TimeZone as _, Utc};
    use iced::Size;
    use iced_test::Simulator;
    use ncrs_i18n::Language;
    use ncrs_index::{
        DocumentFields, DocumentId, FileProvenance, FileStamp, KindCatalog, MailHit, MailOrigin,
        MailRecognised, Origin, QueryHit, SNIPPET_MARK_END, SNIPPET_MARK_START,
    };
    use ncrs_search::engine::SearchTotals;
    use ncrs_search::filters::{FacetValue, SearchFilters};
    use ncrs_search::view_state::SearchView;
    use ncrs_search::{view, SearchMessage, TogglePress, ToggleShortcuts, ViewCtx};
    use ncrs_ui_kit::layout;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    fn mail(
        id: i64,
        account: &str,
        folder: &str,
        sender: &str,
        subject: &str,
        day: u32,
    ) -> MailHit {
        MailHit {
            id: DocumentId::from_number(id),
            account: account.to_owned(),
            folder: folder.to_owned(),
            sender: sender.to_owned(),
            subject: subject.to_owned(),
            sent_at: Some(Utc.with_ymd_and_hms(2026, 10, day, 9, 30, 0).unwrap()),
            gone_since: None,
            size: Some(196_000),
            tags: vec!["Rechnung".to_owned(), "Strom".to_owned()],
            snippet: Some(format!(
                "Ihr {SNIPPET_MARK_START}Abschlag{SNIPPET_MARK_END} für November wird zum 05.12. von Ihrem Konto abgebucht"
            )),
            attachment_names: vec![format!("Abschlag-{day:02}.pdf")],
            filed_to: day.is_multiple_of(2)
                .then(|| PathBuf::from(format!("/Users/marc/Documents/Rechnungen/2026/Abschlag-{day:02}.pdf"))),
            recognised: day.is_multiple_of(2).then(|| MailRecognised {
                kind: Some("Rechnung".to_owned()),
                amount: None,
                date: chrono::NaiveDate::from_ymd_opt(2026, 10, day),
            }),
        }
    }

    fn crowded_search() -> SearchView {
        let mut search = SearchView::new(PathBuf::from("/Users/marc"));
        search.names = "Abschlag".to_owned();
        search.in_files = true;
        search.query = "Abschlag".to_owned();
        search.now =
            std::time::SystemTime::from(Utc.with_ymd_and_hms(2026, 11, 29, 12, 0, 0).unwrap());
        let kinds = Arc::new(KindCatalog::built_in());
        let mut filters = SearchFilters::new(kinds);
        filters.toggle(FacetValue::Sender("Stadtwerke Nord".to_owned()));
        let documents = ["Documents/Rechnungen/2026", "Documents/Steuer", "Downloads"];
        filters.ran(
            (1..=3)
                .map(|number| QueryHit {
                    path: PathBuf::from(format!(
                        "/Users/marc/{}/Abschlag-{number:02}.pdf",
                        documents.get(number % documents.len()).unwrap()
                    )),
                    fields: DocumentFields {
                        sender: Some("Stadtwerke Nord".to_owned()),
                        kind: Some("invoice".to_owned()),
                        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 27),
                        tags: BTreeSet::from(["strom".to_owned()]),
                        ..DocumentFields::default()
                    },
                    missing: false,
                    stamp: Some(FileStamp {
                        size: 184_000,
                        mtime: std::time::SystemTime::from(
                            Utc.with_ymd_and_hms(2026, 10, 15 - 2 * number as u32, 12, 0, 0)
                                .unwrap(),
                        ),
                    }),
                    missing_since: None,
                    from_mail: (number < 3).then(|| MailOrigin {
                        sender: "Stadtwerke Nord <service@stadtwerke-nord.example>".to_owned(),
                        sent_at: Some(Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap()),
                    }),
                })
                .collect(),
        );
        search.filters = Some(filters);
        search.origin = Origin::All;
        search.mirror_index(40);
        let filed_and_mailed: Vec<FileProvenance> = search
            .results
            .iter()
            .filter(|result| !result.path.ends_with("Abschlag-03.pdf"))
            .map(|result| FileProvenance {
                path: result.path.clone(),
                from_mail: None,
                filed: true,
            })
            .collect();
        search.add_provenance(filed_and_mailed);
        let senders = [
            "Stadtwerke Nord <kundenservice@stadtwerke-nord.example>",
            "Hamburg Wasser <post@hamburgwasser.example>",
            "Sparkasse <service@sparkasse.example>",
        ];
        let mut hits: Vec<MailHit> = (1..=14)
            .map(|number| {
                let (account, folder) = match number % 3 {
                    0 => ("Privat", "Rechnungen"),
                    1 => ("Gmail", "INBOX"),
                    _ => ("Privat", "INBOX"),
                };
                mail(
                    i64::from(number),
                    account,
                    folder,
                    senders.get(number as usize % senders.len()).unwrap(),
                    &format!("Ihre Abschlagsrechnung Nr. {number}"),
                    number,
                )
            })
            .collect();
        if let Some(deleted) = hits.get_mut(1) {
            deleted.gone_since = Some(Utc.with_ymd_and_hms(2026, 11, 2, 7, 0, 0).unwrap());
            deleted.snippet = None;
        }
        search.mail.ask("Abschlag");
        search.mail_ran(hits);
        // On a mail that Hermes filed, so the cursor row shows the mark,
        // "Recognised" and the attachment.
        search.cursor = Some(6);
        search
    }
    fn matches_snapshot(search: &SearchView, name: &str) {
        let palette = ThemePreset::Cosmic.palette();
        let rows = layout::search_visible_rows(WINDOW, 0.0, true, false, search.row_height());
        let press: TogglePress<'_> = Rc::new(|_key, _physical, _modifiers| None);
        let ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            home: std::path::Path::new(""),
            is_active: true,
            side_is_remote: false,
            shortcuts: ToggleShortcuts::default(),
            toggle_for_press: press,
            mail_reading: None,
            mail_blocked: Vec::new(),
            date_format: ncrs_core::DateFormat::default(),
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(search, rows, ctx).map(|message: SearchMessage| message),
        );
        let same = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}"))
            .unwrap();
        assert!(same, "{name} differs from its reference image");
    }

    #[test]
    fn search_mail_origin() {
        let search = crowded_search();
        assert!(search.row_count() >= 14);
        matches_snapshot(&search, "search-mail-origin");
    }

    #[test]
    fn search_empty_points_to_the_accounts() {
        let mut search = crowded_search();
        search.clear_results();
        search.totals = Some(SearchTotals {
            scanned: 4_200,
            files: 0,
            folders: 0,
            matches: 0,
            skipped: 0,
            truncated: false,
        });
        search.mail.ask("Zählerwechsel");
        search.mail_ran(Vec::new());
        search.cursor = None;
        matches_snapshot(&search, "search-empty");
    }

    #[test]
    fn search_more_filters_open() {
        let mut search = crowded_search();
        search.more_requested = true;
        matches_snapshot(&search, "search-more-open");
    }

    #[test]
    fn search_invalid_pattern_box() {
        let mut search = crowded_search();
        search.clear_results();
        search.mail_ran(Vec::new());
        search.regex = true;
        search.query = "Rech(2026".to_owned();
        search.error = Some(ncrs_search::engine::SearchError::Regex(
            "regex parse error:\n    Rech(2026\n        ^\nerror: unclosed group".to_owned(),
        ));
        search.cursor = None;
        matches_snapshot(&search, "search-invalid-pattern");
    }
}
