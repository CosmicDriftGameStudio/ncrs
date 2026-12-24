//! The mail tab at the window size Marc works in, rendered headless: the list of all inboxes
//! with the preview, the mailboxes, a mail read big, a folder read for the first time and an
//! account whose password the server rejected.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

// The CI runs `ui_tests` only on macOS, where the reference images were made.
mod ui_tests {
    use std::sync::Arc;

    use iced::Size;
    use iced_test::Simulator;
    use ncrs_config::keymap::Keymap;
    use ncrs_i18n::Language;
    use ncrs_index::{RuleId, RuleStage, TargetId};
    use ncrs_mail_view::{
        open, open_reading, start_files, view, ComposeField, ComposeMessage, Ctx, FilingFacts,
        FilingSuggestion, FilingTarget, Job, MailEvent, MailKeys, MailRef, Message, Scope,
        SourceError, State, SyncProgress, ViewCtx,
    };
    use ncrs_ui_kit::page::keys::PageKey;
    use ncrs_ui_kit::page::list_page::PageMessage;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use crate::common::{
        all_inboxes, answer, ctx_of, go_to, id, key, now, read_current, send, since, tab_on, Fake,
        DOWN, FIRMA, GMAIL, INBOX, INVOICES, PRIVAT,
    };

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    fn matches_picture(state: &State, app: &Ctx, reference: &str) -> bool {
        matches_picture_at(state, app, reference, std::path::Path::new("/Users/marc"))
    }

    /// `home` is where "~" points: a test with attachments passes the folder
    /// its files lie under, so their line reads "~/Documents/…" on every machine.
    fn matches_picture_at(
        state: &State,
        app: &Ctx,
        reference: &str,
        home: &std::path::Path,
    ) -> bool {
        matches_rendered(state, app, reference, home, view)
    }

