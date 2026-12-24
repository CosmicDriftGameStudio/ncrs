//! The words the tab shows that are made of data. Strings the kit takes by reference live
//! in [`Shown`], which `update` keeps current, because the kit's mail pieces hold them for as
//! long as the element lives.

use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::{
    clock_minutes, day_in, home_relative, mail_day, size_compact, stamp_dated_of,
    stamp_with_weekday,
};

use crate::ctx::Ctx;
use crate::message::Scope;
use crate::source::{AccountState, Mailbox, SourceError};
use crate::state::{Failure, State};

#[derive(Debug, Clone, Default)]
pub struct RowText {
    pub date: String,
    pub note: String,
    pub detail: String,
    /// "Stand 13:58" for a mail of an account that cannot be reached.
    pub stand: String,
}

/// What the words of the rows are made of; they are built again only when it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowsKey {
    items_revision: u64,
    lang: Language,
    day: chrono::NaiveDate,
    /// The "Stand 13:58" of each account out of reach.
    stands: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Shown {
    pub rows: Vec<RowText>,
    rows_key: Option<RowsKey>,
    /// Date and clock time of the mail under the cursor.
    pub date: String,
    /// Account and folder of the mail under the cursor.
    pub account_line: String,
    /// "Passwort abgelehnt · Stand 13:58" for the account of the mail under the cursor when it is out
    /// of reach; empty otherwise.
    pub account_trouble: String,
    pub account_alert: String,
    /// `account_line` with "aus dem Index, Stand 13:58" behind it for an account out of reach.
    pub head_place: String,
    pub attachments_title: String,
    /// "Deleted on the server {date}" for the mail under the cursor.
    pub gone_title: String,
    /// "27.11. 14:02 · automatisch · Regel Telekom", what follows "Eingeordnet"; empty when no
    /// run is recorded.
    pub state_line: String,
    /// "Mail verschoben nach Privat › Rechnungen"; empty while the mail lies in an inbox.
    pub moved_line: String,
    /// "Erkannt: Rechnung · 64,00 EUR · 2026-11-27"; empty when the index has nothing.
    pub recognized_line: String,
    /// "Regel: Absender der Mail: …", what the rule that filed the mail looks for.
    pub rule_when: String,
    /// "Eingeordnet → /pfad" per attachment of the body; empty where Hermes has not filed it.
    pub attachment_targets: Vec<String>,
    /// "Anhang Eingeordnet → Rechnung.pdf": the footer of the list, when an attachment is filed.
    pub footer_attachment: String,
    /// "Frühere Mails von {sender}".
    pub earlier_title: String,
    pub earlier_lines: Vec<String>,
    /// The address "Für … immer" names.
    pub images_sender: String,
}

/// What follows the word "Eingeordnet": "27.11. 14:02 · automatisch · Regel Telekom".
fn state_line_of(filing: &crate::source::MailFiling, now: SystemTime, lang: Language) -> String {
    let Some(at) = filing.filed_at else {
        return String::new();
    };
    let mut parts = vec![stamp_dated_of(Some(at), now, lang)];
    match filing.automatic {
        Some(true) => parts.push(lang.text(Msg::MailViewStateAutomatic).to_owned()),
        Some(false) => parts.push(lang.text(Msg::MailViewStateWithOk).to_owned()),
        None => {}
    }
    if let Some(name) = &filing.rule_name {
        parts.push(fill(lang, Msg::MailViewStateRule, &[("{name}", name)]));
    }
    parts.join(" \u{b7} ")
}

pub fn recognized_line_of(filing: &crate::source::MailFiling, lang: Language) -> String {
    let Some(found) = &filing.recognized else {
        return String::new();
    };
    let details: Vec<&str> = [&found.kind, &found.amount, &found.date]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    fill(
        lang,
        Msg::MailViewRecognized,
        &[("{details}", &details.join(" \u{b7} "))],
    )
}

pub fn fill(lang: Language, msg: Msg, values: &[(&str, &str)]) -> String {
    fill_template(lang.text(msg), values)
}

