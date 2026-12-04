//! The words around the sign-in in the browser: the wait row on the page and why a sign-in failed.

use iced::Element;
use ncrs_config::config::MailKind;
use ncrs_i18n::fill_template;
use ncrs_i18n::{Language, Msg};
use ncrs_mail::MailError;
use ncrs_ui_kit::connect_rows::{
    connected_row, failure_rows, wait_row, ConnectedRow, FailureRow, WaitRow,
};
use ncrs_ui_kit::palette::Palette;

use super::{AccountCard, AccountsMessage, Phase};
use crate::message::SettingsMessage;

type Message = SettingsMessage;

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

/// A new Outlook mailbox waits for the browser: the page shows the wait row, not the dialog.
pub fn is_waiting_for_browser(card: &AccountCard) -> bool {
    card.kind == MailKind::Outlook && card.editing.is_none() && card.phase == Phase::SigningIn
}

fn is_sign_in_failure(error: &MailError) -> bool {
    matches!(
        error,
        MailError::LoginCancelled | MailError::AccessDenied | MailError::TimedOut
    )
}

/// A new Outlook mailbox whose browser sign-in ended with one of the three failures: the page
/// shows the reason with its retry under the tiles.
fn has_failed_in_browser(card: &AccountCard) -> bool {
    card.kind == MailKind::Outlook
        && card.editing.is_none()
        && card.phase == Phase::Idle
        && card.error.as_ref().is_some_and(is_sign_in_failure)
}

/// The page, not the dialog, shows the state of the sign-in of a new Outlook mailbox.
pub fn shows_sign_in_row(card: &AccountCard) -> bool {
    is_waiting_for_browser(card) || has_failed_in_browser(card) || has_connected(card)
}

/// A new mailbox is saved and its first sync starts.
fn has_connected(card: &AccountCard) -> bool {
    card.connected && card.editing.is_none()
}

fn connected<'a>(
    card: &AccountCard,
    index_missing: bool,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    if index_missing {
        return connected_row(
            ConnectedRow {
                text: lang.text(Msg::MailViewNoIndexTitle).to_owned(),
                warning: true,
                note: Some(lang.text(Msg::MailViewNoIndexBlocks).to_owned()),
                open_label: lang.text(Msg::MailViewNoIndexStart).to_owned(),
                on_open: Some(SettingsMessage::OpenIndexSetup),
            },
            palette,
        );
    }
    connected_row(
        ConnectedRow {
            warning: false,
            note: None,
            text: format!(
                "\u{2713} {}",
                fill_template(
                    lang.text(Msg::SettingsAccountsConnectedFirstSync),
                    &[("{address}", card.address.trim())],
                )
            ),
            open_label: lang.text(Msg::SettingsAccountsOpenAccount).to_owned(),
            on_open: card
                .announce
                .clone()
                .map(|id| send(AccountsMessage::OpenAccount(id))),
        },
        palette,
    )
}

/// The row under the tiles: the wait while the browser is open, the reason after a failure.
pub fn sign_in_row<'a>(
    card: &AccountCard,
    index_missing: bool,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    if has_connected(card) {
        return Some(connected(card, index_missing, lang, palette));
    }
    if is_waiting_for_browser(card) {
        return Some(browser_wait(lang, palette));
    }
    let error = card
        .error
        .as_ref()
        .filter(|_| has_failed_in_browser(card))?;
    sign_in_failure(error, lang, palette)
}

/// The row under the tiles while the browser is open.
pub fn browser_wait<'a>(lang: Language, palette: &Palette) -> Element<'a, Message> {
    wait_row(
        WaitRow {
            title: lang.text(Msg::SettingsAccountsWaitTitle).to_owned(),
            note: lang.text(Msg::SettingsAccountsWaitNote).to_owned(),
            copy_label: lang.text(Msg::SettingsAccountsCopyLink).to_owned(),
            cancel_label: lang.text(Msg::DialogCancel).to_owned(),
            on_copy: send(AccountsMessage::CopyLink),
            on_cancel: send(AccountsMessage::CancelWait),
        },
        palette,
    )
}

fn failure_of(error: &MailError, lang: Language) -> Option<FailureRow<Message>> {
    let (word, reasons) = match error {
        MailError::LoginCancelled => (
            Msg::SettingsAccountsFailCancelledWord,
            vec![Msg::SettingsAccountsFailCancelledReason],
        ),
        MailError::AccessDenied => (
            Msg::SettingsAccountsFailDeniedWord,
            vec![
                Msg::SettingsAccountsFailDeniedReason,
                Msg::SettingsAccountsFailDeniedAction,
            ],
        ),
        MailError::TimedOut => (
            Msg::SettingsAccountsFailTimedOutWord,
            vec![Msg::SettingsAccountsFailTimedOutReason],
        ),
        _ => return None,
    };
    Some(FailureRow {
        word: lang.text(word).to_owned(),
        reasons: reasons
            .into_iter()
            .map(|reason| lang.text(reason).to_owned())
            .collect(),
        retry: Some((
            lang.text(Msg::SettingsAccountsRetry).to_owned(),
            send(AccountsMessage::SignIn),
        )),
    })
}

/// The reason a browser sign-in failed with its way to try again, for the three that have words of
/// their own.
pub fn sign_in_failure<'a>(
    error: &MailError,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    failure_of(error, lang).map(|row| failure_rows(vec![row], palette))
}

/// All three reasons under each other.
pub fn every_sign_in_failure<'a>(lang: Language, palette: &Palette) -> Element<'a, Message> {
    let rows = [
        MailError::LoginCancelled,
        MailError::AccessDenied,
        MailError::TimedOut,
    ]
    .iter()
    .filter_map(|error| failure_of(error, lang))
    .collect();
    failure_rows(rows, palette)
}
