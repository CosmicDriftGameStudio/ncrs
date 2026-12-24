//! Mail in one panel like a drive: the other panel stays a file panel until a mail is opened in
//! it, and F5 copies attachments into the folder that panel shows.

use crate::app::tests::support::mail_source::{
    mail_source_with_two_attachments, one_mail_source, ATTACHMENT_NAMES,
};
use crate::app::*;
use crate::fs::FileEntry;
use iced_test::futures::futures::StreamExt as _;
use iced_test::runtime::{task, Action};
use ncrs_mail_view::{Job, Message as MailMessage};
use ncrs_ui_kit::page::keys::{PageKey, Step};
use std::ffi::OsString;

fn entry(folder: &Path, name: &str, is_dir: bool) -> FileEntry {
    FileEntry {
        name: OsString::from(name),
        path: folder.join(name),
        is_dir,
        is_symlink: false,
        is_parent: false,
        size: 1,
        modified: None,
        folder_size: None,
        details: Default::default(),
    }
}

/// The mail list on `mail_side` with its one mail, the other side a file panel with three rows.
fn app_with_mail_on(mail_side: PanelSide, with_attachments: bool) -> App {
    let mut app = App::with_fixed_panels();
    let source = if with_attachments {
        mail_source_with_two_attachments()
    } else {
        one_mail_source()
    };
    app.mail_source = Some(Arc::clone(&source));
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = mail_side;
    app.panels.active = mail_side;
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), Job::Boxes)));
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), list)));
    let body = ncrs_mail_view::Job::Body(app.mail.as_ref().unwrap().items()[0].id);
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), body)));
    let files = app.panel(mail_side.other()).path.clone();
    let rows = vec![
        entry(&files, "alpha", true),
        entry(&files, "beta.txt", false),
        entry(&files, "gamma.txt", false),
    ];
    app.panel_mut(mail_side.other()).entries = rows;
    app.panel_mut(mail_side.other()).selected = 1;
    app.publish_key_state();
    app
}

fn key(app: &App, named: Named) -> Option<Message> {
    route_key(
        &app.prompt_key_state(),
        Key::Named(named),
        Modifiers::empty(),
    )
}

/// Delivers what the tasks of `task` report, until nothing is left.
async fn settle(app: &mut App, first: Task<Message>) {
    let mut queue = vec![first];
    while let Some(next) = queue.pop() {
        let Some(mut stream) = task::into_stream(next) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let Action::Output(reported) = action {
                if !matches!(reported, Message::NoticeExpired(_)) {
                    queue.push(app.update(reported));
                }
            }
        }
    }
}

#[tokio::test]
async fn the_other_panel_works_as_a_file_panel_while_mail_is_open_on_either_side() {
    for mail_side in [PanelSide::Left, PanelSide::Right] {
        let mut app = app_with_mail_on(mail_side, false);
        let files = mail_side.other();
        assert!(app.mail_owns_side(mail_side));
        assert!(!app.mail_owns_side(files), "{mail_side:?}: no preview yet");
        assert_eq!(
            app.panels.active, mail_side,
            "mail does not take the keys by itself"
        );

        let tab = key(&app, Named::Tab);
        let next = MailMessage::key(PageKey::NextStop { back: false });
        assert_eq!(tab, Some(Message::Mail(next)));
        drop(app.update(tab.unwrap()));
        assert_eq!(app.panels.active, files);
        assert!(!app.mail_shown());

        let before = app.panel(files).selected;
        let down = key(&app, Named::ArrowDown);
        assert!(matches!(down, Some(Message::Panel(_))), "{down:?}");
        drop(app.update(down.unwrap()));
        assert_eq!(app.panel(files).selected, before + 1, "{mail_side:?}");

        let enter = key(&app, Named::Enter);
        assert!(!matches!(enter, Some(Message::Mail(_))), "{enter:?}");
        let f5 = key(&app, Named::F5);
        assert!(!matches!(f5, Some(Message::Mail(_))), "{f5:?}");

        let tab_back = route_key(
            &app.prompt_key_state(),
            Key::Named(Named::Tab),
            Modifiers::empty(),
        );
        drop(app.update(tab_back.expect("Tab switches panels")));
        assert_eq!(app.panels.active, mail_side);
        assert!(app.mail_shown());
    }
}

