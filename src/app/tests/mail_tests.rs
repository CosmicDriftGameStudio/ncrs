//! The Mail tab in the app: its key, what the app does when nothing can be read, and the
//! accounts that change under an open tab.

use crate::app::*;
use iced::{event, keyboard, Event};

fn command_alt() -> Modifiers {
    Modifiers::COMMAND | Modifiers::ALT
}

#[tokio::test]
async fn the_key_of_the_tab_asks_to_open_it() {
    let app = App::with_fixed_panels();
    let pressed = route_key(
        &app.prompt_key_state(),
        Key::Character("m".into()),
        command_alt(),
    );
    assert_eq!(pressed, Some(Message::OpenMail));
}

#[tokio::test]
async fn without_an_index_the_tab_stays_closed_and_says_why() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenMail));
    assert!(app.mail.is_none());
    assert_eq!(app.shown_tab, ShownTab::Panels);
    assert!(app.job_error.is_some());
}

#[tokio::test]
async fn a_file_without_an_index_has_no_mail_and_the_status_says_so() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::ShowMailOfFile(PathBuf::from("/tmp/invoice.pdf"))));
    assert!(app.mail.is_none());
    assert!(app.notice.is_some());
}

#[tokio::test]
async fn new_accounts_replace_the_old_ones_and_open_nothing() {
    let mut app = App::with_fixed_panels();
    drop(app.replace_mail_accounts(Vec::new()));
    assert!(app.mail_accounts.is_empty());
    assert!(app.mail.is_none());
}

#[tokio::test]
async fn a_tap_of_option_alone_opens_the_menu_of_the_mail_row() {
    let mut app = App::with_fixed_panels();
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.publish_key_state();
    let held = |held: Modifiers| Event::Keyboard(keyboard::Event::ModifiersChanged(held));
    assert_eq!(
        app.input
            .lock()
            .handle(&held(Modifiers::ALT), event::Status::Ignored),
        None
    );
    let tapped = app
        .input
        .lock()
        .handle(&held(Modifiers::empty()), event::Status::Ignored);
    assert_eq!(
        tapped,
        Some(Message::Mail(ncrs_mail_view::Message::OpenMenuKey))
    );
}

#[tokio::test]
async fn the_key_for_sending_files_by_mail_asks_for_the_form() {
    let app = App::with_fixed_panels();
    let pressed = route_key(
        &app.prompt_key_state(),
        Key::Character("e".into()),
        Modifiers::COMMAND | Modifiers::ALT,
    );
    assert_eq!(pressed, Some(Message::SendByMail));
}

#[tokio::test]
async fn sending_files_by_mail_without_an_index_leaves_the_tab_closed() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::SendByMail));
    assert!(app.mail.is_none());
}

fn app_with_mail_tab() -> App {
    let mut app = App::with_fixed_panels();
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    app.publish_key_state();
    app
}

#[tokio::test]
async fn the_mail_panels_keep_their_function_keys_from_the_panel_commands() {
    let app = app_with_mail_tab();
    for (key, modifiers) in [
        (Key::Named(Named::F3), Modifiers::empty()),
        (Key::Named(Named::F5), Modifiers::empty()),
        (Key::Named(Named::F6), Modifiers::empty()),
        (Key::Named(Named::F8), Modifiers::empty()),
        (Key::Named(Named::Tab), Modifiers::empty()),
    ] {
        let pressed = route_key(&app.prompt_key_state(), key.clone(), modifiers);
        assert!(
            matches!(pressed, Some(Message::Mail(_))),
            "{key:?} {modifiers:?}: {pressed:?}"
        );
    }
    let availability = app.menu_state().availability;
    assert!(!availability.enables(KeyAction::Copy));
    assert!(!availability.enables(KeyAction::Move));
    assert!(!availability.enables(KeyAction::Delete));
    assert!(availability.enables(KeyAction::Quit));
}