/// A folder as the user reads it: the server's name decoded, and the names every server shares
/// (INBOX, Drafts, Sent, Trash) in the words of `lang`.
pub fn folder_name_shown(raw: &str, lang: Language) -> String {
    ncrs_ui_kit::format::folder_name_shown(raw, lang)
}

/// The label of a folder the list knows, else the shared name of the server's folder.
pub fn folder_shown(mailboxes: &[Mailbox], account: &str, folder: &str, lang: Language) -> String {
    mailboxes
        .iter()
        .find(|mailbox| mailbox.account == account && mailbox.folder == folder)
        .map_or_else(
            || folder_name_shown(folder, lang),
            |mailbox| mailbox.folder_label.clone(),
        )
}

pub fn folder_label<'a>(mailboxes: &'a [Mailbox], account: &str, folder: &'a str) -> &'a str {
    mailboxes
        .iter()
        .find(|mailbox| mailbox.account == account && mailbox.folder == folder)
        .map_or(folder, |mailbox| mailbox.folder_label.as_str())
}

pub fn account_label<'a>(mailboxes: &'a [Mailbox], account: &'a str) -> &'a str {
    mailboxes
        .iter()
        .find(|mailbox| mailbox.account == account)
        .map_or(account, |mailbox| mailbox.account_label.as_str())
}

pub fn path_text(account_label: &str, folder_label: &str) -> String {
    format!("{account_label} \u{203a} {folder_label}")
}

fn gone_text(since: Option<SystemTime>, lang: Language) -> String {
    since.map_or_else(String::new, |at| {
        fill(
            lang,
            Msg::MailViewGoneTitle,
            &[("{date}", &day_in(Some(at), lang))],
        )
    })
}

/// Since when an account is out of reach; `None` while it is in reach.
pub fn trouble_since(state: &AccountState) -> Option<SystemTime> {
    match state {
        AccountState::Ready => None,
        AccountState::PasswordRejected { since }
        | AccountState::SignInExpired { since }
        | AccountState::Unreachable { since, .. }
        | AccountState::KeychainRefused { since }
        | AccountState::SyncFailing { since, .. } => Some(*since),
    }
}

/// "Stand 13:58": what the list shows of an account out of reach is as of that time.
fn stand_text(state: &AccountState, lang: Language) -> String {
    trouble_since(state).map_or_else(String::new, |since| {
        fill(
            lang,
            Msg::FormatStampAsOf,
            &[("{time}", &clock_minutes(Some(since)))],
        )
    })
}

/// The stands the rows show. The list of one folder has the strip over it for that; only a list of
/// several accounts needs the stamp per row to tell which rows are stale.
fn stands(state: &State, lang: Language) -> BTreeMap<String, String> {
    if matches!(state.scope(), Scope::Folder { .. }) {
        return BTreeMap::new();
    }
    let accounts: BTreeSet<&String> = state
        .mailboxes
        .iter()
        .map(|mailbox| &mailbox.account)
        .chain(state.account_states.keys())
        .collect();
    accounts
        .into_iter()
        .map(|account| {
            let stand = stand_text(&state.account_state(account), lang);
            (account.clone(), stand)
        })
        .filter(|(_, stand)| !stand.is_empty())
        .collect()
}

fn refresh_rows(state: &mut State, ctx: &Ctx) {
    let lang = ctx.lang;
    let now: chrono::DateTime<chrono::Local> = ctx.now.into();
    let key = RowsKey {
        items_revision: state.items_revision,
        lang,
        day: now.date_naive(),
        stands: stands(state, lang),
    };
    if state.shown.rows_key.as_ref() == Some(&key) {
        return;
    }
    state.shown.rows = state
        .items
        .iter()
        .map(|item| RowText {
            date: mail_day(item.sent_at, ctx.now, lang),
            note: item.note.clone(),
            detail: if item.gone_since.is_some() {
                gone_text(item.gone_since, lang)
            } else {
                item.detail.clone()
            },
            stand: key.stands.get(&item.account).cloned().unwrap_or_default(),
        })
        .collect();
    state.shown.rows_key = Some(key);
}

