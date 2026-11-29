//! The words around the sign-in in the browser: the wait row on the page and why a sign-in failed.

use iced::Element;
use ncrs_config::config::MailKind;
use ncrs_i18n::{Language, Msg};
use ncrs_mail::MailError;
use ncrs_ui_kit::connect_rows::{failure_rows, wait_row, FailureRow, WaitRow};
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

/// The row under the tiles while the browser is open.
pub fn browser_wait<'a>(lang: Language, palette: &Palette) -> Element<'a, Message> {
    wait_row(
        WaitRow {
            title: lang.text(Msg::SettingsAccountsWaitTitle).to_owned(),
            note: lang.text(Msg::SettingsAccountsWaitNote).to_owned(),
            copy_label: lang.text(Msg::SettingsAccountsCopyLink).to_owned(),
            cancel_label: format!("{} [Esc]", lang.text(Msg::DialogCancel)),
            on_copy: send(AccountsMessage::CopyLink),
            on_cancel: send(AccountsMessage::CancelWait),
        },
        palette,
    )
}

fn failure_of(error: &MailError, lang: Language) -> Option<FailureRow<Message>> {
    let (word, reason) = match error {
        MailError::LoginCancelled => (
            Msg::SettingsAccountsFailCancelledWord,
            Msg::SettingsAccountsFailCancelledReason,
        ),
        MailError::AccessDenied => (
            Msg::SettingsAccountsFailDeniedWord,
            Msg::SettingsAccountsFailDeniedReason,
        ),
        MailError::TimedOut => (
            Msg::SettingsAccountsFailTimedOutWord,
            Msg::SettingsAccountsFailTimedOutReason,
        ),
        _ => return None,
    };
    Some(FailureRow {
        word: lang.text(word).to_owned(),
        reason: lang.text(reason).to_owned(),
        retry_label: lang.text(Msg::SettingsAccountsRetry).to_owned(),
        on_retry: send(AccountsMessage::SignIn),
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
