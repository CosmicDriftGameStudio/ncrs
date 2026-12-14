//! Acceptance shots of the whole window for the mail boards Connect, FirstSync, Mailboxes, Main
//! and MailView: each is the app in the state its board shows, German, Cosmic, 1740 x 1130.

use std::sync::Arc;

use crate::app::tests::support::acceptance_a::{self as board, BoardClock, BoardSource};
use crate::app::tests::support::shots::{mail_board_app, matches_snapshot};
use crate::app::*;
use ncrs_mail_view::{Job, Message as MailMessage};

fn feed(app: &mut App, source: &Arc<dyn ncrs_mail_view::MailSource>, job: Job) {
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), job)));
}

/// The mail tab on `scope`, list on the left, with the mailboxes and the list read.
fn app_on(source: BoardSource, scope: ncrs_mail_view::Scope) -> App {
    let shared = source.shared();
    let mut app = mail_board_app();
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = crate::config::from_text(board::THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.mail_source = Some(Arc::clone(&shared));
    app.mail = Some(ncrs_mail_view::State::new(
        scope,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    if let Some(state) = app.mail.as_mut() {
        state.preview_open = true;
    }
    app.publish_key_state();
    feed(&mut app, &shared, Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, &shared, list);
    app
}

fn read_current(app: &mut App) {
    let source = app.mail_source.clone().unwrap();
    if let Some(current) = app.mail.as_ref().and_then(|state| state.current()) {
        let job = Job::Body(current.id);
        feed(app, &source, job);
    }
}

fn go_to(app: &mut App, number: i64) {
    let place = app
        .mail
        .as_ref()
        .unwrap()
        .items()
        .iter()
        .position(|mail| mail.id == board::id(number))
        .unwrap();
    drop(app.update_mail(MailMessage::RowPressed(place)));
    read_current(app);
}

#[tokio::test]
async fn mailboxes_the_list_of_all_inboxes_with_its_preview() {
    let mut app = app_on(
        board::all_inboxes_board(),
        ncrs_mail_view::Scope::AllInboxes,
    );
    app.hermes.filing_config.mail_sources = ["privat@outlook.de", "name.privat@gmail.com"]
        .into_iter()
        .map(|account| ncrs_config::config::MailSourceSetting {
            source: ncrs_intake::MailSortSource {
                account: account.to_owned(),
                folder: board::INBOX.to_owned(),
                include: String::new(),
                exclude: String::new(),
                targets: vec![ncrs_index::TargetId::main()],
                watch: true,
            },
            paused: None,
        })
        .collect();
    go_to(&mut app, 11);
    drop(app.update_mail(MailMessage::ToggleMark));
    drop(app.update_mail(MailMessage::ToggleMark));
    go_to(&mut app, 5);
    drop(app.update_mail(MailMessage::FiledToday(1)));
    app.mail.as_mut().unwrap().synced_at = Some(board::at(0, 14, 19));
    matches_snapshot(&app, "acceptance_mail_mailboxes");
}

#[tokio::test]
async fn mail_view_the_mail_read_big_in_a_tab_of_its_own() {
    let mut app = app_on(
        board::reading_board().all_reachable(),
        ncrs_mail_view::Scope::AllInboxes,
    );
    go_to(&mut app, 5);
    drop(app.update_mail(MailMessage::OpenBig));
    read_current(&mut app);
    matches_snapshot(&app, "acceptance_mail_view_read");
}

#[tokio::test]
async fn mail_view_the_mail_of_kunde_petersen_waits_for_the_user() {
    // Firma stays out of reach since 13:58: the folder line says so.
    let mut app = app_on(board::reading_board(), ncrs_mail_view::Scope::AllInboxes);
    go_to(&mut app, 15);
    drop(app.update_mail(MailMessage::OpenBig));
    read_current(&mut app);
    matches_snapshot(&app, "acceptance_mail_view_petersen");
}

#[tokio::test]
async fn mailboxes_the_drive_menu_lists_the_mailboxes_as_a_group() {
    let mut app = app_on(
        board::all_inboxes_board(),
        ncrs_mail_view::Scope::AllInboxes,
    );
    let request = app.panels.next_volume_menu_request();
    let volume = |name: &str, path: &str| ncrs_fs::Volume {
        name: name.into(),
        path: std::path::PathBuf::from(path),
        unmounted: None,
    };
    let facts = ncrs_files::VolumeFacts {
        volumes: vec![
            volume("Macintosh HD", "/"),
            volume("name", "/Users/name"),
            volume(
                "iCloud Drive",
                "~/Library/Mobile Documents/com~apple~CloudDocs",
            ),
            volume("Crypto", "/Volumes/Crypto"),
        ],
        favourites: ["Documents/Rechnungen", "Downloads"]
            .into_iter()
            .map(|path| ncrs_files::volumes_view::FavouriteRow {
                path: std::path::PathBuf::from("~").join(path),
                present: true,
            })
            .collect(),
        saved_servers: vec![ncrs_files::volumes_view::ServerRow {
            label: "nas.local".into(),
            url: std::path::PathBuf::from("sftp://nas.local"),
            server: ServerId::new("name", "nas.local", 22),
            connected: false,
        }],
        mailboxes: app.drive_menu_mailboxes(),
        trash: Some(Msg::TrashTitleEverything),
        ..ncrs_files::VolumeFacts::default()
    };
    drop(
        app.update(Message::Files(ncrs_files::MenuMessage::VolumeMenuFacts {
            request,
            side: PanelSide::Left,
            on_favourites: false,
            facts,
        })),
    );
    matches_snapshot(&app, "acceptance_mail_mailboxes_drive_menu");
}