    /// The mail form as one panel of the window shows it: the file panel takes the other half.
    fn matches_compose(state: &State, app: &Ctx, reference: &str, home: &std::path::Path) -> bool {
        let panel = Size::new(1000.0, 1130.0);
        let palette = ThemePreset::Cosmic.palette();
        let keys = MailKeys::defaults_for(true);
        let keymap = Keymap::default();
        let ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            window: panel,
            list_width: (panel.width - 1.0) / 2.0,
            other_width: (panel.width - 1.0) / 2.0,
            keys: &keys,
            keymap: &keymap,
            now: now(),
            since: since(),
            disk_warning: None,
            space_key: "",
            home,
            plan_sources: &[],
            targets: &[],
            panel_active: true,
            explanation_hidden: false,
        };
        let _ = app;
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            panel,
            view(state, ctx).map(|message: Message| message),
        );
        simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(reference)
            .unwrap()
    }

    /// The plan beside the list, as the panel shows it.
    fn matches_plan_panel(state: &State, app: &Ctx, reference: &str) -> bool {
        matches_rendered(
            state,
            app,
            reference,
            std::path::Path::new("/Users/marc"),
            ncrs_mail_view::side_other,
        )
    }

    fn matches_rendered(
        state: &State,
        app: &Ctx,
        reference: &str,
        home: &std::path::Path,
        render: for<'a> fn(&'a State, ViewCtx<'a>) -> iced::Element<'a, Message>,
    ) -> bool {
        let palette = ThemePreset::Cosmic.palette();
        let keys = MailKeys::defaults_for(true);
        let keymap = Keymap::default();
        let ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            window: WINDOW,
            list_width: (WINDOW.width - 1.0) / 2.0,
            other_width: (WINDOW.width - 1.0) / 2.0,
            keys: &keys,
            keymap: &keymap,
            now: now(),
            since: since(),
            disk_warning: None,
            space_key: "",
            home,
            plan_sources: &[],
            targets: &[],
            panel_active: true,
            explanation_hidden: false,
        };
        let _ = app;
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            render(state, ctx).map(|message: Message| message),
        );
        simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(reference)
            .unwrap()
    }

    /// Space and Down, once for each of the `count` mails.
    fn mark_from_here(state: &mut State, count: usize, app: &Ctx) {
        for _ in 0..count {
            key(state, PageKey::Space, app);
            key(state, DOWN, app);
        }
    }

    /// Where the marked row lies in the window, as the app measures it.
    fn marked_row(state: &State) -> Option<iced::Rectangle> {
        in_the_window(state, |simulator| {
            let row = iced::advanced::widget::Id::new(FOCUSED_ROW_ID);
            simulator.find(row).ok().map(|found| found.bounds())
        })
    }

    fn in_the_window(
        state: &State,
        find: impl FnOnce(&mut Simulator<'_, Message>) -> Option<iced::Rectangle>,
    ) -> Option<iced::Rectangle> {
        let palette = ThemePreset::Cosmic.palette();
        let keys = MailKeys::defaults_for(true);
        let keymap = Keymap::default();
        let ctx = ViewCtx {
            lang: Language::German,
            palette: &palette,
            window: WINDOW,
            list_width: (WINDOW.width - 1.0) / 2.0,
            other_width: (WINDOW.width - 1.0) / 2.0,
            keys: &keys,
            keymap: &keymap,
            now: now(),
            since: since(),
            disk_warning: None,
            space_key: "",
            home: std::path::Path::new("/Users/marc"),
            plan_sources: &[],
            targets: &[],
            panel_active: true,
            explanation_hidden: false,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(state, ctx).map(|message: Message| message),
        );
        find(&mut simulator)
    }

    #[test]
    fn mail_main_with_two_accounts() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        assert!(state.items().len() >= 30);
        go_to(&mut state, 3, &fake, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-main"));
    }

    fn filter_for(state: &mut State, text: &str, app: &Ctx) {
        key(state, PageKey::Find, app);
        send(
            state,
            Message::Page(PageMessage::Typed(text.to_owned())),
            app,
        );
    }

    #[test]
    fn mail_filter() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        filter_for(&mut state, "hetzner", &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-filter"));
    }

    #[test]
    fn mail_filter_without_a_hit() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        filter_for(&mut state, "zahnarzt", &app);
        assert!(state.stops.is_empty());
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-filter-empty"
        ));
    }

    #[test]
    fn mail_list_that_could_not_be_read() {
        let fake = Arc::new(Fake::crowded());
        let app = ctx_of(&fake);
        let (mut state, _task) = open(Scope::AllInboxes, &app);
        answer(&mut state, Job::Boxes, &fake, &app);
        let failed = Message::Listed {
            generation: state.generation,
            result: Err(SourceError::Failed(
                "database disk image is malformed".to_owned(),
            )),
        };
        send(&mut state, failed, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-list-failed"
        ));
    }

    #[test]
    fn mail_mailboxes() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        mark_from_here(&mut state, 2, &app);
        go_to(&mut state, 12, &fake, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-mailboxes"
        ));
    }

    #[test]
    fn mail_read_big() {
        let fake = Arc::new(Fake::crowded());
        let app = ctx_of(&fake);
        let (mut state, _task) = open_reading(
            MailRef {
                id: id(8),
                account: PRIVAT.to_owned(),
                folder: INBOX.to_owned(),
            },
            &app,
        );
        answer(&mut state, Job::Boxes, &fake, &app);
        let list = ncrs_mail_view::list_job(&state);
        answer(&mut state, list, &fake, &app);
        read_current(&mut state, &fake, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-read"));
    }

    #[test]
    fn mail_read_filed() {
        let fake = Arc::new(Fake::crowded());
        let app = ctx_of(&fake);
        let (mut state, _task) = open_reading(
            MailRef {
                id: id(12),
                account: PRIVAT.to_owned(),
                folder: INBOX.to_owned(),
            },
            &app,
        );
        answer(&mut state, Job::Boxes, &fake, &app);
        let list = ncrs_mail_view::list_job(&state);
        answer(&mut state, list, &fake, &app);
        read_current(&mut state, &fake, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-read-filed"
        ));
    }

    #[test]
    fn mail_filing_ask() {
        let fake = Arc::new(Fake::crowded());
        fake.suggestions.lock().unwrap().push(FilingSuggestion {
            mail: id(12),
            rule: RuleId::unused_in(&[]),
            rule_name: "Stadtwerke".to_owned(),
            folder: INVOICES.to_owned(),
            stage: RuleStage::WithOk,
            unchanged_oks: 2,
            files: Vec::new(),
        });
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 12, &fake, &app);
        send(&mut state, Message::File, &app);
        let ask = state.filing().unwrap();
        let job = Job::Filing {
            round: ask.round,
            mails: ask.mails.clone(),
            facts: FilingFacts {
                access: None,
                sources: Vec::new(),
            },
        };
        answer(&mut state, job, &fake, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-filing-ask"
        ));
        assert!(matches_plan_panel(
            &state,
            &app,
            "tests/snapshots/mail-filing-plan"
        ));
    }

    fn plan_answered(fake: &Arc<Fake>, state: &mut State, app: &Ctx) {
        let ask = state.filing().unwrap();
        let job = Job::Filing {
            round: ask.round,
            mails: ask.mails.clone(),
            facts: FilingFacts {
                access: None,
                sources: Vec::new(),
            },
        };
        answer(state, job, fake, app);
    }

    #[test]
    fn mail_filing_plan_no_rule() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 12, &fake, &app);
        send(&mut state, Message::File, &app);
        plan_answered(&fake, &mut state, &app);
        assert!(matches_plan_panel(
            &state,
            &app,
            "tests/snapshots/mail-filing-plan-no-rule"
        ));
    }

    #[test]
    fn mail_filing_plan_several_mails() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        mark_from_here(&mut state, 3, &app);
        send(&mut state, Message::File, &app);
        let first = state.filing().unwrap().mails[0].id;
        fake.suggestions.lock().unwrap().push(FilingSuggestion {
            mail: first,
            rule: RuleId::unused_in(&[]),
            rule_name: "Deutsche Bahn".to_owned(),
            folder: INVOICES.to_owned(),
            stage: RuleStage::WithOk,
            unchanged_oks: 1,
            files: Vec::new(),
        });
        plan_answered(&fake, &mut state, &app);
        assert!(matches_plan_panel(
            &state,
            &app,
            "tests/snapshots/mail-filing-plan-several"
        ));
    }

    #[test]
    fn mail_filing_choose_target() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 12, &fake, &app);
        send(&mut state, Message::File, &app);
        plan_answered(&fake, &mut state, &app);
        send(&mut state, Message::MenuRow(0), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-filing-choose-target"
        ));
    }

    #[test]
    fn mail_filing_pick_target() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, mut app) = all_inboxes(&fake);
        let target = |id: &str, path: &str, folder: Option<&str>| FilingTarget {
            id: TargetId::new(id).unwrap(),
            name: id.to_owned(),
            path: std::path::PathBuf::from(path),
            mail_folder: folder.map(str::to_owned),
        };
        app.filing_targets = vec![
            target("konten", "/Users/marc/Documents/Kontoauszüge", None),
            target(
                "rechnungen",
                "/Users/marc/Documents/Rechnungen",
                Some(INVOICES),
            ),
            target("reisen", "/Users/marc/Documents/Reisen", None),
            target("steuer", "/Users/marc/Documents/Steuer", None),
            target("versicherung", "/Users/marc/Documents/Versicherung", None),
            target(
                "nebenkosten",
                "/Users/marc/Documents/Wohnung/Nebenkosten",
                Some(INVOICES),
            ),
        ];
        go_to(&mut state, 12, &fake, &app);
        send(&mut state, Message::File, &app);
        plan_answered(&fake, &mut state, &app);
        send(&mut state, Message::MenuRow(0), &app);
        for _ in 0..5 {
            key(&mut state, DOWN, &app);
        }
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-filing-pick-target"
        ));
    }

    #[test]
    fn mail_row_menu() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 3, &fake, &app);
        key(&mut state, PageKey::Menu, &app);
        let row = marked_row(&state);
        assert!(row.is_some());
        send(
            &mut state,
            Message::Page(PageMessage::MenuMeasured(row)),
            &app,
        );
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-row-menu"
        ));
    }

    #[test]
    fn mail_deleted_on_the_server() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = tab_on(
            Scope::Folder {
                account: PRIVAT.to_owned(),
                folder: INBOX.to_owned(),
            },
            &fake,
        );
        go_to(&mut state, 40, &fake, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-gone"));
    }

    #[test]
    fn mail_delete_question() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        send(&mut state, Message::Delete, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-delete"));
    }

    #[test]
    fn mail_two_marked() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        mark_from_here(&mut state, 2, &app);
        read_current(&mut state, &fake, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-marked"));
    }

    #[test]
    fn mail_delete_question_for_marked_mails() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        mark_from_here(&mut state, 2, &app);
        send(&mut state, Message::Delete, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-delete-marked"
        ));
    }

    #[test]
    fn mail_preview_has_the_focus() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        state.set_focus(ncrs_mail_view::Pane::Preview);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-preview-focus"
        ));
    }

    #[test]
    fn mail_save_conflict_menu() {
        let folder = tempfile::tempdir().unwrap();
        let existing = folder.path().join("Abschlag_2026-12.pdf");
        std::fs::write(&existing, b"old").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&existing)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_764_000_000))
            .unwrap();
        let fake = Arc::new(Fake::crowded());
        let (mut state, mut app) = tab_on(
            Scope::Folder {
                account: PRIVAT.to_owned(),
                folder: INBOX.to_owned(),
            },
            &fake,
        );
        app.save_folder = Some(folder.path().to_path_buf());
        go_to(&mut state, 12, &fake, &app);
        send(&mut state, Message::SaveAttachments, &app);
        send(&mut state, Message::ConfirmAccept, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-save-conflict"
        ));
    }

    #[test]
    fn mail_which_mail_menu() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        let mails = vec![
            (
                state.items()[1].reference(),
                "Telekom Deutschland · Ihre Rechnung für November".to_owned(),
            ),
            (
                state.items()[3].reference(),
                "Steuerbüro Lange · Rückfragen zur Steuererklärung".to_owned(),
            ),
        ];
        send(&mut state, Message::WhichMail(mails), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-which-mail"
        ));
    }

    /// How far the first line of the which-mail menu lies below the row of the cursor.
    fn menu_below_the_row(state: &mut State, app: &Ctx) -> f32 {
        const LINE: &str = "Telekom Deutschland · Ihre Rechnung";
        let mail = state.items()[1].reference();
        let labelled = format!("{LINE} · {}", state.items()[1].account_label);
        let mails = vec![
            (mail, LINE.to_owned()),
            (state.items()[3].reference(), "Steuerbüro Lange".to_owned()),
        ];
        let row = marked_row(state).unwrap();
        send(state, Message::WhichMail(mails), app);
        let line = in_the_window(state, |simulator| {
            simulator
                .find(labelled.as_str())
                .ok()
                .map(|found| found.bounds())
        });
        line.unwrap().y - row.y
    }

    #[test]
    fn the_which_mail_menu_stands_at_its_mail_under_a_filter() {
        let fake = Arc::new(Fake::crowded());
        let (mut plain, app) = all_inboxes(&fake);
        let (mut filtered, _) = all_inboxes(&fake);
        filter_for(&mut filtered, "hetzner", &app);
        let without_filter = menu_below_the_row(&mut plain, &app);
        let with_filter = menu_below_the_row(&mut filtered, &app);
        assert_eq!(filtered.page().filter(), "hetzner");
        assert!(
            (with_filter - without_filter).abs() < 0.5,
            "{with_filter} under the row with a filter, {without_filter} without"
        );
    }

    #[test]
    fn mail_first_sync() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = tab_on(
            Scope::Folder {
                account: GMAIL.to_owned(),
                folder: INBOX.to_owned(),
            },
            &fake,
        );
        send(
            &mut state,
            Message::Event(MailEvent::Progress(SyncProgress {
                account: GMAIL.to_owned(),
                folder: INBOX.to_owned(),
                done: 412,
                of: 1_840,
            })),
            &app,
        );
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-first-sync"
        ));
    }

    #[test]
    fn mail_trouble_password_rejected() {
        let fake = Arc::new(Fake::crowded());
        let (state, app) = tab_on(
            Scope::Folder {
                account: FIRMA.to_owned(),
                folder: INBOX.to_owned(),
            },
            &fake,
        );
        assert!(state.trouble().is_some());
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-trouble"
        ));
    }

    fn files_in(home: &std::path::Path, names: &[(&str, usize)]) -> Vec<std::path::PathBuf> {
        let folder = home.join("Documents");
        std::fs::create_dir_all(&folder).unwrap();
        names
            .iter()
            .map(|(name, size)| {
                let path = folder.join(name);
                std::fs::write(&path, vec![b'x'; *size]).unwrap();
                path
            })
            .collect()
    }

    fn compose_message(state: &mut State, message: ComposeMessage, app: &Ctx) {
        send(state, Message::Compose(message), app);
    }

    fn files_form(fake: &Arc<Fake>) -> (State, Ctx, tempfile::TempDir) {
        let (mut state, app) = all_inboxes(fake);
        let home = tempfile::tempdir().unwrap();
        let files = files_in(
            home.path(),
            &[
                ("2026-10-22 Sparkasse Kontoauszug Oktober.pdf", 398_000),
                ("2026-11-22 Sparkasse Kontoauszug November.pdf", 402_000),
                ("2026-11-21 Hetzner Rechnung R0023318.pdf", 61_000),
            ],
        );
        let _focus = start_files(&mut state, files[..2].to_vec(), &app);
        compose_message(
            &mut state,
            ComposeMessage::FiledIn(
                files[..2]
                    .iter()
                    .map(|path| (path.clone(), "Kontoauszüge".to_owned()))
                    .collect(),
            ),
            &app,
        );
        compose_message(
            &mut state,
            ComposeMessage::AttachFiles(files[2..].to_vec()),
            &app,
        );
        compose_message(
            &mut state,
            ComposeMessage::FiledIn(vec![(files[2].clone(), "Rechnungen".to_owned())]),
            &app,
        );
        compose_message(
            &mut state,
            ComposeMessage::Input(
                ComposeField::To,
                "Steuerbüro Lange <kanzlei@lange-steuer.example>, ".to_owned(),
            ),
            &app,
        );
        compose_message(
            &mut state,
            ComposeMessage::Input(
                ComposeField::Subject,
                "Kontoauszüge Oktober und November, Hetzner-Rechnung R0023318".to_owned(),
            ),
            &app,
        );
        compose_message(
            &mut state,
            ComposeMessage::Edited(iced::widget::text_editor::Action::Edit(
                iced::widget::text_editor::Edit::Paste(Arc::new(
                    "Guten Tag,\n\nanbei wie besprochen die Kontoauszüge der Sparkasse für Oktober und November und die Hetzner-Rechnung R0023318 vom 21.11. für die Buchhaltung.\n\nViele Grüße".to_owned(),
                )),
            )),
            &app,
        );
        (state, app, home)
    }

    #[test]
    fn mail_reply_form() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 6, &fake, &app);
        send(&mut state, Message::Reply, &app);
        compose_message(
            &mut state,
            ComposeMessage::Edited(iced::widget::text_editor::Action::Edit(
                iced::widget::text_editor::Edit::Paste(Arc::new(
                    "Guten Tag,\n\nvielen Dank für Ihre Rückfrage.".to_owned(),
                )),
            )),
            &app,
        );
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-reply",
            std::path::Path::new("/Users/marc")
        ));
    }

    #[test]
    fn mail_files_form_with_proposals() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app, home) = files_form(&fake);
        compose_message(
            &mut state,
            ComposeMessage::Input(ComposeField::To, "steu".to_owned()),
            &app,
        );
        answer(&mut state, Job::Suggest("steu".to_owned()), &fake, &app);
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-files",
            home.path()
        ));
    }

    #[test]
    fn mail_form_sending() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app, home) = files_form(&fake);
        compose_message(&mut state, ComposeMessage::Send, &app);
        compose_message(
            &mut state,
            ComposeMessage::SendProgress {
                done: 700_000,
                total: 1_818_300,
            },
            &app,
        );
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-sending",
            home.path()
        ));
    }

    #[test]
    fn mail_form_sent() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app, home) = files_form(&fake);
        compose_message(&mut state, ComposeMessage::Send, &app);
        let outgoing = ncrs_mail_view::sending(&state).unwrap();
        let finished = ncrs_mail_view::run_send(fake.as_ref(), &outgoing, |_, _| {});
        send(&mut state, finished, &app);
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-sent",
            home.path()
        ));
    }

    #[test]
    fn mail_form_not_sent() {
        let fake = Arc::new(Fake::crowded());
        *fake.send_failure.lock().unwrap() = Some(ncrs_mail::SendFailure::TooLarge);
        let (mut state, app, home) = files_form(&fake);
        compose_message(&mut state, ComposeMessage::Send, &app);
        let outgoing = ncrs_mail_view::sending(&state).unwrap();
        let finished = ncrs_mail_view::run_send(fake.as_ref(), &outgoing, |_, _| {});
        send(&mut state, finished, &app);
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-not-sent",
            home.path()
        ));
    }

    #[test]
    fn mail_form_keep_draft_question() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app, home) = files_form(&fake);
        key(&mut state, PageKey::Escape, &app);
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-ask",
            home.path()
        ));
    }

    #[test]
    fn mail_form_from_list_open() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app, home) = files_form(&fake);
        compose_message(&mut state, ComposeMessage::ToggleFrom, &app);
        assert!(matches_compose(
            &state,
            &app,
            "tests/snapshots/mail-compose-from-open",
            home.path()
        ));
    }

    #[test]
    fn mail_reply_not_sent_box_on_the_answered_mail() {
        let fake = Arc::new(Fake::crowded());
        *fake.send_failure.lock().unwrap() = Some(ncrs_mail::SendFailure::TooLarge);
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 6, &fake, &app);
        send(&mut state, Message::Reply, &app);
        compose_message(&mut state, ComposeMessage::Send, &app);
        let outgoing = ncrs_mail_view::sending(&state).unwrap();
        let finished = ncrs_mail_view::run_send(fake.as_ref(), &outgoing, |_, _| {});
        send(&mut state, finished, &app);
        key(&mut state, PageKey::Escape, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-outbox-box"
        ));
    }
}