#[tokio::test]
async fn option_f1_and_f2_open_the_drive_menu_of_their_side_over_mail() {
    let app = app_with_mail_tab();
    for (side, key) in [(PanelSide::Left, Named::F1), (PanelSide::Right, Named::F2)] {
        let pressed = route_key(&app.prompt_key_state(), Key::Named(key), Modifiers::ALT);
        assert_eq!(pressed, Some(Message::Files(MenuMessage::VolumeMenu(side))));
    }
}

#[tokio::test]
async fn the_list_stands_on_its_side_and_the_preview_on_the_other() {
    let mut app = app_with_mail_tab();
    app.mail_side = PanelSide::Right;
    assert!(app.mail_owns_side(PanelSide::Left));
    assert!(app.mail_owns_side(PanelSide::Right));
    assert!(!app.mail_page_shown());
    let list = app.mail_tab_title(PanelSide::Right);
    let preview = app.mail_tab_title(PanelSide::Left);
    assert!(!list.is_empty());
    assert_ne!(list, preview);
    assert!(app
        .mail_status()
        .is_some_and(|status| !status.place.is_empty()));
}

#[tokio::test]
async fn without_a_form_f5_copies_files_and_does_not_attach_them() {
    let mut app = app_with_mail_tab();
    app.panels.active = PanelSide::Right;
    assert!(!app.mail_form_waits_for_files());
}

#[tokio::test]
async fn a_mail_that_is_read_has_its_own_page_and_the_list_returns_to_the_panels() {
    let mut app = App::with_fixed_panels();
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::Reading,
    ));
    app.shown_tab = ShownTab::Panels;
    app.sync_mail_panels(false);
    assert_eq!(app.shown_tab, ShownTab::Mail);
    assert!(app.mail_page_shown());
    assert!(!app.mail_sides());
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.sync_mail_panels(false);
    assert_eq!(app.shown_tab, ShownTab::Panels);
    assert!(app.mail_sides());
}

#[tokio::test]
async fn the_attachment_folder_is_the_path_of_the_side_beside_the_list() {
    let mut app = app_with_mail_tab();
    app.mail_side = PanelSide::Left;
    let beside = app.panel(PanelSide::Right).path.clone();
    assert_eq!(app.mail_save_folder(), Some(beside));
    app.mail_side = PanelSide::Right;
    let beside_left = app.panel(PanelSide::Left).path.clone();
    assert_eq!(app.mail_save_folder(), Some(beside_left));
}

mod one_mail {
    use super::*;
    use crate::app::tests::support::mail_source::{one_mail_source, the_mail, ACCOUNT, INBOX};
    use ncrs_mail_view::{Job, Message as MailMessage};

