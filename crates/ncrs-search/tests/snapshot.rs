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
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;

    use chrono::{TimeZone as _, Utc};
    use iced::Size;
    use iced_test::Simulator;
    use ncrs_i18n::Language;
    use ncrs_index::{
        DocumentId, KindCatalog, MailHit, MailRecognised, Origin, SNIPPET_MARK_END,
        SNIPPET_MARK_START,
    };
    use ncrs_search::engine::{LineMatch, SearchTotals};
    use ncrs_search::filters::SearchFilters;
    use ncrs_search::view_state::{FileResult, SearchView, UNNUMBERED_LINE};
    use ncrs_search::{view, SearchMessage, TogglePress, ToggleShortcuts, ViewCtx};
    use ncrs_ui_kit::layout;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    fn file(name: &str, folder: &str, snippet: &str) -> FileResult {
        let start = snippet.find("rent").unwrap();
        FileResult {
            path: PathBuf::from(format!("/Users/marc/{folder}/{name}")),
            is_dir: false,
            lines: vec![LineMatch {
                number: UNNUMBERED_LINE,
                text: snippet.to_owned(),
                ranges: std::iter::once(start..start + 4).collect(),
            }],
            size: 48_000,
            modified: None,
        }
    }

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
            snippet: Some(format!(
                "Please transfer the {SNIPPET_MARK_START}rent{SNIPPET_MARK_END} for November to the usual account"
            )),
            attachment_names: vec![format!("rent-{day:02}.pdf")],
            filed_to: day.is_multiple_of(2)
                .then(|| PathBuf::from(format!("/Users/marc/Documents/Housing/rent-{day:02}.pdf"))),
            recognised: day.is_multiple_of(2).then(|| MailRecognised {
                kind: Some("Invoice".to_owned()),
                amount: None,
                date: chrono::NaiveDate::from_ymd_opt(2026, 10, day),
            }),
        }
    }

    fn crowded_search() -> SearchView {
        let mut search = SearchView::new(PathBuf::from("/Users/marc"));
        search.names = "rent".to_owned();
        search.filters = Some(SearchFilters::new(Arc::new(KindCatalog::built_in())));
        search.origin = Origin::All;
        let documents = ["Documents/Housing", "Documents/Taxes", "Downloads"];
        search.results = (1..=3)
            .map(|number| {
                file(
                    &format!("rent-{number:02}.pdf"),
                    documents.get(number % documents.len()).unwrap(),
                    "Monthly rent of the flat in Berlin, due on the first",
                )
            })
            .collect();
        search.third_line = true;
        search.totals = Some(SearchTotals {
            scanned: 4_200,
            files: 3,
            folders: 0,
            matches: 3,
            skipped: 0,
            truncated: false,
        });
        let senders = [
            "Ada Landlord <ada@example.org>",
            "Hausverwaltung Nord <post@nord.example>",
            "Bank <service@bank.example>",
        ];
        let mut hits: Vec<MailHit> = (1..=14)
            .map(|number| {
                let (account, folder) = match number % 3 {
                    0 => ("private", "Archive"),
                    1 => ("work", "INBOX"),
                    _ => ("private", "INBOX"),
                };
                mail(
                    i64::from(number),
                    account,
                    folder,
                    senders.get(number as usize % senders.len()).unwrap(),
                    &format!("Rent for November, reminder {number}"),
                    number,
                )
            })
            .collect();
        if let Some(deleted) = hits.get_mut(1) {
            deleted.gone_since = Some(Utc.with_ymd_and_hms(2026, 11, 2, 7, 0, 0).unwrap());
            deleted.snippet = None;
        }
        search.mail.ask("rent");
        search.mail.ran(hits);
        // On a mail that Hermes filed, so the cursor row shows the mark,
        // "Recognised" and the attachment.
        search.cursor = Some(6);
        search
    }

    #[test]
    fn search_mail_origin() {
        let search = crowded_search();
        assert!(search.row_count() >= 14);
        let palette = ThemePreset::Cosmic.palette();
        let rows = layout::search_visible_rows(WINDOW, 0.0, true, false, search.row_height());
        let press: TogglePress<'_> = Rc::new(|_key, _physical, _modifiers| None);
        let ctx = ViewCtx {
            lang: Language::English,
            palette: &palette,
            is_active: true,
            side_is_remote: false,
            shortcuts: ToggleShortcuts::default(),
            toggle_for_press: press,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(&search, rows, ctx).map(|message: SearchMessage| message),
        );
        assert!(simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image("tests/snapshots/search-mail-origin")
            .unwrap());
    }
}
