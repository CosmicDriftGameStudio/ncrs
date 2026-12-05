//! The pages and dialogs of filing from mail, rendered headless at the size of
//! a real window with a dense list: the page with its mailbox sources and the
//! stage of the rules, the dialog of a mailbox, the rule with mail conditions,
//! the question before an early automatic rule and the question Hermes asks.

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
    use std::path::{Path, PathBuf};

    use iced::widget::container;
    use iced::{Element, Length, Size};
    use iced_test::Simulator;
    use ncrs_config::config::{Filing, MailSourceSetting, SourceSetting, TargetSetting};
    use ncrs_config::file_list_tags::FileListTags;
    use ncrs_config::palette::ThemePreset;
    use ncrs_filing::rules_work::{ListedRule, RulesLoad};
    use ncrs_hermes_ui::automatic_ask::AutomaticAsk;
    use ncrs_hermes_ui::message::RuleFormMessage;
    use ncrs_hermes_ui::rule_form::RuleForm;
    use ncrs_hermes_ui::rules_page::RulesPage;
    use ncrs_hermes_ui::sorting_page::{SortingPage, SourceFacts, SourceState};
    use ncrs_hermes_ui::source_dialog::{
        MailAccountChoice, SourceDialog, SourceDialogKind, SourceMedium,
    };
    use ncrs_hermes_ui::{dialogs, page_content, Hermes, HermesPage, Message, ViewCtx};
    use ncrs_i18n::Language;
    use ncrs_index::{
        Condition, ConditionKind, Index, Rule, RuleConditions, RuleId, RuleMail, RuleOrigin,
        RuleSpec, RuleStage, TargetId,
    };
    use ncrs_intake::{
        LocationTransfer, MailSortSource, OnNoText, OnSeveralTargets, SortSource, SortTarget,
    };
    use ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);
    const HOME: &str = "/home/anna";
    const TARGETS: [(&str, &str, &str); 7] = [
        ("documents", "Documents", "Documents"),
        ("company", "Company", "Company/Receipts"),
        ("family", "Family", "Family"),
        ("tax", "Tax", "Documents/Tax"),
        ("insurance", "Insurance", "Documents/Insurance"),
        ("bank", "Bank", "Documents/Bank"),
        ("school", "School", "Family/School"),
    ];

    fn id(name: &str) -> TargetId {
        TargetId::new(name).unwrap()
    }

    fn home(below: &str) -> PathBuf {
        Path::new(HOME).join(below)
    }

    fn folder_source(folder: &str, targets: &[&str]) -> SourceSetting {
        SourceSetting {
            source: SortSource {
                path: home(folder),
                include: "*.pdf".to_owned(),
                exclude: String::new(),
                targets: targets.iter().map(|name| id(name)).collect(),
                watch: true,
                transfer: LocationTransfer::Move,
                no_text: OnNoText::Ask,
                several: OnSeveralTargets::Ask,
                own_volume: Some(false),
            },
            paused: None,
        }
    }

    fn mail_source(
        account: &str,
        folder: &str,
        include: &str,
        targets: &[&str],
    ) -> MailSourceSetting {
        MailSourceSetting {
            source: MailSortSource {
                account: account.to_owned(),
                folder: folder.to_owned(),
                include: include.to_owned(),
                exclude: "logo*;signature*".to_owned(),
                targets: targets.iter().map(|name| id(name)).collect(),
                watch: true,
            },
            paused: None,
        }
    }

    fn filing() -> Filing {
        Filing {
            enabled: true,
            targets: TARGETS
                .iter()
                .map(|(name, shown, below)| TargetSetting {
                    target: SortTarget {
                        id: id(name),
                        name: (*shown).to_owned(),
                        path: home(below),
                        own_volume: Some(false),
                    },
                    paused: None,
                })
                .collect(),
            sources: vec![
                folder_source("Downloads", &["documents", "company"]),
                folder_source("Scans", &["documents", "tax"]),
            ],
            mail_sources: vec![
                mail_source("work", "Invoices", "*.pdf", &["company", "tax"]),
                mail_source("home", "INBOX", "*.pdf;*.jpg", &["documents", "insurance"]),
                mail_source("school", "Letters", "", &["school", "family"]),
            ],
            ..Filing::default()
        }
    }

    fn accounts() -> Vec<MailAccountChoice> {
        vec![
            MailAccountChoice {
                id: "work".to_owned(),
                name: "Work".to_owned(),
                folders: vec![
                    "INBOX".to_owned(),
                    "Invoices".to_owned(),
                    "Filed".to_owned(),
                ],
            },
            MailAccountChoice {
                id: "home".to_owned(),
                name: "Home".to_owned(),
                folders: Vec::new(),
            },
            MailAccountChoice {
                id: "school".to_owned(),
                name: "Parents' association".to_owned(),
                folders: vec!["INBOX".to_owned(), "Letters".to_owned()],
            },
        ]
    }

    fn rule_ids(count: usize) -> Vec<RuleId> {
        let dir = tempfile::TempDir::new().unwrap();
        let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        let spec = rule_spec("probe", vec![Condition::new(ConditionKind::Word, "probe")]);
        std::iter::repeat_with(|| index.create_rule(&spec).unwrap())
            .take(count)
            .collect()
    }

    fn rule_spec(name: &str, conditions: Vec<Condition>) -> RuleSpec {
        RuleSpec {
            name: Some(name.to_owned()),
            conditions: RuleConditions::all_of(conditions),
            extract_number: None,
            extract_date: None,
            extract_amount: None,
            kind: None,
            tags: BTreeSet::new(),
            filing_pattern: "{year}/{sender}".to_owned(),
            confirmed: true,
            enabled: true,
        }
    }

    /// What a rule reads, in the order the rules are listed.
    fn conditions_of(at: usize) -> Vec<Condition> {
        match at % 6 {
            0 => vec![
                Condition::new(ConditionKind::MailFrom, "billing@telekom.example"),
                Condition::new(ConditionKind::AttachmentName, "invoice*"),
            ],
            1 => vec![Condition::new(ConditionKind::Subject, "Your statement")],
            2 => vec![
                Condition::new(ConditionKind::Account, "work"),
                Condition::new(ConditionKind::MailFolder, "Invoices"),
            ],
            3 => vec![Condition::new(ConditionKind::Word, "insurance")],
            4 => vec![Condition::new(ConditionKind::Sender, "Finanzamt")],
            _ => vec![
                Condition::new(ConditionKind::MailFrom, "school.example"),
                Condition::new(ConditionKind::Subject, "Parents evening"),
            ],
        }
    }

    /// Twelve rules in three targets, with stages from "OK 0 of 3" to automatic.
    fn rules() -> (Vec<ListedRule>, Vec<(RuleId, RuleMail)>) {
        let layout: [(&str, usize); 3] = [("documents", 5), ("company", 4), ("tax", 3)];
        let mut unused_ids = rule_ids(12).into_iter();
        let mut listed = Vec::new();
        let mut mails = Vec::new();
        for (target_name, count) in layout {
            for _ in 0..count {
                let global_index = listed.len();
                let rule_id = unused_ids.next().unwrap();
                listed.push(ListedRule {
                    rule: Rule {
                        id: rule_id,
                        position: i64::try_from(global_index).unwrap() + 1,
                        origin: RuleOrigin::Hand,
                        target: id(target_name),
                        spec: rule_spec(
                            &format!("Rule {}", global_index + 1),
                            conditions_of(global_index),
                        ),
                    },
                    global_index,
                    hits: u64::try_from(global_index).unwrap() * 4,
                });
                let mail = match global_index % 4 {
                    0 => RuleMail::default(),
                    1 => RuleMail {
                        move_to_folder: Some("Filed".to_owned()),
                        stage: RuleStage::WithOk,
                        unchanged_oks: 2,
                    },
                    2 => RuleMail {
                        move_to_folder: Some("Archive/2026".to_owned()),
                        stage: RuleStage::Automatic,
                        unchanged_oks: 5,
                    },
                    _ => RuleMail {
                        move_to_folder: None,
                        stage: RuleStage::WithOk,
                        unchanged_oks: 1,
                    },
                };
                mails.push((rule_id, mail));
            }
        }
        (listed, mails)
    }

    fn rules_page() -> RulesPage {
        let (listed, mails) = rules();
        let mut page = RulesPage::new();
        page.loaded(RulesLoad { rules: listed });
        page.set_mails(mails);
        page
    }

    fn page() -> Hermes {
        let filing = filing();
        Hermes {
            sorting: Some(SortingPage {
                states: vec![SourceState::Ready { questions: 0 }; filing.sources.len()],
                accounts: accounts(),
                facts: vec![
                    SourceFacts {
                        account: "work".to_owned(),
                        mails: 2876,
                        since_day: Some("27.11.2024".to_owned()),
                        new_mails: 14,
                        ..SourceFacts::default()
                    },
                    SourceFacts {
                        account: "home".to_owned(),
                        mails: 204,
                        since_day: Some("03.02.2025".to_owned()),
                        new_mails: 0,
                        ..SourceFacts::default()
                    },
                ],
                ..SortingPage::default()
            }),
            filing_config: filing,
            rules: Some(rules_page()),
            ..Hermes::default()
        }
    }

    fn mailbox_dialog() -> Hermes {
        let filing = filing();
        let mut dialog = SourceDialog::new(SourceDialogKind::Watched, None, &filing);
        dialog.refresh_accounts(accounts());
        dialog.set_medium(SourceMedium::Mailbox);
        dialog.choose_account(Some("work".to_owned()));
        dialog.mail_folder = "Invoices".to_owned();
        dialog.include = "*.pdf".to_owned();
        dialog.exclude = "logo*".to_owned();
        dialog.toggle_target(&id("company"));
        dialog.toggle_target(&id("tax"));
        Hermes {
            filing_config: filing,
            source_dialog: Some(dialog),
            ..Hermes::default()
        }
    }

    /// The first rule that reads mail, opened to change.
    fn rule_form_hermes(form_edit: impl FnOnce(&mut RuleForm)) -> Hermes {
        let mut page = rules_page();
        page.begin_edit(0);
        if let Some(form) = page.form_mut() {
            form_edit(form);
        }
        Hermes {
            filing_config: filing(),
            rules: Some(page),
            ..Hermes::default()
        }
    }

    fn picture_in(hermes: &Hermes, lang: Language, name: &str) {
        let palette = ThemePreset::Cosmic.palette();
        let tags = FileListTags::default();
        let ctx = ViewCtx {
            lang,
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
                    HermesPage::Sorting,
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
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            shown,
        );
        let matches = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}"))
            .unwrap();
        assert!(matches, "the picture differs from {name}");
    }

    fn picture(hermes: &Hermes, name: &str) {
        picture_in(hermes, Language::German, name);
    }

    #[test]
    fn the_page_with_mailbox_sources_and_the_stage_of_the_rules_picture() {
        picture(&page(), "mail-sorting-page");
    }

    #[test]
    fn the_page_with_mailbox_sources_in_english_picture() {
        picture_in(&page(), Language::English, "mail-sorting-page-en");
    }

    #[test]
    fn the_source_dialog_of_a_mailbox_picture() {
        picture(&mailbox_dialog(), "mail-source-dialog");
    }

    #[test]
    fn the_rule_dialog_with_mail_conditions_and_a_stage_picture() {
        let hermes = rule_form_hermes(|form| {
            form.update(RuleFormMessage::MailMoveTo("Filed".to_owned()));
        });
        picture(&hermes, "mail-rule-dialog");
    }

    #[test]
    fn the_confirm_dialog_of_a_proposed_mail_rule_with_its_dry_run_picture() {
        use chrono::NaiveDate;
        use ncrs_filing::sorting::{MailTry, PlannedFile, TriedMail};
        use ncrs_hermes_ui::condition_editor::{ConditionEditor, NEW_CONDITION_KINDS};
        use ncrs_hermes_ui::rule_form::MailProposal;
        use ncrs_index::{Condition, ConditionKind, RuleConditions};

        let conditions = RuleConditions::all_of(vec![
            Condition::new(ConditionKind::MailFrom, "praxis@albers.example"),
            Condition::new(ConditionKind::Account, "privat"),
            Condition::new(ConditionKind::Substring, "Termin"),
        ]);
        let tried_file = |name: &str| PlannedFile {
            file: home(&format!("Documents/Gesundheit/{name}")),
            already_there: false,
            target_name: "Gesundheit".to_owned(),
            target_folder: home("Documents/Gesundheit"),
        };
        let mail = |day: u32, month: u32, subject: &str, file: &str| TriedMail {
            subject: subject.to_owned(),
            sent_at: NaiveDate::from_ymd_opt(2026, month, day),
            files: vec![tried_file(file)],
        };
        let hermes = rule_form_hermes(|form| {
            form.update(RuleFormMessage::Name(
                "Praxis Dr. Albers Termine".to_owned(),
            ));
            form.update(RuleFormMessage::MailMoveTo("Arzt".to_owned()));
            form.conditions = ConditionEditor::new(conditions.clone(), &NEW_CONDITION_KINDS, true);
            form.mail_proposal = Some(MailProposal {
                account: "privat".to_owned(),
                account_label: "Privat".to_owned(),
                sender_name: "Praxis Dr. Albers".to_owned(),
                before: rule_spec(
                    "Praxis Dr. Albers",
                    vec![
                        Condition::new(ConditionKind::MailFrom, "praxis@albers.example"),
                        Condition::new(ConditionKind::Account, "privat"),
                    ],
                ),
            });
            form.mail_try = Some(Ok(MailTry {
                mails: vec![
                    mail(
                        14,
                        10,
                        "Terminbestätigung 22.10.",
                        "2026/2026-10-14 Praxis Albers.pdf",
                    ),
                    mail(
                        2,
                        9,
                        "Ihr Termin am 09.09.",
                        "2025/2025-09-02 Praxis Albers.pdf",
                    ),
                    mail(
                        11,
                        6,
                        "Terminerinnerung",
                        "2026/2026-06-11 Praxis Albers.pdf",
                    ),
                    mail(
                        3,
                        5,
                        "Terminverschiebung",
                        "2026/2026-05-03 Praxis Albers.pdf",
                    ),
                    mail(
                        20,
                        3,
                        "Ihr Termin am 25.03.",
                        "2026/2026-03-20 Praxis Albers.pdf",
                    ),
                ],
                before: 8,
                lying: 5,
                before_lying: 5,
            }));
        });
        picture(&hermes, "mail-learn-confirm");
    }

    #[test]
    fn the_question_before_an_early_automatic_rule_picture() {
        let hermes = rule_form_hermes(|form| {
            form.update(RuleFormMessage::SetStage(RuleStage::Automatic));
            assert!(form.confirming_automatic);
        });
        picture(&hermes, "mail-rule-automatic-confirm");
    }

    #[test]
    fn the_question_whether_a_rule_may_run_by_itself_picture() {
        let mut hermes = page();
        let rule = hermes.rules.as_ref().unwrap().rows()[1].rule.id;
        hermes.automatic.push(AutomaticAsk { rule, oks: 3 });
        picture(&hermes, "mail-ask-automatic");
    }
}
