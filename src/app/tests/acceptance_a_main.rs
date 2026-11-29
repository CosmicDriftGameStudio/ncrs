//! Acceptance shots of the board Main: the Accounts page of the settings, as a tab beside the
//! mail tab, with the table of the three mailboxes and the state of each variant.

use std::sync::Arc;

use crate::app::tests::support::acceptance_a::{self as board, BoardClock};
use crate::app::tests::support::acceptance_a_first_sync::{
    first_sync_accounts, first_sync_board, hermes_reading_mails, ClockOneMinuteBefore,
};
use crate::app::tests::support::acceptance_a_main as figures;
use crate::app::tests::support::shots::{mail_board_app, matches_snapshot};
use crate::app::*;
use crate::messages::SettingsFeature;
use ncrs_settings::accounts::AccountsMessage;

const SERVERS: &str = "
[[servers]]
name = \"nas.local\"
host = \"nas.local\"
user = \"marc\"
path = \"/volume1\"

[[servers]]
name = \"build-01\"
host = \"build-01\"
port = 2222
user = \"marc\"
";

/// The folders the index reads and the load it may take, as the Index page of the board shows.
fn read_folders() -> String {
    let home = if cfg!(windows) {
        "C:/Users/marc"
    } else {
        "/Users/marc"
    };
    format!(
        "
[modules.filing]
load = \"balanced\"

[[modules.filing.locations]]
path = \"{home}/Downloads\"
mode = \"inbox\"

[[modules.filing.locations]]
path = \"{home}/Documents\"
mode = \"archive\"
"
    )
}

/// The settings tab on Accounts, the mail tab open beside it, the mailboxes as the index knows them.
fn accounts_page() -> App {
    let config = crate::config::from_text(&format!("{}{SERVERS}", board::THREE_ACCOUNTS)).unwrap();
    let mut app = App::with_settings_file(SettingsFeature::Servers, Ok(config.clone()))
        .in_language(Language::German);
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = config.mail_accounts;
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.mail_side = PanelSide::Right;
    figures::board_file_tabs(&mut app);
    figures::hermes_learning(&mut app);
    drop(
        app.update(Message::Settings(SettingsMessage::MailFactsLoaded(
            figures::three_accounts(),
        ))),
    );
    app
}

fn select(app: &mut App, id: &str) {
    drop(app.update(Message::Settings(SettingsMessage::Accounts(
        AccountsMessage::Select(id.to_owned()),
    ))));
}

#[test]
fn main_the_accounts_page_with_the_table_of_mailboxes() {
    let mut app = accounts_page();
    select(&mut app, board::PRIVAT);
    matches_snapshot(&app, "acceptance_mail_main");
}

#[test]
fn main_variant_a_gmail_reads_labels_instead_of_folders() {
    let mut app = accounts_page();
    select(&mut app, board::GMAIL);
    matches_snapshot(&app, "acceptance_mail_main_gmail");
}

#[test]
fn main_variant_c_removing_the_firma_account_asks_first() {
    let mut app = accounts_page();
    select(&mut app, board::FIRMA);
    drop(app.update(Message::Settings(SettingsMessage::Accounts(
        AccountsMessage::AskRemove(board::FIRMA.to_owned()),
    ))));
    matches_snapshot(&app, "acceptance_mail_main_remove");
}

/// Privat reads its inbox for the first time: 412 of 2.876 mails, the tab of the list on the left.
pub(in crate::app::tests) fn first_sync_app() -> App {
    let source = first_sync_board().shared();
    let mut app = mail_board_app();
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = crate::config::from_text(board::THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.mail_source = Some(Arc::clone(&source));
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::Folder {
            account: board::PRIVAT.to_owned(),
            folder: board::INBOX.to_owned(),
        },
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    app.publish_key_state();
    drop(app.update_mail(ncrs_mail_view::run_job(
        source.as_ref(),
        ncrs_mail_view::Job::Boxes,
    )));
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), list)));
    app.wall_clock = Arc::new(ClockOneMinuteBefore);
    drop(app.update_mail(ncrs_mail_view::Message::Event(
        ncrs_mail_view::MailEvent::Progress(ncrs_mail_view::SyncProgress {
            account: board::PRIVAT.to_owned(),
            folder: board::INBOX.to_owned(),
            done: 0,
            of: 2876,
        }),
    )));
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update_mail(ncrs_mail_view::Message::Event(
        ncrs_mail_view::MailEvent::Progress(ncrs_mail_view::SyncProgress {
            account: board::PRIVAT.to_owned(),
            folder: board::INBOX.to_owned(),
            done: 412,
            of: 2876,
        }),
    )));
    let first = app.mail.as_ref().unwrap().current().unwrap().id;
    drop(app.update_mail(ncrs_mail_view::run_job(
        source.as_ref(),
        ncrs_mail_view::Job::Body(first),
    )));
    let now = app.wall_clock.now();
    app.hermes
        .filing_status
        .set_snapshot(hermes_reading_mails(), now);
    app
}

#[test]
fn first_sync_the_inbox_loads_while_the_user_keeps_working() {
    matches_snapshot(&first_sync_app(), "acceptance_mail_first_sync");
}

/// The settings tab on Accounts while Privat reads, the mail tab (the list of Privat) beside it.
pub(in crate::app::tests) fn first_sync_settings(feature: SettingsFeature) -> App {
    let mut reading = first_sync_app();
    let config =
        crate::config::from_text(&format!("{}{}", board::THREE_ACCOUNTS, read_folders())).unwrap();
    let mut app =
        App::with_settings_file(feature, Ok(config.clone())).in_language(Language::German);
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = config.mail_accounts;
    app.mail_source = reading.mail_source.take();
    app.mail = reading.mail.take();
    app.mail_side = PanelSide::Left;
    app.home = PathBuf::from("/Users/marc");
    app.hermes = reading.hermes;
    figures::hermes_learning(&mut app);
    app.hermes.filing_config.load = ncrs_pipeline::Load::Balanced;
    app.panels.right.path = app.home.join("files");
    drop(
        app.update(Message::Settings(SettingsMessage::MailFactsLoaded(
            first_sync_accounts(),
        ))),
    );
    app
}

#[test]
fn first_sync_part_accounts_privat_reads_gmail_and_firma_wait() {
    let mut app = first_sync_settings(SettingsFeature::Servers);
    select(&mut app, board::PRIVAT);
    matches_snapshot(&app, "acceptance_mail_first_sync_accounts");
}
