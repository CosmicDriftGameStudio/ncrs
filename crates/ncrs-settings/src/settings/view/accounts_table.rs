//! The table of mailboxes on the Accounts page and, under it, the settings of
//! the row that is chosen: login, folders, period, learning, sending and the
//! account itself.

use iced::Length;

use super::*;
use crate::accounts::view::since_label;
use crate::accounts::{error_text, AccountsMessage};
use crate::facts::{MailAccountFacts, MailFacts, MailSyncState};
use ncrs_config::config::{MailAccount, MailKind, MailSince};
use ncrs_ui_kit::account_table::{account_table, AccountColumn, AccountRow, Run, RunTone};
use ncrs_ui_kit::format::{grouped, size_compact};
use ncrs_ui_kit::setting_rows::RowLayout;

/// How wide the six columns are: account, sync, sign-in, folders and period are as wide as their
/// longest words need (an address, the state and the time of the last sync, “App password · Gmail”,
/// “12 months · from 2024-03-12”); sync comes second so a narrow window still shows it. The index
/// takes what is left: its figures and the button “Sign in again” stand side by side.
const COLUMN_WIDTHS: [Length; 6] = [
    Length::Fixed(280.0),
    Length::Fixed(310.0),
    Length::Fixed(145.0),
    Length::Fixed(110.0),
    Length::Fixed(170.0),
    Length::Fill,
];

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

/// How many folders an account reads and how many its mailbox has, when the app knows.
pub(in crate::settings::view) fn folder_counts(
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> Option<(usize, usize)> {
    let total = facts.map_or(0, |known| known.folders_total.max(known.folders.len()));
    let read = if account.folders.is_empty() {
        total
    } else {
        account.folders.len()
    };
    (total > 0).then_some((read, total))
}

/// The words for the folders an account reads.
pub fn folders_text(
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
    lang: Language,
) -> String {
    if let Some((read, total)) = folder_counts(account, facts) {
        let message = if account.kind == MailKind::Gmail {
            Msg::SettingsAccountsLabelsOf
        } else {
            Msg::SettingsAccountsFoldersOf
        };
        return fill_template(
            lang.text(message),
            &[
                ("{read}", &read.to_string()),
                ("{total}", &total.to_string()),
            ],
        );
    }
    match account.folders.len() {
        0 => lang.text(Msg::SettingsAccountsFoldersAll).to_owned(),
        1 => lang.text(Msg::SettingsAccountsFoldersOne).to_owned(),
        count => fill_template(
            lang.text(Msg::SettingsAccountsFoldersSome),
            &[("{count}", &count.to_string())],
        ),
    }
}

/// The words for how far back an account reads.
pub fn since_text(since: MailSince, lang: Language) -> String {
    match since {
        MailSince::Months(1) => lang.text(Msg::SettingsAccountsSinceOneMonth).to_owned(),
        MailSince::Months(months) if ![6, 12, 24].contains(&months) => fill_template(
            lang.text(Msg::SettingsAccountsSinceMonths),
            &[("{count}", &months.to_string())],
        ),
        known => lang.text(since_label(known)).to_owned(),
    }
}

pub(in crate::settings::view) fn login_text(kind: MailKind, lang: Language) -> &'static str {
    lang.text(match kind {
        MailKind::Outlook => Msg::SettingsAccountsAuthOutlook,
        MailKind::Gmail => Msg::SettingsAccountsAuthGmail,
        MailKind::Imap => Msg::SettingsAccountsAuthImap,
    })
}

pub(in crate::settings::view) fn range_text(
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
    lang: Language,
) -> String {
    let since = since_text(account.since, lang);
    match facts.and_then(|known| known.since_day.as_deref()) {
        Some(day) => fill_template(
            lang.text(Msg::SettingsAccountsRangeFrom),
            &[("{since}", &since), ("{day}", day)],
        ),
        None => since,
    }
}

pub(in crate::settings::view) fn index_text(
    facts: Option<&MailAccountFacts>,
    lang: Language,
) -> String {
    match facts {
        Some(known) if !never_synced(known) => fill_template(
            lang.text(Msg::SettingsAccountsIndexCellSize),
            &[
                ("{count}", &grouped(known.mails, lang)),
                ("{size}", &size_compact(known.bytes, lang)),
            ],
        ),
        _ => "\u{2013}".to_owned(),
    }
}

/// A mailbox the index has no sync time and no mail of: it was added and never read.
pub(in crate::settings::view) fn never_synced(facts: &MailAccountFacts) -> bool {
    facts.last_sync.is_none() && facts.mails == 0 && facts.new_mails == 0
}

