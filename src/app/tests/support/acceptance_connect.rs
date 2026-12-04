//! The Connect board as whole-app pictures: the Accounts page of the settings without a mailbox,
//! beside the two file tabs, and the dialogs the three ways to connect open.

use std::sync::Arc;

use ncrs_config::config::MailKind;
use ncrs_mail::MailError;
use ncrs_settings::accounts::{AccountField, AccountsMessage, Phase};

use super::acceptance_a::BoardClock;
use crate::app::*;
use crate::messages::SettingsFeature;

pub(in crate::app) const OUTLOOK_ADDRESS: &str = "privat@outlook.de";
pub(in crate::app) const GMAIL_ADDRESS: &str = "name.privat@gmail.com";
pub(in crate::app) const IMAP_ADDRESS: &str = "rechnungen@firma.example";
pub(in crate::app) const IMAP_HOST: &str = "mail.firma.example";
const APP_PASSWORD: &str = "abcdefghijklmnop";

const SERVERS: &str = "
[[servers]]
name = \"nas.local\"
host = \"nas.local\"
user = \"name\"
path = \"/volume1/Archiv\"

[[servers]]
name = \"build-01\"
host = \"build-01.local\"
port = 2222
user = \"deploy\"
";

const OUTLOOK_ACCOUNT: &str = "
[[mail.account]]
id = \"privat@outlook.de\"
name = \"Privat\"
address = \"privat@outlook.de\"
kind = \"outlook\"
";

const IMAP_ACCOUNT: &str = "
[[mail.account]]
id = \"rechnungen@firma.example\"
name = \"Firma\"
address = \"rechnungen@firma.example\"
kind = \"imap\"

[mail.account.imap]
host = \"mail.firma.example\"
";

/// The config file has taken the new mailbox: the write answers with it and the page lists it.
fn saved(app: &mut App, account: &str) {
    let config = crate::config::from_text(&format!("{SERVERS}{account}")).unwrap();
    drop(app.update(Message::Settings(SettingsMessage::Written {
        change: SettingChange::MailAccounts(config.mail_accounts.clone()),
        result: Ok(Box::new(config)),
    })));
}

/// The Accounts page of a user without a mailbox: two SFTP servers, no mail account.
pub(in crate::app) fn connect_app() -> App {
    let config = crate::config::from_text(SERVERS).unwrap();
    let mut app =
        App::with_settings_file(SettingsFeature::Servers, Ok(config)).in_language(Language::German);
    app.wall_clock = Arc::new(BoardClock);
    app.home = PathBuf::from("/Users/marc");
    app.panels = Panels::new(
        PanelState::new(PathBuf::from("/Users/marc/Documents")),
        PanelState::new(PathBuf::from("/Users/marc/Downloads")),
        PanelSide::Left,
    );
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app
}

fn accounts(app: &mut App, message: AccountsMessage) {
    drop(app.update(Message::Settings(SettingsMessage::Accounts(message))));
}

fn type_into(app: &mut App, field: AccountField, text: &str) {
    accounts(app, AccountsMessage::Typed(field, text.to_owned()));
}

fn card_of(app: &mut App) -> &mut ncrs_settings::accounts::AccountCard {
    app.settings
        .page
        .as_mut()
        .and_then(|state| state.account.as_mut())
        .expect("a mailbox dialog is open")
}

/// The tile "Outlook" chosen and the address typed; the sign-in runs in the browser, the
/// answer comes with `result` the way the sign-in job delivers it.
pub(in crate::app) fn outlook_app() -> App {
    let mut app = connect_app();
    accounts(&mut app, AccountsMessage::Add(MailKind::Outlook));
    type_into(&mut app, AccountField::Address, OUTLOOK_ADDRESS);
    app
}

/// The browser is open: the job runs and has not answered.
pub(in crate::app) fn outlook_waiting_app() -> App {
    let mut app = outlook_app();
    card_of(&mut app).phase = Phase::SigningIn;
    app
}

/// The browser answered with `error`.
pub(in crate::app) fn outlook_failed_app(error: MailError) -> App {
    let mut app = outlook_waiting_app();
    let generation = card_of(&mut app).generation;
    accounts(
        &mut app,
        AccountsMessage::SignedIn {
            generation,
            result: Err(error),
        },
    );
    app
}

pub(in crate::app) fn gmail_app() -> App {
    let mut app = connect_app();
    accounts(&mut app, AccountsMessage::Add(MailKind::Gmail));
    type_into(&mut app, AccountField::Address, GMAIL_ADDRESS);
    type_into(&mut app, AccountField::Password, APP_PASSWORD);
    app
}

pub(in crate::app) const GMX_ADDRESS: &str = "name.mueller@gmx.de";

/// The IMAP dialog of a known provider: the address alone fills in the servers.
pub(in crate::app) fn imap_app() -> App {
    let mut app = connect_app();
    accounts(&mut app, AccountsMessage::Add(MailKind::Imap));
    type_into(&mut app, AccountField::Address, GMX_ADDRESS);
    type_into(&mut app, AccountField::Password, APP_PASSWORD);
    app
}

/// The IMAP dialog of a company address no provider list knows: the servers are typed.
pub(in crate::app) fn imap_company_app() -> App {
    let mut app = connect_app();
    accounts(&mut app, AccountsMessage::Add(MailKind::Imap));
    type_into(&mut app, AccountField::Address, IMAP_ADDRESS);
    type_into(&mut app, AccountField::Host, IMAP_HOST);
    type_into(&mut app, AccountField::User, IMAP_ADDRESS);
    type_into(&mut app, AccountField::Password, APP_PASSWORD);
    app
}

/// The server answered the check of the IMAP dialog with `error`.
pub(in crate::app) fn imap_failed_app(mut app: App, error: MailError) -> App {
    let card = card_of(&mut app);
    card.phase = Phase::Checking;
    let generation = card.generation;
    accounts(
        &mut app,
        AccountsMessage::Checked {
            generation,
            result: Err(error),
        },
    );
    app
}

/// The sign-in ended well and the config file took the mailbox: the card tells that the first
/// sync starts.
pub(in crate::app) fn outlook_connected_app() -> App {
    let mut app = outlook_app();
    card_of(&mut app).announce = Some(OUTLOOK_ADDRESS.to_owned());
    super::acceptance_a_main::hermes_learning(&mut app);
    saved(&mut app, OUTLOOK_ACCOUNT);
    app
}

/// The server accepted the IMAP login: the check lists the folders, then the config file takes
/// the mailbox.
pub(in crate::app) fn imap_connected_app() -> App {
    let mut app = imap_company_app();
    let card = card_of(&mut app);
    card.phase = Phase::Checking;
    let generation = card.generation;
    accounts(
        &mut app,
        AccountsMessage::Checked {
            generation,
            result: Ok(vec![ncrs_mail::FolderName::from_raw("INBOX")]),
        },
    );
    card_of(&mut app).announce = Some(IMAP_ADDRESS.to_owned());
    super::acceptance_a_main::hermes_learning(&mut app);
    saved(&mut app, IMAP_ACCOUNT);
    app
}