#[tokio::test]
async fn enter_opens_the_mail_in_the_other_panel_and_escape_gives_the_folder_back() {
    for mail_side in [PanelSide::Left, PanelSide::Right] {
        let mut app = app_with_mail_on(mail_side, false);
        let files = mail_side.other();
        let (path, cursor) = (app.panel(files).path.clone(), app.panel(files).selected);

        let enter = key(&app, Named::Enter).expect("Enter on the mail");
        drop(app.update(enter));
        assert!(app.mail.as_ref().unwrap().preview_open());
        assert!(app.mail_owns_side(files));
        assert_eq!(app.panels.active, files, "the keys follow into the preview");
        assert_eq!(
            app.mail.as_ref().unwrap().focus(),
            ncrs_mail_view::Pane::Preview
        );
        assert_ne!(app.mail_tab_title(files), app.mail_tab_title(mail_side));

        drop(app.update(Message::Mail(MailMessage::key(PageKey::Escape))));
        assert!(app.mail.is_some(), "the list stays");
        assert!(!app.mail.as_ref().unwrap().preview_open());
        assert!(!app.mail_owns_side(files));
        assert_eq!(app.panels.active, mail_side);
        assert_eq!(app.panel(files).path, path, "the folder is back");
        assert_eq!(app.panel(files).selected, cursor, "with its cursor");
    }
}

#[tokio::test]
async fn a_drive_picked_on_the_preview_side_shows_files_and_keeps_the_mail_list() {
    let mut app = app_with_mail_on(PanelSide::Left, false);
    let enter = key(&app, Named::Enter).expect("Enter on the mail");
    drop(app.update(enter));
    assert!(app.mail_owns_side(PanelSide::Right));

    drop(app.run_panel_actions(vec![ncrs_files::Action::Load {
        side: PanelSide::Right,
        path: PathBuf::from("/"),
        select: None,
    }]));
    assert!(!app.mail.as_ref().unwrap().preview_open());
    assert!(!app.mail_owns_side(PanelSide::Right));
    assert!(app.mail_owns_side(PanelSide::Left), "the mail list stays");
}

fn temp_in_other_panel(app: &mut App) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let other = app.mail_side.other();
    app.panel_mut(other).path = folder.path().to_path_buf();
    folder
}

#[tokio::test]
async fn f5_in_the_list_copies_every_attachment_after_the_question_with_the_target() {
    let mut app = app_with_mail_on(PanelSide::Left, true);
    let folder = temp_in_other_panel(&mut app);

    let f5 = key(&app, Named::F5).expect("F5 in the list");
    drop(app.update(f5));
    let asked = app.mail.as_ref().unwrap().confirm().expect("the question");
    match &asked.purpose {
        ncrs_mail_view::ConfirmPurpose::SaveAttachments(save) => {
            assert_eq!(save.folder, folder.path());
            assert_eq!(save.files, 2);
        }
        other => panic!("{other:?}"),
    }
    assert!(
        !folder.path().join(ATTACHMENT_NAMES[0]).exists(),
        "nothing before the answer"
    );

    let task = app.update_mail(MailMessage::ConfirmAccept);
    settle(&mut app, task).await;
    for name in ATTACHMENT_NAMES {
        assert!(folder.path().join(name).exists(), "{name}");
    }
}

#[tokio::test]
async fn f5_on_one_attachment_in_the_preview_copies_only_that_one() {
    let mut app = app_with_mail_on(PanelSide::Left, true);
    let folder = temp_in_other_panel(&mut app);
    let enter = key(&app, Named::Enter).expect("Enter on the mail");
    drop(app.update(enter));
    drop(app.update(Message::Mail(MailMessage::key(PageKey::Move(Step::Down)))));
    assert_eq!(app.mail.as_ref().unwrap().attachment_cursor(), 1);

    let f5 = key(&app, Named::F5).expect("F5 in the preview");
    drop(app.update(f5));
    let task = app.update_mail(MailMessage::ConfirmAccept);
    settle(&mut app, task).await;
    assert!(folder.path().join(ATTACHMENT_NAMES[1]).exists());
    assert!(!folder.path().join(ATTACHMENT_NAMES[0]).exists());
}