/// Brings [`Shown`] up to what the state holds now.
pub fn refresh(state: &mut State, ctx: &Ctx) {
    refresh_rows(state, ctx);
    let lang = ctx.lang;
    let mut shown = Shown {
        rows: std::mem::take(&mut state.shown.rows),
        rows_key: state.shown.rows_key.take(),
        ..Shown::default()
    };
    if let Some(item) = state.current() {
        shown.date = stamp_with_weekday(item.sent_at, lang);
        shown.account_line = path_text(
            &item.account_label,
            folder_label(&state.mailboxes, &item.account, &item.folder),
        );
        shown.gone_title = gone_text(item.gone_since, lang);
        let account_state = state.account_state(&item.account);
        shown.head_place = shown.account_line.clone();
        if let Some(word) = state_word(&account_state) {
            let stand = stand_text(&account_state, lang);
            lang.text(word).clone_into(&mut shown.account_alert);
            shown.account_trouble.clone_from(&stand);
            shown.head_place = fill(
                lang,
                Msg::MailViewPreviewFromIndex,
                &[("{path}", &shown.account_line), ("{stand}", &stand)],
            );
        }
    }
    if let Some(body) = state.body() {
        let total: u64 = body
            .attachments
            .iter()
            .fold(0, |sum, attachment| sum.saturating_add(attachment.size));
        shown.attachments_title = fill(
            lang,
            Msg::MailViewAttachmentsTitle,
            &[
                ("{count}", &body.attachments.len().to_string()),
                ("{size}", &size_compact(total, lang)),
            ],
        );
        if let Some(filing) = &body.filing {
            shown.state_line = state_line_of(filing, ctx.now, lang);
            let lies_in_inbox = state
                .current()
                .and_then(|item| state.mailbox_of(&item.account, &item.folder))
                .is_some_and(|mailbox| mailbox.is_inbox);
            if filing.filed_at.is_some() && !lies_in_inbox {
                shown.moved_line = fill(
                    lang,
                    Msg::MailViewPreviewMoved,
                    &[("{place}", &shown.account_line)],
                );
            }
            shown.recognized_line = recognized_line_of(filing, lang);
            shown.rule_when.clone_from(&filing.rule_when);
        }
        shown.attachment_targets = body
            .attachments
            .iter()
            .map(|attachment| {
                attachment
                    .filed_as
                    .as_ref()
                    .map_or_else(String::new, |path| {
                        fill(
                            lang,
                            Msg::MailViewAttachmentFiled,
                            &[("{path}", &home_relative(path, &ctx.home))],
                        )
                    })
            })
            .collect();
        shown.footer_attachment = body
            .attachments
            .iter()
            .find_map(|attachment| attachment.filed_as.as_ref())
            .and_then(|path| path.file_name())
            .map_or_else(String::new, |name| {
                fill(
                    lang,
                    Msg::MailViewFooterAttachment,
                    &[(
                        "{filed}",
                        &fill(
                            lang,
                            Msg::MailViewAttachmentFiled,
                            &[("{path}", &name.to_string_lossy())],
                        ),
                    )],
                )
            });
        let sender = crate::update::sender_address(&body.from);
        shown.earlier_title = fill(lang, Msg::MailViewEarlierTitle, &[("{sender}", &sender)]);
        shown.earlier_lines = body
            .earlier
            .iter()
            .map(|earlier| {
                format!(
                    "{} \u{b7} {}",
                    earlier.subject,
                    mail_day(earlier.sent_at, ctx.now, lang)
                )
            })
            .collect();
        shown.images_sender = sender;
    }
    state.shown = shown;
}

/// The title of the box over the list of an account that cannot be reached.
pub fn trouble_title(state: &AccountState, lang: Language) -> String {
    match state {
        AccountState::Ready => String::new(),
        AccountState::PasswordRejected { since } => fill(
            lang,
            Msg::MailViewTroublePassword,
            &[("{time}", &clock_minutes(Some(*since)))],
        ),
        AccountState::SignInExpired { since } => fill(
            lang,
            Msg::MailViewTroubleSignIn,
            &[("{time}", &clock_minutes(Some(*since)))],
        ),
        AccountState::Unreachable { host, since } => fill(
            lang,
            Msg::MailViewTroubleUnreachable,
            &[("{host}", host), ("{time}", &clock_minutes(Some(*since)))],
        ),
        AccountState::KeychainRefused { since } => fill(
            lang,
            Msg::MailViewTroubleKeychain,
            &[("{time}", &clock_minutes(Some(*since)))],
        ),
        AccountState::SyncFailing { since, .. } => fill(
            lang,
            Msg::MailViewTroubleSyncFailing,
            &[("{time}", &clock_minutes(Some(*since)))],
        ),
    }
}