    fn feed(app: &mut App, job: Job) {
        let source = one_mail_source();
        drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), job)));
    }

    /// The tab on all inboxes with its mailboxes and its one mail read, the list on the left.
    fn app_with_one_mail() -> App {
        let mut app = app_with_mail_tab();
        app.mail_source = Some(one_mail_source());
        feed(&mut app, Job::Boxes);
        let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
        feed(&mut app, list);
        assert_eq!(app.mail.as_ref().unwrap().items().len(), 1);
        app
    }

    #[tokio::test]
    async fn the_form_stands_on_the_list_side_and_the_other_side_stays_a_file_panel() {
        let mut app = app_with_one_mail();
        drop(app.send_files_by_mail(Vec::new()));
        assert!(app.mail.as_ref().unwrap().compose().is_some());
        assert!(app.mail_owns_side(PanelSide::Left));
        assert!(!app.mail_owns_side(PanelSide::Right));
        assert_eq!(app.panels.active, PanelSide::Left);
        app.panels.active = PanelSide::Right;
        assert!(app.mail_form_waits_for_files());
        drop(app.mail_side_view(PanelSide::Left));
    }

    #[tokio::test]
    async fn the_plan_of_einsortieren_takes_the_other_side() {
        let mut app = app_with_one_mail();
        drop(app.update_mail(MailMessage::File));
        let state = app.mail.as_ref().unwrap();
        assert!(state.filing().is_some());
        assert!(app.mail_owns_side(PanelSide::Right));
        drop(app.mail_side_view(PanelSide::Right));
    }

    #[tokio::test]
    async fn tab_moves_the_keys_to_the_preview_side_and_back() {
        let mut app = app_with_one_mail();
        assert_eq!(app.panels.active, PanelSide::Left);
        drop(app.update_mail(MailMessage::SwitchPane));
        assert_eq!(app.panels.active, PanelSide::Right);
        drop(app.update_mail(MailMessage::SwitchPane));
        assert_eq!(app.panels.active, PanelSide::Left);
    }

    #[tokio::test]
    async fn leaving_the_form_hands_the_keys_to_the_file_panel() {
        let mut app = app_with_one_mail();
        drop(app.send_files_by_mail(Vec::new()));
        assert_eq!(app.panels.active, PanelSide::Left);
        drop(app.update_mail(MailMessage::Compose(
            ncrs_mail_view::ComposeMessage::LeaveForm,
        )));
        assert_eq!(app.panels.active, PanelSide::Right);
        assert!(app.mail_form_waits_for_files());
    }

    #[tokio::test]
    async fn asking_hermes_from_the_mail_shows_the_pane_and_keeps_the_tab() {
        let mut app = app_with_one_mail();
        drop(app.update_mail(MailMessage::AskHermes));
        assert!(app.hermes_chat.open);
        assert!(app.hermes_pane_shown());
        assert_eq!(app.shown_tab, ShownTab::Panels);
        assert!(!app.mail_owns_side(PanelSide::Right));
        assert!(app.mail_owns_side(PanelSide::Left));
        assert!(app.hermes_pane_focused());
        assert_eq!(app.panels.active, PanelSide::Right);
        drop(app.hermes_pane_area());
    }

    #[tokio::test]
    async fn tab_in_the_pane_gives_the_keys_back_to_the_list_and_keeps_the_pane() {
        let mut app = app_with_one_mail();
        drop(app.update_mail(MailMessage::AskHermes));
        let pressed = route_key(
            &app.prompt_key_state(),
            Key::Named(Named::Tab),
            Modifiers::empty(),
        );
        assert_eq!(pressed, Some(Message::Mail(MailMessage::SwitchPane)));
        drop(app.update_mail(MailMessage::SwitchPane));
        assert!(app.hermes_pane_shown());
        assert!(!app.hermes_pane_focused());
        assert_eq!(app.panels.active, PanelSide::Left);
        assert_eq!(app.shown_tab, ShownTab::Panels);
    }

    #[tokio::test]
    async fn escape_in_the_pane_closes_the_pane_and_leaves_no_tab() {
        let mut app = app_with_one_mail();
        drop(app.update_mail(MailMessage::AskHermes));
        drop(app.update(Message::HermesChat(HermesChatMessage::Close)));
        assert!(!app.hermes_pane_shown());
        assert!(!app.hermes_chat.open);
        assert_eq!(app.panels.active, PanelSide::Left);
        assert!(app.mail_owns_side(PanelSide::Right));
    }

    #[tokio::test]
    async fn asking_hermes_for_the_text_of_a_form_opens_the_pane_beside_the_form() {
        let mut app = app_with_one_mail();
        drop(app.send_files_by_mail(Vec::new()));
        drop(app.update(Message::HermesChat(HermesChatMessage::Open)));
        assert!(app.hermes_chat.open);
        assert!(app.hermes_pane_shown());
        assert!(app.hermes_pane_focused());
        assert_eq!(app.shown_tab, ShownTab::Panels);
        assert!(!app.mail_form_waits_for_files());
        drop(app.update(Message::HermesChat(HermesChatMessage::Close)));
        assert_eq!(app.panels.active, PanelSide::Left);
        assert!(app.mail.as_ref().unwrap().compose().is_some());
    }

    #[tokio::test]
    async fn the_activity_link_of_the_read_page_opens_the_activity_page() {
        let mut app = app_with_one_mail();
        drop(app.update_mail(MailMessage::Enter));
        drop(app.update_mail(MailMessage::ShowActivity));
        assert_ne!(app.shown_tab, ShownTab::Mail);
    }

    fn the_account() -> ncrs_config::config::MailAccount {
        ncrs_config::config::MailAccount {
            id: ACCOUNT.to_owned(),
            name: "Privat".to_owned(),
            address: "privat@example.test".to_owned(),
            user: "privat@example.test".to_owned(),
            kind: ncrs_config::config::MailKind::Imap,
            imap: ncrs_config::config::MailServer {
                host: "imap.example.test".to_owned(),
                port: 993,
                security: ncrs_config::config::MailSecurity::Tls,
            },
            smtp: None,
            folders: Vec::new(),
            since: ncrs_config::config::MailSince::All,
            skip_attachments: false,
            learn: false,
            paused: false,
        }
    }

    fn box_message(app: &mut App, message: ncrs_files::MailBoxMessage) {
        drop(app.update(Message::MailBox(message)));
    }

    #[tokio::test]
    async fn the_box_of_a_file_without_mail_takes_the_keys_and_escape_closes_it() {
        let mut app = App::with_fixed_panels();
        app.panels.show_mail_box(ncrs_files::MailBox::NoMail {
            name: "scan.pdf".to_owned(),
        });
        let prompt = app.prompt_key_state();
        assert_eq!(prompt.top_modal(), Some(Modal::MailBox));
        assert!(app.modal_layer(Modal::MailBox).is_some());
        assert_eq!(
            route_key(&prompt, Key::Named(Named::Escape), Modifiers::empty()),
            Some(Message::MailBox(ncrs_files::MailBoxMessage::Close))
        );
        assert_eq!(
            route_key(&prompt, Key::Named(Named::Enter), Modifiers::empty()),
            Some(Message::MailBox(ncrs_files::MailBoxMessage::Confirm))
        );
        box_message(&mut app, ncrs_files::MailBoxMessage::Close);
        assert!(app.panels.mail_box().is_none());
        assert_eq!(app.prompt_key_state().top_modal(), None);
    }

    #[tokio::test]
    async fn the_arrows_move_in_the_list_of_two_mails() {
        let mut app = App::with_fixed_panels();
        let trace = |mail| ncrs_files::MailTrace {
            mail: Some(mail),
            direction: ncrs_files::MailDirection::Came {
                sender: "Ada".to_owned(),
            },
            at: None,
            account: "Privat".to_owned(),
            folder: "INBOX".to_owned(),
        };
        app.panels.show_mail_box(ncrs_files::MailBox::Choose {
            name: "scan.pdf".to_owned(),
            entries: vec![trace(1), trace(2)],
            selected: 0,
        });
        let down = route_key(
            &app.prompt_key_state(),
            Key::Named(Named::ArrowDown),
            Modifiers::empty(),
        );
        assert_eq!(
            down,
            Some(Message::MailBox(ncrs_files::MailBoxMessage::Move(1)))
        );
        box_message(&mut app, ncrs_files::MailBoxMessage::Move(1));
        let Some(ncrs_files::MailBox::Choose { selected, .. }) = app.panels.mail_box() else {
            panic!("the list closed on a move");
        };
        assert_eq!(*selected, 1);
    }

    #[tokio::test]
    async fn showing_the_mail_of_a_file_opens_the_tab_and_escape_returns_to_the_file() {
        let mut app = App::with_fixed_panels();
        let file_before = app.panels.mail_cursor_file().map(Path::to_path_buf);
        app.mail_source = Some(one_mail_source());
        drop(app.mail_from_file_looked_up(Some(the_mail().reference())));
        assert!(app.mail_is_read());
        assert!(app.mail_page_shown());
        drop(app.update_mail(MailMessage::Escape));
        assert!(app.mail.is_none());
        assert_eq!(app.shown_tab, ShownTab::Panels);
        assert_eq!(
            app.panels.mail_cursor_file().map(Path::to_path_buf),
            file_before
        );
    }

    #[tokio::test]
    async fn a_blocked_account_reaches_the_plan_of_the_filing_tab() {
        let mut app = app_with_one_mail();
        app.mail_accounts = vec![the_account()];
        let mail = the_mail().reference();
        drop(app.update_mail(MailMessage::Finished {
            mail,
            what: ncrs_mail_view::Done::Deleted,
            result: Err(ncrs_mail_view::SourceError::PasswordRejected),
        }));
        assert_eq!(app.blocked_accounts().len(), 1);
        drop(app.open_mail_filing_plan(ncrs_intake::MailSortSource {
            account: the_account().id,
            folder: INBOX.to_owned(),
            include: String::new(),
            exclude: String::new(),
            targets: Vec::new(),
            watch: false,
        }));
        let session = app
            .filing_view
            .mail
            .as_ref()
            .expect("the mail plan is open");
        assert_eq!(session.blocked.len(), 1);
        assert_eq!(session.blocked[0].account, the_account().id);
    }

    #[tokio::test]
    async fn the_activity_link_of_the_plan_opens_the_activity_page() {
        let mut app = app_with_one_mail();
        assert!(app.settings.page.is_none());
        drop(app.run_filing_action(ncrs_filing_view::Action::OpenActivity));
        assert!(app.settings.page.is_some());
    }

    #[tokio::test]
    async fn the_files_filed_by_hand_are_told_in_the_status_line_with_their_folder() {
        let mut app = app_with_one_mail();
        let placed = std::env::temp_dir().join("aw7-filed").join("invoice.pdf");
        drop(app.update(Message::Mail(MailMessage::FiledOnce {
            mail: the_mail().reference(),
            result: Ok(vec![placed]),
        })));
        let notice = app.mail.as_ref().unwrap().notice().unwrap_or_default();
        assert!(notice.contains("aw7-filed"), "{notice}");
    }

    #[tokio::test]
    async fn a_filing_by_hand_that_failed_is_reported_by_the_tab() {
        let mut app = app_with_one_mail();
        drop(app.update(Message::Mail(MailMessage::FiledOnce {
            mail: the_mail().reference(),
            result: Err(ncrs_mail_view::SourceError::Failed("no".to_owned())),
        })));
        assert!(app.mail.as_ref().unwrap().failure().is_some());
    }

    #[tokio::test]
    async fn the_hermes_pane_draws_no_tab_of_its_own() {
        let mut app = app_with_one_mail();
        drop(app.update_mail(MailMessage::AskHermes));
        assert!(app.hermes_pane_shown());
        assert!(!app
            .page_tabs()
            .iter()
            .any(|tab| matches!(tab.page, crate::ui::titlebar::PageTab::Hermes)));
    }

    fn matches_snapshot(app: &App, name: &str) {
        use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
        let matches = iced_test::Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            iced::Size::new(1740.0, 1130.0),
            app.view(),
        )
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .expect("snapshot comparison");
        assert!(
            matches,
            "the view does not match tests/snapshots/{name}.png"
        );
    }

    #[tokio::test]
    async fn the_box_of_a_file_without_mail_matches_its_snapshot() {
        let mut app = App::with_fixed_panels().in_language(Language::German);
        app.panels.show_mail_box(ncrs_files::MailBox::NoMail {
            name: "2026-11-24 Auftragsbestätigung.pdf".to_owned(),
        });
        matches_snapshot(&app, "mail_file_box_de");
    }

    #[tokio::test]
    async fn the_mail_list_in_the_panels_matches_its_snapshot() {
        let app = app_with_one_mail().in_language(Language::German);
        matches_snapshot(&app, "mail_panels_de");
    }
}