/// The state of the sync, worded, and whether it is a failure.
fn state_text(
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
    index_missing: bool,
    lang: Language,
) -> (String, bool) {
    if account.paused {
        return (
            lang.text(Msg::SettingsAccountsStatePaused).to_owned(),
            false,
        );
    }
    let Some(known) = facts else {
        return ("\u{2013}".to_owned(), false);
    };
    match &known.sync {
        MailSyncState::Current if never_synced(known) => (
            lang.text(if index_missing {
                Msg::SettingsAccountsStateWaitsForIndex
            } else {
                Msg::SettingsAccountsStateNotSynced
            })
            .to_owned(),
            false,
        ),
        MailSyncState::Current if known.new_mails > 0 => (
            fill_template(
                lang.text(Msg::SettingsAccountsStateCurrentNew),
                &[("{count}", &grouped(known.new_mails, lang))],
            ),
            false,
        ),
        MailSyncState::Current => (
            lang.text(Msg::SettingsAccountsStateCurrent).to_owned(),
            false,
        ),
        MailSyncState::Reading {
            done,
            total,
            minutes_left,
        } => (
            match minutes_left {
                Some(minutes) => fill_template(
                    lang.text(Msg::SettingsAccountsStateReadingEta),
                    &[
                        ("{done}", &grouped(*done, lang)),
                        ("{total}", &grouped(*total, lang)),
                        ("{minutes}", &minutes.to_string()),
                    ],
                ),
                None => fill_template(
                    lang.text(Msg::SettingsAccountsStateReading),
                    &[
                        ("{done}", &grouped(*done, lang)),
                        ("{total}", &grouped(*total, lang)),
                    ],
                ),
            },
            false,
        ),
        MailSyncState::WaitsFor(name) => (
            fill_template(
                lang.text(Msg::SettingsAccountsStateWaitsFor),
                &[("{name}", name)],
            ),
            false,
        ),
        MailSyncState::Failed(error) => {
            let words = error_text(error, &account.imap.host, lang);
            let reason = words.split('.').next().unwrap_or(&words);
            let since = known.last_sync.as_deref().unwrap_or("\u{2013}");
            let text = fill_template(
                lang.text(Msg::SettingsAccountsStateFailedSince),
                &[("{reason}", reason), ("{time}", since)],
            );
            (text, true)
        }
    }
}

/// Whether the mailbox is being read right now, so it can be paused from its row.
fn is_reading(account: &MailAccount, facts: Option<&MailAccountFacts>) -> bool {
    !account.paused
        && facts.is_some_and(|known| matches!(known.sync, MailSyncState::Reading { .. }))
}

/// "sofort · 14:19" for the mailboxes that announce new mail, "alle 5 min · Stand 13:58" for the others.
pub(in crate::settings::view) fn sync_text(
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
    lang: Language,
) -> String {
    let Some(time) = facts.and_then(|known| known.last_sync.as_deref()) else {
        return "\u{2013}".to_owned();
    };
    let message = match account.kind {
        MailKind::Imap => Msg::SettingsAccountsSyncPoll,
        MailKind::Outlook | MailKind::Gmail => Msg::SettingsAccountsSyncPush,
    };
    fill_template(lang.text(message), &[("{time}", time)])
}

/// The id of the chosen row: the saved one, else the first.
pub fn chosen<'a>(accounts: &'a [MailAccount], selected: Option<&str>) -> Option<&'a MailAccount> {
    selected
        .and_then(|id| accounts.iter().find(|account| account.id == id))
        .or_else(|| accounts.first())
}

/// The Sync cell: the state, and under it when the last sync was, unless nothing is known of it.
fn sync_runs(state: String, failed: bool, sync: String) -> Vec<Run> {
    let tone = if failed {
        RunTone::Error
    } else {
        RunTone::Normal
    };
    let mut runs = vec![Run::new(state, tone)];
    if sync != "\u{2013}" {
        runs.push(Run::new(sync, RunTone::Dim));
    }
    runs
}