/// The word after an account in the mailbox list.
pub fn state_word(state: &AccountState) -> Option<Msg> {
    match state {
        AccountState::Ready => None,
        AccountState::PasswordRejected { .. } => Some(Msg::MailViewStatePassword),
        AccountState::SignInExpired { .. } => Some(Msg::MailViewStateSignIn),
        AccountState::Unreachable { .. } => Some(Msg::MailViewStateUnreachable),
        AccountState::KeychainRefused { .. } => Some(Msg::MailViewStateKeychain),
        AccountState::SyncFailing { .. } => Some(Msg::MailViewStateSyncFailing),
    }
}

/// "Saved Vertrag.txt to Downloads" for one file, "Saved 3 files to Downloads" for more.
pub fn saved_text(files: &[std::path::PathBuf], lang: Language) -> String {
    let name_of = |path: &std::path::PathBuf| {
        path.file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    let folder = files
        .first()
        .and_then(|path| path.parent())
        .and_then(|parent| parent.file_name())
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let what = match files {
        [only] => name_of(only),
        many => fill(
            lang,
            Msg::MailViewFilesMany,
            &[("{count}", &many.len().to_string())],
        ),
    };
    fill(
        lang,
        Msg::MailViewSaved,
        &[("{files}", &what), ("{folder}", &folder)],
    )
}

/// The words for an error of the source, for the status bar; never its Debug form.
pub fn source_error_text(error: &SourceError, lang: Language) -> String {
    failure_text(&Failure::Source(error.clone()), lang)
}

pub fn failure_text(failure: &Failure, lang: Language) -> String {
    match failure {
        Failure::Offline { account_label } => fill(
            lang,
            Msg::MailViewFailureOffline,
            &[("{account}", account_label)],
        ),
        Failure::Source(SourceError::Failed(reason)) => {
            fill(lang, Msg::MailViewFailureFailed, &[("{reason}", reason)])
        }
        Failure::Source(SourceError::NotFound) => {
            lang.text(Msg::MailViewFailureNotFound).to_owned()
        }
        Failure::Source(SourceError::NoIndex) => lang.text(Msg::MailViewNoIndexTitle).to_owned(),
        Failure::Source(SourceError::PasswordRejected) => {
            lang.text(Msg::MailViewStatePassword).to_owned()
        }
        Failure::Source(SourceError::SignInExpired) => {
            lang.text(Msg::MailViewStateSignIn).to_owned()
        }
        Failure::Source(SourceError::KeychainRefused) => {
            lang.text(Msg::MailViewStateKeychain).to_owned()
        }
        Failure::Source(SourceError::Unreachable { .. }) => {
            lang.text(Msg::MailViewStateUnreachable).to_owned()
        }
        Failure::Source(SourceError::Interrupted) => {
            lang.text(Msg::MailViewFailureInterrupted).to_owned()
        }
    }
}

/// The app passes the epoch when an account reads every mail.
pub fn reads_everything(since: SystemTime) -> bool {
    since == SystemTime::UNIX_EPOCH
}

pub fn since_phrase(since: SystemTime, lang: Language) -> String {
    if reads_everything(since) {
        lang.text(Msg::MailViewSinceAll).to_owned()
    } else {
        fill(
            lang,
            Msg::MailViewSinceDay,
            &[("{day}", &day_in(Some(since), lang))],
        )
    }
}

pub fn accounts_phrase(count: usize, lang: Language) -> String {
    if count == 1 {
        lang.text(Msg::MailViewAccountsOne).to_owned()
    } else {
        fill(
            lang,
            Msg::MailViewAccountsMany,
            &[("{count}", &count.to_string())],
        )
    }
}
