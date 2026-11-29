//! The activity page with mail runs, rendered headless at the size of a real
//! window with a dense journal: one run folded open, the question before an
//! undo, the result with a file that stayed and the question about a rule.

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
    use std::path::{Path, PathBuf};

    use iced::widget::container;
    use iced::{Element, Length, Size};
    use iced_test::Simulator;
    use ncrs_config::file_list_tags::FileListTags;
    use ncrs_config::palette::ThemePreset;
    use ncrs_filing::filing::{
        ActivityBatch, ActivityMail, ActivityMailMove, ActivityRuleStage, ActivityUndo, MailRun,
    };
    use ncrs_hermes_ui::activity_page::ActivityPage;
    use ncrs_hermes_ui::filing_status::SourceQuestions;
    use ncrs_hermes_ui::{dialogs, page_content, Hermes, HermesPage, Message, ViewCtx};
    use ncrs_i18n::Language;
    use ncrs_index::{BatchId, BatchKind, DocumentId, RuleId, RuleMail, RuleStage};
    use ncrs_pipeline::{RunnerState, Snapshot};
    use ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);
    const HOME: &str = "/home/anna";
    const DAY: i64 = 86_400;
    const NOW: i64 = 1_790_000_000;
    const ACCOUNTS: [(&str, &str); 3] = [("w", "Work"), ("p", "Private"), ("s", "School")];
    const SENDERS: [&str; 6] = [
        "Ada Lovelace",
        "Stadtwerke",
        "Finanzamt",
        "Dr. Weber",
        "Versicherung",
        "Schule",
    ];
    const SUBJECTS: [&str; 6] = [
        "Invoice May",
        "Jahresabrechnung",
        "Bescheid 2025",
        "Befund",
        "Police 4711",
        "Elternbrief",
    ];

    fn file(name: &str) -> PathBuf {
        Path::new(HOME).join("Documents/Mail").join(name)
    }

    fn mails(count: usize, first: i64, back: bool) -> Vec<ActivityMail> {
        (0..count)
            .map(|at| ActivityMail {
                mail: DocumentId::from_number(first + at as i64),
                sender: SENDERS[at % SENDERS.len()].to_owned(),
                subject: SUBJECTS[at % SUBJECTS.len()].to_owned(),
                account: ACCOUNTS[at % ACCOUNTS.len()].0.to_owned(),
                files: vec![file(&format!("{}-{at}.pdf", SUBJECTS[at % SUBJECTS.len()]))],
                moved: Some(ActivityMailMove {
                    from_folder: "INBOX".to_owned(),
                    to_folder: "Filed".to_owned(),
                    is_back: back,
                }),
                is_undone: back,
            })
            .collect()
    }

    fn mail_run(run: i64, days_ago: i64, automatic: bool, count: usize) -> ActivityBatch {
        let mails = mails(count, run * 100, false);
        ActivityBatch {
            kind: BatchKind::Hermes,
            run: BatchId::from_number(run),
            at: NOW - days_ago * DAY,
            undone: false,
            undone_at: None,
            moves: mails
                .iter()
                .flat_map(|mail| mail.files.iter())
                .map(|path| {
                    (
                        Path::new("/tmp/staging").join(path.file_name().unwrap()),
                        path.clone(),
                    )
                })
                .collect(),
            stayed: Vec::new(),
            mail: Some(MailRun {
                automatic,
                mails,
                rules: vec![(RuleId::unused_in(&[]), "Rechnungen".to_owned())],
            }),
        }
    }

    fn file_run(run: i64, days_ago: i64, kind: BatchKind, count: usize) -> ActivityBatch {
        ActivityBatch {
            kind,
            run: BatchId::from_number(run),
            at: NOW - days_ago * DAY,
            undone: false,
            undone_at: None,
            moves: (0..count)
                .map(|at| {
                    (
                        Path::new(HOME).join(format!("Scans/scan-{run}-{at}.pdf")),
                        Path::new(HOME).join(format!("Documents/Archiv/Scan {run}-{at}.pdf")),
                    )
                })
                .collect(),
            stayed: Vec::new(),
            mail: None,
        }
    }

    fn batches() -> Vec<ActivityBatch> {
        let mut undone = mail_run(5, 4, false, 3);
        undone.undone = true;
        undone.undone_at = Some(NOW - 3 * DAY);
        if let Some(mail) = undone.mail.as_mut() {
            mail.mails = mails(3, 500, true);
        }
        vec![
            mail_run(8, 0, true, 6),
            mail_run(7, 1, true, 4),
            file_run(6, 2, BatchKind::Hermes, 5),
            undone,
            mail_run(4, 6, false, 5),
            file_run(3, 8, BatchKind::Filing, 12),
            mail_run(2, 9, false, 2),
            file_run(1, 12, BatchKind::Reorganisation, 7),
        ]
    }

    fn stages() -> Vec<ActivityRuleStage> {
        let stage = |name: &str, stage: RuleStage, oks: u32| {
            let rule = RuleId::unused_in(&[]);
            ActivityRuleStage {
                rule,
                name: name.to_owned(),
                mail: RuleMail {
                    move_to_folder: None,
                    stage,
                    unchanged_oks: oks,
                },
            }
        };
        vec![
            stage("Stadtwerke Nord", RuleStage::Automatic, 5),
            stage("Sparkasse Kontoauszüge", RuleStage::WithOk, 3),
            stage("Deutsche Bahn", RuleStage::WithOk, 1),
            stage("Telekom", RuleStage::WithOk, 2),
        ]
    }

    fn page(step: impl FnOnce(&mut ActivityPage)) -> Hermes {
        let mut page = ActivityPage::new().in_utc().with_accounts(
            ACCOUNTS
                .iter()
                .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
                .collect(),
        );
        page.loaded(batches());
        page.set_stages(stages());
        page.set_mailbox_trouble(vec!["Work: Passwort abgelehnt".to_owned()]);
        step(&mut page);
        let mut hermes = Hermes {
            activity: Some(page),
            ..Hermes::default()
        };
        let mut snapshot = Snapshot::off();
        snapshot.state = RunnerState::Idle;
        hermes
            .filing_status
            .set_snapshot(snapshot, std::time::SystemTime::UNIX_EPOCH);
        hermes
            .filing_status
            .questions_arrived(Ok(vec![SourceQuestions {
                source: PathBuf::from(HOME).join("Downloads"),
                count: 2,
            }]));
        hermes
    }

    fn picture(hermes: &Hermes, name: &str) {
        let palette = ThemePreset::Cosmic.palette();
        let tags = FileListTags::default();
        let ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            window_size: WINDOW,
            file_list_tags: &tags,
            jobs_busy: false,
            ai_download: None,
            home: Path::new(HOME),
        };
        let shown: Element<'_, Message> = match dialogs(hermes, &ctx).pop() {
            Some(dialog) => container(dialog).center(Length::Fill).into(),
            None => container(
                container(page_content(
                    hermes,
                    HermesPage::Activity,
                    &ctx,
                    None,
                    |message| message,
                    |_, pressed| pressed,
                ))
                .max_width(SETTINGS_WIDE_PAGE_MAX_WIDTH),
            )
            .center_x(Length::Fill)
            .into(),
        };
        let matches = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            shown,
        )
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .unwrap();
        assert!(matches, "the picture differs from {name}");
    }

    #[test]
    fn the_journal_with_a_mail_run_folded_open_picture() {
        picture(
            &page(|page| page.toggle(BatchId::from_number(8))),
            "activity-mail-runs",
        );
    }

    #[test]
    fn the_question_before_an_undo_picture() {
        picture(
            &page(|page| page.ask_undo(BatchId::from_number(8))),
            "activity-undo-question",
        );
    }

    #[test]
    fn the_result_of_an_undo_with_a_file_that_stayed_picture() {
        picture(
            &page(|page| {
                page.ask_undo(BatchId::from_number(8));
                page.begin_undo();
                page.undone(&ActivityUndo {
                    undone: 5,
                    left: 1,
                    mails_moved_back: 6,
                    mails_left: Vec::new(),
                    stayed: vec![file("Invoice May-0.pdf")],
                    ask_rules: Vec::new(),
                });
            }),
            "activity-undo-result",
        );
    }

    #[test]
    fn the_question_about_a_rule_after_an_automatic_run_picture() {
        picture(
            &page(|page| {
                page.undone(&ActivityUndo {
                    undone: 6,
                    left: 0,
                    mails_moved_back: 6,
                    mails_left: Vec::new(),
                    stayed: Vec::new(),
                    ask_rules: vec![(RuleId::unused_in(&[]), "Rechnungen".to_owned())],
                });
            }),
            "activity-rule-question",
        );
    }
}
