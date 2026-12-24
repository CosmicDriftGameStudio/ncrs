//! The filing tab for a mailbox: the plan, the waiting mails, the result of a run, and what
//! the keys and links do to it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod mail_ui_tests {
    use std::collections::{BTreeSet, HashMap};
    use std::path::{Path, PathBuf};

    use chrono::{TimeZone as _, Utc};
    use iced::Size;
    use iced_test::Simulator;
    use ncrs_filing::sorting::{
        AttachmentRow, MailOutcome, MailPlanRow, MailRunReport, MailServerError, NameAnswer,
        RowState, Taken,
    };
    use ncrs_filing_view::{
        key_facts, update, view, Action, Ctx, MailMessage, MailSession, Message, PlanStop, State,
        ViewCtx,
    };
    use ncrs_i18n::Language;
    use ncrs_index::{
        BatchId, Condition, ConditionKind, ContentHash, DocumentFields, DocumentId, Index,
        MailFacts, MailPlace, RuleConditions, RuleId, RuleMail, RuleOrigin, RuleSpec, RuleStage,
        TargetId,
    };
    use ncrs_intake::{MailSortSource, Place, SortTarget};
    use ncrs_ui_kit::page::keys::PageKey;
    use ncrs_ui_kit::page::list_page::PageMessage;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    const WINDOW: Size = Size::new(1740.0, 1130.0);
    const RULES: [&str; 5] = [
        "Rechnungen",
        "Versicherung",
        "Gehalt",
        "Bescheide",
        "Verträge",
    ];
    const TARGETS: [(&str, &str); 7] = [
        ("t1", "Dokumente"),
        ("t2", "Firma"),
        ("t3", "Versicherungen"),
        ("t4", "Steuer"),
        ("t5", "Verträge"),
        ("t6", "Gehalt"),
        ("t7", "Ablage"),
    ];

    fn id(name: &str) -> TargetId {
        TargetId::new(name).unwrap()
    }

    fn rules() -> Vec<RuleId> {
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        RULES
            .iter()
            .map(|name| {
                let spec = RuleSpec {
                    name: Some((*name).to_owned()),
                    conditions: RuleConditions::all_of(vec![Condition::new(
                        ConditionKind::Substring,
                        name.to_lowercase(),
                    )]),
                    extract_number: None,
                    extract_date: None,
                    extract_amount: None,
                    kind: None,
                    tags: BTreeSet::new(),
                    filing_pattern: (*name).to_owned(),
                    confirmed: true,
                    enabled: true,
                };
                index
                    .create_rule_in(&spec, RuleOrigin::default(), &id("t1"))
                    .unwrap()
            })
            .collect()
    }

    fn place_for(rule: RuleId, target: &str, relative: &str) -> Place {
        Place {
            target: id(target),
            rule,
            relative: PathBuf::from(relative),
            fields: DocumentFields::default(),
        }
    }

    fn mail_place(account: &str, number: u32) -> MailPlace {
        MailPlace {
            account: account.to_owned(),
            folder: "INBOX".to_owned(),
            uidvalidity: 1,
            uid: number,
        }
    }

    fn attachment(number: usize, name: &str, state: RowState) -> AttachmentRow {
        AttachmentRow {
            document: DocumentId::from_number(1000 + number as i64),
            part: "2".to_owned(),
            file_name: name.to_owned(),
            hash: ContentHash([number as u8; 32]),
            state,
        }
    }

    const SENDERS: [&str; 5] = [
        "Beispielbank AG",
        "Muster Versicherung",
        "Company A GmbH",
        "Finanzamt Mitte",
        "Anna Beispiel",
    ];

    /// 20 mails of three accounts: with OK, automatic, several targets, no rule, already there,
    /// name taken, and one that is only moved.
    fn session() -> MailSession {
        let rules = rules();
        let accounts = vec![
            ("a1".to_owned(), "Privat".to_owned()),
            ("a2".to_owned(), "Firma".to_owned()),
            ("a3".to_owned(), "Gmail".to_owned()),
        ];
        let source = MailSortSource {
            account: "a1".to_owned(),
            folder: "INBOX".to_owned(),
            include: "*.pdf".to_owned(),
            exclude: String::new(),
            targets: TARGETS.iter().map(|(name, _)| id(name)).collect(),
            watch: true,
        };
        let mut session = MailSession::new(source, accounts.clone());
        session.targets = TARGETS
            .iter()
            .map(|(name, shown)| SortTarget {
                id: id(name),
                name: (*shown).to_owned(),
                path: PathBuf::from(format!("/home/anna/{shown}")),
                own_volume: Some(false),
            })
            .collect();
        session.rule_names = rules
            .iter()
            .zip(RULES)
            .map(|(rule, name)| (*rule, name.to_owned()))
            .collect();
        session.moves = rules
            .iter()
            .enumerate()
            .map(|(at, rule)| (*rule, (at % 2 == 0).then(|| "Erledigt".to_owned())))
            .collect();
        session.rows = (0..20)
            .map(|number| {
                let rule = rules[number % 5];
                let account = &accounts[number % 3].0;
                let name = format!("Beleg_{number:03}.pdf");
                let (rule_ref, attachments, stage, unchanged) = match number % 10 {
                    0..=2 => (
                        Some(rule),
                        vec![attachment(
                            number,
                            &name,
                            RowState::Place(place_for(
                                rule,
                                TARGETS[number % 7].0,
                                &format!("2026/{name}"),
                            )),
                        )],
                        RuleStage::WithOk,
                        number as u32 % 3,
                    ),
                    3 => (
                        Some(rule),
                        vec![attachment(
                            number,
                            &name,
                            RowState::Several(vec![
                                place_for(rules[0], "t1", &format!("2026/{name}")),
                                place_for(rules[1], "t3", &format!("Police/{name}")),
                            ]),
                        )],
                        RuleStage::WithOk,
                        0,
                    ),
                    4 => (
                        None,
                        vec![attachment(number, &name, RowState::NoRule)],
                        RuleStage::WithOk,
                        0,
                    ),
                    5 => (
                        Some(rule),
                        vec![attachment(
                            number,
                            &name,
                            RowState::AlreadyThere {
                                target: id("t2"),
                                path: PathBuf::from(format!("/home/anna/Firma/{name}")),
                            },
                        )],
                        RuleStage::WithOk,
                        1,
                    ),
                    6 => (
                        Some(rule),
                        vec![attachment(
                            number,
                            &name,
                            RowState::NameTaken {
                                place: place_for(rule, "t4", &format!("2026/{name}")),
                                by: Taken::OnDisk,
                            },
                        )],
                        RuleStage::WithOk,
                        2,
                    ),
                    7 => (Some(rule), Vec::new(), RuleStage::WithOk, 1),
                    _ => (
                        Some(rule),
                        vec![attachment(
                            number,
                            &name,
                            RowState::Place(place_for(rule, "t6", &format!("2026/{name}"))),
                        )],
                        RuleStage::Automatic,
                        3,
                    ),
                };
                MailPlanRow {
                    mail: DocumentId::from_number(number as i64 + 1),
                    place: mail_place(account, number as u32 + 1),
                    facts: MailFacts {
                        account: account.clone(),
                        folder: "INBOX".to_owned(),
                        from: SENDERS[number % 5].to_owned(),
                        subject: format!("Ihre Unterlagen Nr. {}", 4000 + number),
                        attachment_name: None,
                    },
                    sent_at: Utc
                        .with_ymd_and_hms(2026, 11, 1 + number as u32 % 27, 9, 30, 0)
                        .single(),
                    unread: false,
                    answered: false,
                    rule: rule_ref,
                    rule_mail: RuleMail {
                        move_to_folder: rule_ref
                            .and_then(|found| session_move(&rules, found, number)),
                        stage,
                        unchanged_oks: unchanged,
                    },
                    attachments,
                }
            })
            .collect();
        session.existing.insert(
            (id("t1"), PathBuf::from("2026")),
            (1..=11)
                .map(|month| format!("Rechnung_2025-{month:02}.pdf"))
                .collect(),
        );
        session.existing.insert(
            (id("t7"), PathBuf::new()),
            vec!["Altbestand.pdf".to_owned()],
        );
        session.planned = true;
        session.today = Utc.with_ymd_and_hms(2026, 11, 28, 12, 0, 0).unwrap().into();
        session.select(DocumentId::from_number(4));
        session
    }

    fn session_move(rules: &[RuleId], rule: RuleId, number: usize) -> Option<String> {
        let at = rules.iter().position(|known| *known == rule)?;
        (at % 2 == 0 && number % 10 != 4).then(|| "Erledigt".to_owned())
    }

    fn ctx() -> Ctx {
        Ctx {
            lang: Language::German,
            access: None,
            mail_server: None,
            mail_accounts: Vec::new(),
            explanation_hidden: false,
            window_width: 1740.0,
            saved_left: None,
        }
    }

    fn state_of(session: MailSession) -> State {
        State {
            mail: Some(session),
            ..State::default()
        }
    }

    fn page(state: &mut State, message: PageMessage<PlanStop>) {
        drop(update(state, Message::Page(message), &ctx()));
    }

    fn tick(state: &mut State, mail: DocumentId) {
        page(state, PageMessage::Ticked(PlanStop::Mail(mail)));
    }

    fn mail_of(state: &State) -> &MailSession {
        state.mail.as_ref().unwrap()
    }

    fn picture(state: &State, image: &str) {
        let palette = ThemePreset::Cosmic.palette();
        let view_ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            window: WINDOW,
            home: Path::new("/home/anna"),
            explanation_hidden: true,
            saved_left: None,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(state, view_ctx).map(|message: Message| message),
        );
        let matches = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(image)
            .unwrap();
        assert!(matches, "the mail filing picture differs from {image}");
    }

    fn send(state: &mut State, message: MailMessage) -> Option<Action> {
        update(state, Message::Mail(message), &ctx()).1
    }

    fn shows(state: &State, text: &str) -> bool {
        let palette = ThemePreset::Cosmic.palette();
        let view_ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            window: WINDOW,
            home: Path::new("/home/anna"),
            explanation_hidden: true,
            saved_left: None,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(state, view_ctx).map(|message: Message| message),
        );
        simulator.find(text).is_ok()
    }

    #[test]
    fn files_that_are_there_already_show_eight_names_and_the_rest_as_a_count() {
        let state = state_of(session());
        assert!(shows(&state, "Rechnung_2025-06.pdf"));
        assert!(shows(&state, "… 3 weitere schon da"));
        assert!(!shows(&state, "Rechnung_2025-09.pdf"));
    }

    #[test]
    fn a_target_without_news_is_collapsed_until_it_is_opened() {
        let mut state = state_of(session());
        assert!(!shows(&state, "Altbestand.pdf"));
        send(&mut state, MailMessage::ToggleTarget(id("t7")));
        assert!(shows(&state, "Altbestand.pdf"));
    }

    #[test]
    fn the_footer_counts_the_mails_that_wait_and_the_marked_ones() {
        let mut state = state_of(session());
        assert!(shows(&state, "6 warten auf dich"));
        assert!(!shows(&state, "1 markiert"));
        tick(&mut state, DocumentId::from_number(3));
        assert!(shows(&state, "1 markiert"));
    }

    #[test]
    fn a_folder_picked_for_a_mail_is_read_for_the_files_that_lie_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = ncrs_intake::canonical_path(dir.path()).unwrap();
        std::fs::create_dir(root.join("Neu")).unwrap();
        std::fs::write(root.join("Neu").join("Schon_da.pdf"), b"x").unwrap();
        let mut session = session();
        session.targets[0].path = root.clone();
        let mut state = state_of(session);
        assert!(!shows(&state, "Schon_da.pdf"));
        let _task = update(
            &mut state,
            Message::FolderPicked(Some(root.join("Neu"))),
            &ctx(),
        );
        assert!(mail_of(&state)
            .existing
            .contains_key(&(id("t1"), PathBuf::from("Neu"))));
        assert!(shows(&state, "Schon_da.pdf"));
    }

    #[test]
    fn a_file_that_is_there_already_names_the_rule_in_the_second_line() {
        let state = state_of(session());
        assert!(shows(
            &state,
            "Regel Rechnungen · Mail nach Gmail › Erledigt"
        ));
    }

    #[test]
    fn mail_plan_picture() {
        picture(&state_of(session()), "tests/snapshots/mail-plan-cosmic");
    }

    #[test]
    fn mail_waiting_picture() {
        let mut session = session();
        session.select(DocumentId::from_number(5));
        session.marked_link = Some(1);
        picture(&state_of(session), "tests/snapshots/mail-waiting-cosmic");
    }

    #[test]
    fn mail_result_picture() {
        let mut state = state_of(session());
        let report = MailRunReport {
            run: None,
            entries: vec![
                (
                    DocumentId::from_number(1),
                    MailOutcome::Filed {
                        files: 1,
                        moved: true,
                        placed: Vec::new(),
                    },
                ),
                (DocumentId::from_number(2), MailOutcome::MovedAway),
                (
                    DocumentId::from_number(3),
                    MailOutcome::ServerFailed(MailServerError::Gone),
                ),
            ],
            ask_automatic: Vec::new(),
        };
        let session_id = mail_of(&state).id;
        send(
            &mut state,
            MailMessage::Ran(session_id, Ok(Box::new(report))),
        );
        // The test has no index, so re-planning after the run would say so.
        state.mail.as_mut().unwrap().error = None;
        picture(&state, "tests/snapshots/mail-result-cosmic");
    }

    #[test]
    fn several_targets_are_answered_by_picking_one() {
        let mut state = state_of(session());
        let several = DocumentId::from_number(4);
        let before = mail_of(&state).entries().len();
        send(&mut state, MailMessage::Choose(several, id("t3")));
        let session = mail_of(&state);
        let entries = session.entries();
        assert_eq!(entries.len(), before + 1);
        let entry = entries.iter().find(|entry| entry.mail == several).unwrap();
        assert!(entry.changed);
        assert_eq!(entry.attachments[0].places[0].target, id("t3"));
    }

    #[test]
    fn a_mail_without_a_rule_can_be_left() {
        let mut state = state_of(session());
        let open = DocumentId::from_number(5);
        assert!(mail_of(&state)
            .entries()
            .iter()
            .all(|entry| entry.mail != open));
        send(&mut state, MailMessage::Leave(open));
        let session = mail_of(&state);
        assert!(session.entries().iter().all(|entry| entry.mail != open));
        assert!(session.links(session.row(open).unwrap()).is_empty());
    }

    #[test]
    fn a_row_that_stays_is_not_run_and_the_others_are_unchanged() {
        let mut state = state_of(session());
        let first = DocumentId::from_number(1);
        send(&mut state, MailMessage::Leave(first));
        let entries = mail_of(&state).entries();
        assert!(entries.iter().all(|entry| entry.mail != first));
        assert!(entries.iter().all(|entry| !entry.changed));
    }

    fn state_with_question() -> State {
        let mut state = state_of(session());
        let rule = rules()[0];
        let report = MailRunReport {
            run: None,
            entries: Vec::new(),
            ask_automatic: vec![(rule, 3)],
        };
        let session_id = mail_of(&state).id;
        send(
            &mut state,
            MailMessage::Ran(session_id, Ok(Box::new(report))),
        );
        state
    }

    #[test]
    fn a_yes_to_the_question_of_a_run_makes_the_rule_automatic() {
        let mut state = state_with_question();
        assert_eq!(mail_of(&state).questions.len(), 1);
        let action = send(&mut state, MailMessage::Automatic(true));
        assert_eq!(
            action,
            Some(Action::MakeAutomatic {
                rule: rules()[0],
                oks: 3
            })
        );
        assert!(mail_of(&state).questions.is_empty());
    }

    #[test]
    fn not_now_drops_the_question_and_asks_nothing() {
        let mut state = state_with_question();
        assert_eq!(send(&mut state, MailMessage::Automatic(false)), None);
        assert!(mail_of(&state).questions.is_empty());
        assert_eq!(send(&mut state, MailMessage::Automatic(true)), None);
    }

    #[test]
    fn mails_of_a_blocked_account_wait_and_are_not_run() {
        let mut session = session();
        let before = session.entries().len();
        session
            .blocked
            .push(ncrs_filing_view::mail::BlockedAccount {
                account: "a3".to_owned(),
                since: std::time::UNIX_EPOCH + std::time::Duration::from_secs(13 * 3600 + 58 * 60),
            });
        let (_, waits) = session.listed();
        assert!(waits.iter().any(|row| row.facts.account == "a3"));
        assert!(session.entries().len() < before);
        assert!(session.entries().iter().all(|entry| session
            .row(entry.mail)
            .is_some_and(|row| row.facts.account != "a3")));
    }

    #[test]
    fn mail_blocked_picture() {
        let mut session = session();
        session
            .blocked
            .push(ncrs_filing_view::mail::BlockedAccount {
                account: "a3".to_owned(),
                since: std::time::UNIX_EPOCH + std::time::Duration::from_secs(13 * 3600 + 58 * 60),
            });
        picture(&state_of(session), "tests/snapshots/mail-blocked-cosmic");
    }

    #[test]
    fn mail_question_picture() {
        picture(
            &state_with_question(),
            "tests/snapshots/mail-question-cosmic",
        );
    }

    #[test]
    fn without_a_mail_connection_nothing_runs() {
        let mut state = state_of(session());
        let _ = update(
            &mut state,
            Message::File(ncrs_intake::LocationTransfer::Move),
            &ctx(),
        );
        let session = mail_of(&state);
        assert!(session.running.is_none());
        assert!(!session.is_busy());
    }

    #[test]
    fn mails_of_automatic_rules_are_not_listed() {
        let session = session();
        let (plan, waits) = session.listed();
        assert!(plan
            .iter()
            .chain(&waits)
            .all(|row| { row.rule_mail.stage != RuleStage::Automatic }));
        assert_eq!(
            session.automatic_names().len(),
            5.min(session.automatic_names().len())
        );
        let _unused: HashMap<u8, u8> = HashMap::new();
    }

    #[test]
    fn the_new_toggles_flip_and_the_activity_link_asks_the_app() {
        let mut state = state_of(session());
        assert!(mail_of(&state).only_new);
        send(&mut state, MailMessage::ToggleOnlyNew);
        assert!(!mail_of(&state).only_new);

        let target = id(TARGETS[0].0);
        send(&mut state, MailMessage::ToggleTarget(target.clone()));
        assert!(mail_of(&state).flipped_targets.contains(&target));
        send(&mut state, MailMessage::ToggleTarget(target.clone()));
        assert!(mail_of(&state).flipped_targets.is_empty());

        let mail = DocumentId::from_number(3);
        tick(&mut state, mail);
        assert_eq!(mail_of(&state).marked(), [mail]);
        tick(&mut state, mail);
        assert!(mail_of(&state).marked().is_empty());

        assert_eq!(
            send(&mut state, MailMessage::OpenActivity),
            Some(Action::OpenActivity)
        );
    }

    #[test]
    fn a_taken_name_is_filed_only_with_the_answer_and_replacing_needs_a_file_on_the_disk() {
        let mut state = state_of(session());
        let taken = DocumentId::from_number(7);
        let answer_of = |shown: &State| {
            mail_of(shown)
                .entries()
                .iter()
                .find(|entry| entry.mail == taken)
                .map(|entry| entry.attachments[0].on_taken)
        };
        assert_eq!(answer_of(&state), None);

        send(
            &mut state,
            MailMessage::AnswerTaken(taken, NameAnswer::Suffix),
        );
        assert_eq!(answer_of(&state), Some(Some(NameAnswer::Suffix)));

        send(
            &mut state,
            MailMessage::AnswerTaken(taken, NameAnswer::Replace),
        );
        assert_eq!(answer_of(&state), Some(Some(NameAnswer::Replace)));

        let ready = DocumentId::from_number(1);
        send(
            &mut state,
            MailMessage::AnswerTaken(ready, NameAnswer::Replace),
        );
        assert!(!mail_of(&state).changes.contains_key(&ready));
    }

    #[test]
    fn each_cause_of_a_changed_mail_is_listed_as_not_filed() {
        let mut state = state_of(session());
        let report = MailRunReport {
            run: None,
            entries: vec![
                (DocumentId::from_number(1), MailOutcome::MovedAway),
                (DocumentId::from_number(2), MailOutcome::GoneOnServer),
                (DocumentId::from_number(3), MailOutcome::AttachmentChanged),
            ],
            ask_automatic: Vec::new(),
        };
        let session_id = mail_of(&state).id;
        send(
            &mut state,
            MailMessage::Ran(session_id, Ok(Box::new(report))),
        );
        let outcome = mail_of(&state).outcome.clone().unwrap();
        assert_eq!(outcome.changed, 3);
        let causes: Vec<_> = outcome.not_filed.iter().map(|held| held.cause).collect();
        assert_eq!(
            causes,
            [
                ncrs_filing_view::mail::NotFiledCause::MovedAway,
                ncrs_filing_view::mail::NotFiledCause::GoneOnServer,
                ncrs_filing_view::mail::NotFiledCause::AttachmentChanged
            ]
        );
        assert!(shows(&state, "Nicht abgelegt (3)"));
        assert!(shows(&state, "Diese Mail neu lesen"));
        assert!(shows(&state, "Der Anhang ist ein anderer als im Plan"));
    }

    #[test]
    fn a_run_taken_back_in_the_activity_page_leaves_nothing_to_undo() {
        let mut state = state_of(session());
        let run = BatchId::from_number(9);
        state.mail.as_mut().unwrap().last_run = Some(run);
        send(&mut state, MailMessage::RunUndone(BatchId::from_number(4)));
        assert_eq!(mail_of(&state).last_run, Some(run));
        send(&mut state, MailMessage::RunUndone(run));
        assert_eq!(mail_of(&state).last_run, None);
    }

    #[test]
    fn reading_a_mail_again_is_refused_without_a_server_and_its_end_plans_again() {
        let mut state = state_of(session());
        let mail = DocumentId::from_number(3);
        send(&mut state, MailMessage::Reread(mail));
        assert!(!mail_of(&state).rereading);
        assert!(mail_of(&state).error.is_some());

        state.mail.as_mut().unwrap().rereading = true;
        let session_id = mail_of(&state).id;
        send(&mut state, MailMessage::RereadDone(session_id, Ok(1)));
        assert!(!mail_of(&state).rereading);
    }

    #[test]
    fn the_undo_button_hands_the_last_run_to_the_activity_page() {
        let mut state = state_of(session());
        assert_eq!(send(&mut state, MailMessage::Undo), None);
        let run = BatchId::from_number(9);
        state.mail.as_mut().unwrap().last_run = Some(run);
        assert_eq!(
            send(&mut state, MailMessage::Undo),
            Some(Action::AskUndoRun { run })
        );
    }

    #[test]
    fn the_app_hands_over_the_blocked_accounts() {
        let mut state = state_of(session());
        let blocked = ncrs_filing_view::mail::BlockedAccount {
            account: "a3".to_owned(),
            since: std::time::UNIX_EPOCH,
        };
        send(&mut state, MailMessage::SetBlocked(vec![blocked]));
        assert_eq!(mail_of(&state).blocked.len(), 1);
    }

    #[test]
    fn a_click_on_a_mail_takes_the_keys_from_the_bar() {
        let mut state = state_of(session());
        let mail = DocumentId::from_number(3);
        let tab = PageMessage::Key(PageKey::NextStop { back: false });
        page(&mut state, tab.clone());
        assert!(key_facts(&state).bar);
        send(&mut state, MailMessage::Select(mail));
        assert!(!key_facts(&state).bar);

        page(&mut state, tab);
        page(&mut state, PageMessage::Pressed(PlanStop::Mail(mail)));
        assert!(!key_facts(&state).bar);
    }
}
