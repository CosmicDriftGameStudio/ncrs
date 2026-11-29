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
    use ncrs_i18n::Language;
    use ncrs_index::{RuleId, RuleStage};
    use ncrs_mail_view::{
        open_reading, start_files, view, ComposeField, ComposeMessage, Ctx, FilingFacts,
        FilingSuggestion, Job, MailEvent, MailKeys, MailRef, Message, Scope, State, SyncProgress,
        ViewCtx,
    };
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use crate::common::{
        all_inboxes, answer, ctx_of, go_to, id, now, read_current, send, since, tab_on, Fake,
        FIRMA, GMAIL, INBOX, INVOICES, PRIVAT,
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
        let palette = ThemePreset::Cosmic.palette();
        let keys = MailKeys::defaults_for(true);
        let ctx = ViewCtx {
            lang: Language::English,
            palette: &palette,
            window: WINDOW,
            keys: &keys,
            now: now(),
            since: since(),
            disk_warning: None,
            space_key: "",
            home,
            plan_sources: &[],
        };
        let _ = app;
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(state, ctx).map(|message: Message| message),
        );
        simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(reference)
            .unwrap()
    }

    /// Where the marked row lies in the window, as the app measures it.
    fn marked_row(state: &State) -> Option<iced::Rectangle> {
        let palette = ThemePreset::Cosmic.palette();
        let keys = MailKeys::defaults_for(true);
        let ctx = ViewCtx {
            lang: Language::English,
            palette: &palette,
            window: WINDOW,
            keys: &keys,
            now: now(),
            since: since(),
            disk_warning: None,
            space_key: "",
            home: std::path::Path::new("/Users/marc"),
            plan_sources: &[],
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(state, ctx).map(|message: Message| message),
        );
        let target = simulator
            .find(iced::advanced::widget::Id::new(FOCUSED_ROW_ID))
            .ok()?;
        Some(target.bounds())
    }

    #[test]
    fn mail_main_with_two_accounts() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        assert!(state.items().len() >= 30);
        go_to(&mut state, 3, &fake, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-main"));
    }

    #[test]
    fn mail_mailboxes_open() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        send(&mut state, Message::ToggleBoxes, &app);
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
    }

    #[test]
    fn mail_row_menu() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        go_to(&mut state, 3, &fake, &app);
        send(&mut state, Message::OpenMenuKey, &app);
        let row = marked_row(&state);
        assert!(row.is_some());
        send(&mut state, Message::RowMeasured(row), &app);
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
        send(&mut state, Message::ToggleMark, &app);
        send(&mut state, Message::ToggleMark, &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/mail-marked"));
    }

    #[test]
    fn mail_delete_question_for_marked_mails() {
        let fake = Arc::new(Fake::crowded());
        let (mut state, app) = all_inboxes(&fake);
        send(&mut state, Message::ToggleMark, &app);
        send(&mut state, Message::ToggleMark, &app);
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
        send(&mut state, Message::SwitchPane, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-preview-focus"
        ));
    }

    #[test]
    fn mail_save_conflict_menu() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("Abschlag_2026-12.pdf"), b"old").unwrap();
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
                ("Bescheid_Einkommensteuer_2025.pdf", 482_000),
                ("Rechnung_R0023318.pdf", 96_300),
                ("Kontoauszug_Oktober.pdf", 1_240_000),
            ],
        );
        let _focus = start_files(&mut state, files, &app);
        compose_message(
            &mut state,
            ComposeMessage::Input(
                ComposeField::To,
                "Steuerbüro Lange <kanzlei@lange.example>, ".to_owned(),
            ),
            &app,
        );
        compose_message(
            &mut state,
            ComposeMessage::Input(
                ComposeField::Subject,
                "Unterlagen für die Steuererklärung 2025".to_owned(),
            ),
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
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/mail-compose-reply"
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
        assert!(matches_picture_at(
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
        assert!(matches_picture_at(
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
        assert!(matches_picture_at(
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
        assert!(matches_picture_at(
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
        send(&mut state, Message::Escape, &app);
        assert!(matches_picture_at(
            &state,
            &app,
            "tests/snapshots/mail-compose-ask",
            home.path()
        ));
    }
}
