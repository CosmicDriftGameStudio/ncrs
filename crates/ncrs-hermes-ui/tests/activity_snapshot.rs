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
    use ncrs_config::config::{Filing, SourceSetting};
    use ncrs_config::file_list_tags::FileListTags;
    use ncrs_config::palette::ThemePreset;
    use ncrs_filing::filing::{
        ActivityBatch, ActivityMail, ActivityMailMove, ActivityRuleStage, ActivityUndo, AskedRule,
        MailRun, UndoneFiling,
    };
    use ncrs_hermes_ui::activity_page::{ActivityPage, ActivityView};
    use ncrs_hermes_ui::automatic_ask::AutomaticAsk;
    use ncrs_hermes_ui::filing_status::SourceQuestions;
    use ncrs_hermes_ui::ui::activity::Entry;
    use ncrs_hermes_ui::{dialogs, page_content, Hermes, HermesPage, Message, ViewCtx};
    use ncrs_i18n::Language;
    use ncrs_index::{
        BatchId, BatchKind, Condition, ConditionKind, DocumentId, Index, RuleConditions, RuleId,
        RuleMail, RuleSpec, RuleStage,
    };
    use ncrs_intake::{LocationTransfer, OnNoText, OnSeveralTargets, SortSource};
    use ncrs_pipeline::{RunnerState, Snapshot};
    use ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH;
    use ncrs_ui_kit::setting_rows::RowFocus;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use std::collections::BTreeSet;

    const WINDOW: Size = Size::new(1740.0, 1130.0);
    const HOME: &str = "/home/anna";
    const DAY: i64 = 86_400;
    const NOW: i64 = 1_790_000_000;
    const ACCOUNTS: [(&str, &str); 3] = [("p", "Privat"), ("g", "Gmail"), ("f", "Firma")];
    const SENDERS: [&str; 6] = [
        "Stadtwerke Nord",
        "Telekom",
        "Sparkasse",
        "Vodafone",
        "Allianz",
        "Deutsche Bahn",
    ];
    const SUBJECTS: [&str; 6] = [
        "Abschlag Dezember",
        "Auftragsbestaetigung MagentaZuhause",
        "Kontoauszug November",
        "Rechnung November",
        "Versicherungsschein",
        "Fahrkarte Hamburg",
    ];

    const RULE_NAMES: [&str; 5] = [
        "Stadtwerke Nord",
        "Sparkasse",
        "Deutsche Bahn",
        "Telekom",
        "Vodafone",
    ];

    /// The `n`th id (from 1) an index hands out.
    fn rule_id(n: i64) -> RuleId {
        let dir = tempfile::TempDir::new().unwrap();
        let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        let spec = RuleSpec {
            name: Some("probe".to_owned()),
            conditions: RuleConditions::all_of(vec![Condition::new(ConditionKind::Word, "probe")]),
            extract_number: None,
            extract_date: None,
            extract_amount: None,
            kind: None,
            tags: BTreeSet::new(),
            filing_pattern: "{year}/{sender}".to_owned(),
            confirmed: true,
            enabled: true,
        };
        let mut last = None;
        for _ in 0..n {
            last = Some(index.create_rule(&spec).unwrap());
        }
        last.unwrap()
    }

    fn rule_of_run(run: i64) -> (RuleId, String) {
        let at = (run + 3).rem_euclid(5);
        (rule_id(at + 1), RULE_NAMES[at as usize].to_owned())
    }

    fn file(name: &str) -> PathBuf {
        Path::new(HOME).join("Documents/Rechnungen/2026").join(name)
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
                    from_folder: "Posteingang".to_owned(),
                    to_folder: "Rechnungen".to_owned(),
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
            stayed_why: Vec::new(),
            name: None,
            mail: Some(MailRun {
                automatic,
                is_plan: !automatic,
                mails,
                rules: vec![rule_of_run(run)],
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
            stayed_why: Vec::new(),
            name: None,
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
        let stage = |rule_number: i64,
                     name: &str,
                     account: &str,
                     stage: RuleStage,
                     oks: u32,
                     filed_mails: u64,
                     taken_back: u64| {
            let rule = rule_id(rule_number);
            ActivityRuleStage {
                rule,
                name: name.to_owned(),
                account: Some(account.to_owned()),
                filed_mails,
                taken_back,
                spec: ncrs_index::RuleSpec {
                    name: Some(name.to_owned()),
                    conditions: ncrs_index::RuleConditions::all_of(vec![
                        ncrs_index::Condition::new(
                            ncrs_index::ConditionKind::MailFrom,
                            format!("{}.de", name.to_lowercase().replace(' ', "-")),
                        ),
                    ]),
                    filing_pattern: "Rechnungen/{year}/{sender}".to_owned(),
                    ..ncrs_index::RuleSpec::default()
                },
                automatic_since: (stage == RuleStage::Automatic).then_some(1_762_300_800),
                mail: RuleMail {
                    move_to_folder: None,
                    stage,
                    unchanged_oks: oks,
                },
            }
        };
        vec![
            stage(1, "Stadtwerke Nord", "p", RuleStage::Automatic, 5, 48, 0),
            stage(2, "Sparkasse", "p", RuleStage::WithOk, 3, 21, 0),
            stage(3, "Deutsche Bahn", "g", RuleStage::WithOk, 1, 4, 0),
            stage(4, "Telekom", "p", RuleStage::WithOk, 2, 12, 1),
            stage(5, "Vodafone", "f", RuleStage::WithOk, 2, 7, 0),
        ]
    }

    fn watched(folder: &str) -> SourceSetting {
        SourceSetting {
            source: SortSource {
                path: Path::new(HOME).join(folder),
                include: String::new(),
                exclude: String::new(),
                targets: Vec::new(),
                watch: true,
                transfer: LocationTransfer::default(),
                no_text: OnNoText::default(),
                several: OnSeveralTargets::default(),
                own_volume: None,
            },
            paused: None,
        }
    }

    fn page(step: impl FnOnce(&mut ActivityPage)) -> Hermes {
        let mut page = ActivityPage::new()
            .in_utc()
            .with_now(std::time::UNIX_EPOCH + std::time::Duration::from_secs(NOW as u64))
            .with_accounts(
                ACCOUNTS
                    .iter()
                    .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
                    .collect(),
            );
        page.loaded(batches());
        page.set_stages(stages());
        page.set_mail_planned(6);
        page.set_mailbox_trouble(vec!["Firma: Passwort abgelehnt".to_owned()]);
        step(&mut page);
        let mut hermes = Hermes {
            activity: Some(page),
            filing_config: Filing {
                sources: ["Downloads", "Documents"].map(watched).into(),
                ..Filing::default()
            },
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

    /// `on` is the row of the list the cursor stands on; its detail is on the picture.
    fn picture(hermes: &Hermes, name: &str, on: Entry) {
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
            ocr_models_present: false,
            system_reads_scans: false,
        };
        let shown: Element<'_, Message> = match dialogs(hermes, &ctx).pop() {
            Some(dialog) => container(dialog).center(Length::Fill).into(),
            None => container(
                container(page_content(
                    hermes,
                    HermesPage::Activity,
                    &ctx,
                    ncrs_hermes_ui::activity_entry_row(hermes, &on, &ctx).map(|row| RowFocus {
                        row,
                        open: None,
                        button: 0,
                    }),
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
            &page(|_| {}),
            "activity-mail-runs",
            Entry::Run(BatchId::from_number(8)),
        );
    }

    #[test]
    fn the_question_before_an_undo_picture() {
        picture(
            &page(|page| page.ask_undo(BatchId::from_number(8))),
            "activity-undo-question",
            Entry::Run(BatchId::from_number(8)),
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
                    stayed: vec![file("Abschlag Dezember-0.pdf")],
                    undone_mails: Vec::new(),
                    ask_rules: Vec::new(),
                });
            }),
            "activity-undo-result",
            Entry::Run(BatchId::from_number(8)),
        );
    }

    #[test]
    fn the_question_before_one_mail_is_taken_back_picture() {
        picture(
            &page(|page| {
                page.ask_undo_mail(BatchId::from_number(8), DocumentId::from_number(801));
            }),
            "activity-undo-mail-question",
            Entry::Run(BatchId::from_number(8)),
        );
    }

    #[test]
    fn the_question_whether_a_rule_may_run_by_itself_picture() {
        let mut hermes = page(|page| page.switch_view(ActivityView::Rules));
        hermes.automatic.push(AutomaticAsk {
            rule: rule_id(2),
            oks: 3,
        });
        picture(&hermes, "activity-automatic-ask", Entry::Rule(rule_id(2)));
    }

    #[test]
    fn the_question_before_a_rule_was_confirmed_often_enough_picture() {
        let mut hermes = page(|page| page.switch_view(ActivityView::Rules));
        hermes.automatic.push(AutomaticAsk {
            rule: rule_id(3),
            oks: 1,
        });
        picture(
            &hermes,
            "activity-automatic-ask-early",
            Entry::Rule(rule_id(3)),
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
                    undone_mails: Vec::new(),
                    ask_rules: vec![AskedRule {
                        rule: rule_id(4),
                        name: "Telekom".to_owned(),
                        filed: Some(UndoneFiling {
                            at: NOW - 86_400,
                            subject: "Auftragsbestaetigung MagentaZuhause".to_owned(),
                            file: Some(file("Telekom Auftragsbestaetigung.pdf")),
                            kind: None,
                        }),
                    }],
                });
            }),
            "activity-rule-question",
            Entry::RuleQuestion,
        );
    }
}