#[tokio::test]
async fn f5_asks_on_a_name_taken_and_the_answer_decides() {
    let mut app = app_with_mail_on(PanelSide::Left, true);
    let folder = temp_in_other_panel(&mut app);
    std::fs::write(folder.path().join(ATTACHMENT_NAMES[0]), b"old").unwrap();

    drop(app.update_mail(MailMessage::SaveAttachments));
    let task = app.update_mail(MailMessage::ConfirmAccept);
    settle(&mut app, task).await;
    assert!(
        app.mail.as_ref().unwrap().move_picker().is_some(),
        "asks about the clash"
    );
    assert!(
        !folder.path().join(ATTACHMENT_NAMES[1]).exists(),
        "nothing yet"
    );

    let replacing = app.update_mail(MailMessage::MenuPicked(
        ncrs_mail_view::CONFLICT_REPLACE.to_owned(),
    ));
    settle(&mut app, replacing).await;
    assert_eq!(
        std::fs::read(folder.path().join(ATTACHMENT_NAMES[0])).unwrap(),
        b"data"
    );
    assert!(folder.path().join(ATTACHMENT_NAMES[1]).exists());
}

#[tokio::test]
async fn f5_on_a_mail_without_attachments_says_so() {
    let mut app = app_with_mail_on(PanelSide::Left, false);
    let _folder = temp_in_other_panel(&mut app);
    drop(app.update_mail(MailMessage::SaveAttachments));
    assert!(app.mail.as_ref().unwrap().confirm().is_none());
    assert!(app.mail.as_ref().unwrap().notice().is_some());
}

mod with_settings_open {
    use super::*;
    use iced::{event, keyboard, Event};