/// The table, one row for each mailbox.
pub fn table_row<'a>(
    view: &SettingsView<'a>,
    accounts: &[MailAccount],
    chosen_id: &str,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let titles = [
        Msg::SettingsAccountsColAccount,
        Msg::SettingsAccountsColSync,
        Msg::SettingsAccountsColLogin,
        Msg::SettingsAccountsColFolders,
        Msg::SettingsAccountsColRange,
        Msg::SettingsAccountsColIndex,
    ];
    let columns: Vec<AccountColumn> = titles
        .into_iter()
        .zip(COLUMN_WIDTHS)
        .map(|(title, width)| AccountColumn {
            title: lang.text(title).to_owned(),
            width,
        })
        .collect();
    let rows = accounts
        .iter()
        .map(|account| {
            let facts = view.facts.mail.of(&account.id);
            let (state, failed) = state_text(account, facts, view.facts.index_missing, lang);
            let plain = |content: String| vec![Run::new(content, RunTone::Normal)];
            AccountRow {
                cells: vec![
                    vec![
                        Run::new(account.name.clone(), RunTone::Bold),
                        Run::new(account.address.clone(), RunTone::Dim),
                    ],
                    sync_runs(state, failed, sync_text(account, facts, lang)),
                    plain(login_text(account.kind, lang).to_owned()),
                    plain(folders_text(account, facts, lang)),
                    plain(range_text(account, facts, lang)),
                    plain(index_text(facts, lang)),
                ],
                button: if failed {
                    Some((
                        lang.text(Msg::SettingsAccountsSignInAgainRow).to_owned(),
                        send(AccountsMessage::Edit(account.id.clone())),
                    ))
                } else if is_reading(account, facts) {
                    Some((
                        lang.text(Msg::SettingsAccountsPause).to_owned(),
                        send(AccountsMessage::TogglePause(account.id.clone())),
                    ))
                } else {
                    None
                },
                is_cursor: account.id == chosen_id,
                on_press: Some(send(AccountsMessage::Select(account.id.clone()))),
            }
        })
        .collect();
    SettingRow {
        layout: RowLayout::Bare,
        ..SettingRow::text(String::new(), None, account_table(&columns, rows, palette))
    }
}

/// "Im Index zusammen": the sums over all mailboxes; none before the app
/// knows any.
pub fn total_row<'a>(view: &SettingsView<'a>) -> Option<SettingRow<'a>> {
    let mail: &MailFacts = &view.facts.mail;
    if mail.accounts.iter().all(never_synced) {
        return None;
    }
    let since_day = mail
        .accounts
        .iter()
        .find_map(|facts| facts.since_day.clone());
    let (message, day) = match &since_day {
        Some(day) => (Msg::SettingsAccountsIndexTotal, day.as_str()),
        None => (Msg::SettingsAccountsIndexTotalNoDay, ""),
    };
    let text = fill_template(
        view.lang.text(message),
        &[
            ("{count}", &grouped(mail.mails(), view.lang)),
            ("{day}", day),
            (
                "{attachments}",
                &grouped(mail.with_attachments(), view.lang),
            ),
            ("{size}", &size_compact(mail.bytes(), view.lang)),
        ],
    );
    Some(SettingRow::adding_buttons(
        Some(text),
        None,
        Vec::new(),
        view.palette,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posteo() -> MailAccount {
        ncrs_config::config::from_text(
            "[[mail.account]]\nid = \"neu@posteo.de\"\nname = \"Posteo\"\naddress = \"neu@posteo.de\"\nkind = \"imap\"\n\n[mail.account.imap]\nhost = \"posteo.de\"\n",
        )
        .unwrap()
        .mail_accounts
        .remove(0)
    }

    #[test]
    fn a_mailbox_without_a_sync_or_mails_is_not_synced_yet_not_current() {
        let account = posteo();
        let facts = MailAccountFacts::default();
        let (state, failed) = state_text(&account, Some(&facts), false, Language::German);
        assert_eq!(state, "erster Abgleich startet gleich");
        assert!(!failed);
    }

    #[test]
    fn a_mailbox_never_read_waits_for_the_index_while_there_is_none() {
        let account = posteo();
        let facts = MailAccountFacts::default();
        let (state, _) = state_text(&account, Some(&facts), true, Language::German);
        assert_eq!(state, "wartet auf den Index");
    }

    #[test]
    fn a_mailbox_never_read_shows_no_zero_figures_in_the_index_column() {
        let facts = MailAccountFacts::default();
        assert_eq!(index_text(Some(&facts), Language::German), "\u{2013}");
    }

    #[test]
    fn a_mailbox_that_synced_is_current() {
        let account = posteo();
        let facts = MailAccountFacts {
            mails: 12,
            last_sync: Some("14:19".to_owned()),
            ..MailAccountFacts::default()
        };
        let (state, _) = state_text(&account, Some(&facts), false, Language::German);
        assert_eq!(state, "aktuell");
    }
}