    fn key_event(app: &App, named: Named) -> Option<Message> {
        let key = Key::Named(named);
        let event = Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        });
        app.input.lock().handle(&event, event::Status::Ignored)
    }

    /// What the press of `named` does, the way the keyboard subscription routes it: the escape
    /// table of the input state first, then the bound keys.
    pub(in crate::app::tests::mail_panels_tests) async fn press(app: &mut App, named: Named) {
        app.publish_key_state();
        let message = key_event(app, named).or_else(|| {
            route_key(
                &app.prompt_key_state(),
                Key::Named(named),
                Modifiers::empty(),
            )
        });
        if let Some(pressed) = message {
            let task = app.update(pressed);
            settle(app, task).await;
        }
    }

    pub(in crate::app::tests::mail_panels_tests) async fn settle_message(
        app: &mut App,
        message: Message,
    ) {
        let task = app.update(message);
        settle(app, task).await;
    }

    fn app_with_settings_tab() -> App {
        let mut app = app_with_mail_on(PanelSide::Left, true);
        drop(app.update(Message::Settings(SettingsMessage::Toggle)));
        assert!(app.settings.page.is_some());
        drop(app.update(Message::Panel(PanelMessage::ActivatePanel(PanelSide::Left))));
        assert_eq!(app.shown_tab, ShownTab::Panels);
        app
    }

    fn settings_stay(app: &App, step: &str) {
        println!(
            "{step}: settings {} on the panels {}",
            app.settings.page.is_some(),
            app.shown_tab == ShownTab::Panels
        );
        assert!(
            app.settings.page.is_some(),
            "{step}: the Settings tab closed"
        );
    }

    #[tokio::test]
    async fn answering_a_mail_question_leaves_the_settings_tab_open() {
        for (name, answer) in [
            ("esc", 0),
            ("enter on cancel", 1),
            ("click cancel", 2),
            ("click confirm", 3),
            ("tab then enter", 4),
        ] {
            let mut app = app_with_settings_tab();
            drop(app.update_mail(MailMessage::Delete));
            assert!(app.mail.as_ref().unwrap().confirm().is_some(), "{name}");
            settings_stay(&app, &format!("{name}: asked"));
            match answer {
                0 => press(&mut app, Named::Escape).await,
                1 => press(&mut app, Named::Enter).await,
                2 => {
                    let task = app.update_mail(MailMessage::ConfirmCancel);
                    settle(&mut app, task).await;
                }
                3 => {
                    let task = app.update_mail(MailMessage::ConfirmAccept);
                    settle(&mut app, task).await;
                }
                _ => {
                    press(&mut app, Named::Tab).await;
                    press(&mut app, Named::Enter).await;
                }
            }
            settings_stay(&app, &format!("{name}: answered"));
        }
    }

    #[tokio::test]
    async fn answering_a_question_on_the_page_of_a_mail_that_is_read_leaves_the_settings_tab_open()
    {
        for (name, answer) in [("esc", 0), ("cancel", 1), ("confirm", 2)] {
            let mut app = app_with_settings_tab();
            drop(app.update_mail(MailMessage::OpenBig));
            drop(app.update(Message::ShowTab(ShownTab::Mail)));
            assert_eq!(app.shown_tab, ShownTab::Mail);
            settings_stay(&app, &format!("{name}: reading"));
            drop(app.update_mail(MailMessage::Delete));
            match answer {
                0 => press(&mut app, Named::Escape).await,
                1 => settle_message(&mut app, Message::Mail(MailMessage::ConfirmCancel)).await,
                _ => settle_message(&mut app, Message::Mail(MailMessage::ConfirmAccept)).await,
            }
            settings_stay(&app, &format!("{name}: answered"));
        }
    }

    #[tokio::test]
    async fn the_copy_question_leaves_the_settings_tab_open() {
        let mut app = app_with_settings_tab();
        let _folder = temp_in_other_panel(&mut app);
        drop(app.update_mail(MailMessage::SaveAttachments));
        assert!(app.mail.as_ref().unwrap().confirm().is_some());
        press(&mut app, Named::Escape).await;
        settings_stay(&app, "copy question: esc");
        drop(app.update_mail(MailMessage::SaveAttachments));
        press(&mut app, Named::Tab).await;
        press(&mut app, Named::Enter).await;
        settings_stay(&app, "copy question: confirm by key");
    }

    #[tokio::test]
    async fn the_question_about_a_draft_leaves_the_settings_tab_open() {
        let mut app = app_with_settings_tab();
        drop(app.send_files_by_mail(Vec::new()));
        drop(app.update_mail(MailMessage::key(PageKey::Escape)));
        settings_stay(&app, "draft: asked");
        press(&mut app, Named::Escape).await;
        settings_stay(&app, "draft: esc");
        drop(app.update_mail(MailMessage::key(PageKey::Escape)));
        drop(app.update_mail(MailMessage::key(PageKey::Enter)));
        settings_stay(&app, "draft: enter");
    }
}

mod settings_dialogs {
    use super::with_settings_open::{press, settle_message};
    use super::*;

    fn account() -> ncrs_config::config::MailAccount {
        ncrs_config::config::MailAccount {
            id: "privat".to_owned(),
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

    fn app_asking_to_remove() -> App {
        let mut app = App::with_fixed_panels();
        app.mail_accounts = vec![account()];
        drop(app.show_setting(crate::messages::SettingsFeature::Servers, None));
        assert!(app.settings_shown());
        let asked = ncrs_settings::accounts::AccountsMessage::AskRemove("privat".to_owned());
        drop(app.update(Message::Settings(SettingsMessage::Accounts(asked))));
        assert!(
            app.settings.page.as_ref().unwrap().dialog_is_open(),
            "the question is up"
        );
        app
    }

    #[tokio::test]
    async fn answering_the_question_about_removing_an_account_leaves_the_settings_tab_open() {
        for (name, answer) in [
            ("esc", 0),
            ("click cancel", 1),
            ("enter", 2),
            ("esc with the focus in the rows", 3),
        ] {
            let mut app = app_asking_to_remove();
            match answer {
                0 => press(&mut app, Named::Escape).await,
                3 => {
                    let in_rows = ncrs_settings::focus::Focus {
                        area: ncrs_settings::focus::Area::Rows,
                        ..ncrs_settings::focus::Focus::default()
                    };
                    drop(app.update(Message::Settings(SettingsMessage::SetFocus(in_rows))));
                    press(&mut app, Named::Escape).await;
                    assert!(
                        !app.settings.page.as_ref().unwrap().dialog_is_open(),
                        "{name}: Escape left the question up"
                    );
                }
                1 => {
                    let cancel = Message::Settings(SettingsMessage::Answer(false));
                    settle_message(&mut app, cancel).await;
                }
                _ => press(&mut app, Named::Enter).await,
            }
            println!(
                "{name}: settings {} on the settings tab {} dialog {}",
                app.settings.page.is_some(),
                app.shown_tab == ShownTab::Settings,
                app.page_dialog_is_open()
            );
            assert!(
                app.settings.page.is_some(),
                "{name}: the Settings tab closed"
            );
            assert!(!app.page_dialog_is_open(), "{name}: the question stays");
            assert_eq!(app.mail_accounts.len(), 1, "{name}: the account went");
        }
    }
}

#[test]
fn saving_an_account_on_the_settings_page_keeps_the_page_and_the_mail_panel() {
    let mut app = app_with_mail_on(PanelSide::Right, false);
    drop(app.update(Message::Settings(SettingsMessage::Toggle)));
    assert_eq!(app.shown_tab, ShownTab::Settings);
    app.panels.active = PanelSide::Left;

    drop(app.restart_mail());

    assert_eq!(
        app.shown_tab,
        ShownTab::Settings,
        "the Settings tab went away"
    );
    assert!(app.settings.page.is_some());
    assert_eq!(
        app.mail_side,
        PanelSide::Right,
        "the mail moved to another panel"
    );
    assert_eq!(app.panels.active, PanelSide::Left);
    assert!(app.mail.is_some(), "the mail did not start again");
}

#[test]
fn starting_the_mail_again_keeps_the_open_form_and_the_undo() {
    for restart in [false, true] {
        let mut app = app_with_mail_on(PanelSide::Right, false);
        let app_mail = app.mail.as_mut().unwrap();
        let mut unsent_form = ncrs_mail_view::Compose::new(ncrs_mail_view::Mode::List);
        unsent_form.subject = "unsent subject".to_owned();
        unsent_form.dirty = true;
        app_mail.compose = Some(unsent_form);
        app_mail.mode = ncrs_mail_view::Mode::Compose;
        app_mail.undo = Some(ncrs_mail_view::Undo {
            what: ncrs_mail_view::Done::Deleted,
            mails: Vec::new(),
            now_in: None,
        });

        drop(if restart {
            app.restart_mail()
        } else {
            app.open_all_inboxes()
        });

        let state = app.mail.as_ref().expect("the mail tab is open");
        let form = state.compose.as_ref().expect("the unsent form was lost");
        assert_eq!(form.subject, "unsent subject");
        assert!(form.dirty);
        assert_eq!(state.mode, ncrs_mail_view::Mode::Compose);
        assert!(state.undo.is_some(), "the undo was lost");
    }
}

#[test]
fn starting_the_mail_again_without_an_index_keeps_the_open_form() {
    let mut app = app_with_mail_on(PanelSide::Right, false);
    let mut unsent_form = ncrs_mail_view::Compose::new(ncrs_mail_view::Mode::List);
    unsent_form.subject = "unsent subject".to_owned();
    unsent_form.dirty = true;
    app.mail.as_mut().unwrap().compose = Some(unsent_form);
    app.mail_source = None;
    app.hermes.index_path = None;

    drop(app.restart_mail());

    let state = app.mail.as_ref().expect("the mail tab was dropped");
    let form = state.compose.as_ref().expect("the unsent form was lost");
    assert_eq!(form.subject, "unsent subject");
}
