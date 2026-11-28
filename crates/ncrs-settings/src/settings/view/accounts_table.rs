//! The table of mailboxes on the Accounts page and, under it, the settings of
//! the row that is chosen: login, folders, period, learning, sending and the
//! account itself.

use iced::Length;

use super::*;
use crate::accounts::view::since_label;
use crate::accounts::{error_text, AccountsMessage};
use crate::facts::{MailAccountFacts, MailFacts, MailLearning, MailSyncState};
use ncrs_config::config::{MailAccount, MailKind, MailSince};
use ncrs_config::SettingsFeature;
use ncrs_ui_kit::data_table::{data_table, SortMark, TableCell, TableColumn, TableRow};
use ncrs_ui_kit::format::{grouped, size_shown};
use ncrs_ui_kit::setting_rows::{RowButton, RowLayout};

/// How wide the seven columns are: the address takes what is left, the
/// short cells have a fixed width.
const COLUMN_WIDTHS: [Length; 7] = [
    Length::Fill,
    Length::Fixed(106.0),
    Length::Fixed(96.0),
    Length::Fixed(64.0),
    Length::Fixed(64.0),
    Length::Fixed(90.0),
    Length::Fixed(44.0),
];

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

/// The words for the folders an account reads.
pub fn folders_text(account: &MailAccount, lang: Language) -> String {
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

fn login_text(kind: MailKind, lang: Language) -> &'static str {
    lang.text(match kind {
        MailKind::Outlook => Msg::SettingsAccountsAuthOutlook,
        MailKind::Gmail => Msg::SettingsAccountsAuthGmail,
        MailKind::Imap => Msg::SettingsAccountsAuthImap,
    })
}

fn range_text(account: &MailAccount, facts: Option<&MailAccountFacts>, lang: Language) -> String {
    let since = since_text(account.since, lang);
    match facts.and_then(|known| known.since_day.as_deref()) {
        Some(day) => fill_template(
            lang.text(Msg::SettingsAccountsRangeFrom),
            &[("{since}", &since), ("{day}", day)],
        ),
        None => since,
    }
}

fn sync_text(facts: Option<&MailAccountFacts>, lang: Language) -> String {
    match facts.and_then(|known| known.last_sync.as_deref()) {
        Some(time) => fill_template(
            lang.text(Msg::SettingsAccountsSyncStand),
            &[("{time}", time)],
        ),
        None => lang.text(Msg::SettingsAccountsSyncNever).to_owned(),
    }
}

fn index_text(facts: Option<&MailAccountFacts>, lang: Language) -> String {
    match facts {
        Some(known) => fill_template(
            lang.text(Msg::SettingsAccountsIndexCell),
            &[
                ("{count}", &grouped(known.mails)),
                ("{size}", &size_shown(known.bytes, lang)),
            ],
        ),
        None => "\u{2013}".to_owned(),
    }
}

/// The state of the sync, worded, and whether it is a failure.
fn state_text(
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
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
        MailSyncState::Current if known.new_mails > 0 => (
            fill_template(
                lang.text(Msg::SettingsAccountsStateCurrentNew),
                &[("{count}", &grouped(known.new_mails))],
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
        } => {
            let figures = [("{done}", grouped(*done)), ("{total}", grouped(*total))];
            let mut args: Vec<(&str, &str)> = figures
                .iter()
                .map(|(key, value)| (*key, value.as_str()))
                .collect();
            let minutes = minutes_left.map(|left| left.to_string());
            let msg = match &minutes {
                Some(shown) => {
                    args.push(("{minutes}", shown.as_str()));
                    Msg::SettingsAccountsStateReadingLeft
                }
                None => Msg::SettingsAccountsStateReading,
            };
            (fill_template(lang.text(msg), &args), false)
        }
        MailSyncState::WaitsFor(name) => (
            fill_template(
                lang.text(Msg::SettingsAccountsStateWaitsFor),
                &[("{name}", name)],
            ),
            false,
        ),
        MailSyncState::Failed(error) => (error_text(error, &account.imap.host, lang), true),
    }
}

fn column(title: Msg, width: Length, lang: Language) -> TableColumn<Message> {
    TableColumn {
        title: lang.text(title).to_owned(),
        width,
        align_right: false,
        sort: SortMark::None,
        on_press: None,
    }
}

/// The id of the chosen row: the saved one, else the first.
pub fn chosen<'a>(accounts: &'a [MailAccount], selected: Option<&str>) -> Option<&'a MailAccount> {
    selected
        .and_then(|id| accounts.iter().find(|account| account.id == id))
        .or_else(|| accounts.first())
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
        Msg::SettingsAccountsColLogin,
        Msg::SettingsAccountsColFolders,
        Msg::SettingsAccountsColRange,
        Msg::SettingsAccountsColSync,
        Msg::SettingsAccountsColIndex,
        Msg::SettingsAccountsColState,
    ];
    let columns: Vec<TableColumn<Message>> = titles
        .into_iter()
        .zip(COLUMN_WIDTHS)
        .map(|(title, width)| column(title, width, lang))
        .collect();
    let rows = accounts
        .iter()
        .map(|account| {
            let facts = view.facts.mail.of(&account.id);
            let (state, failed) = state_text(account, facts, lang);
            TableRow {
                cells: vec![
                    TableCell::plain(account.name.clone()),
                    TableCell::plain(login_text(account.kind, lang)),
                    TableCell::plain(folders_text(account, lang)),
                    TableCell::plain(range_text(account, facts, lang)),
                    TableCell::plain(sync_text(facts, lang)),
                    TableCell::plain(index_text(facts, lang)),
                    TableCell {
                        text: state,
                        color: failed.then_some(palette.error),
                    },
                ],
                is_cursor: account.id == chosen_id,
                on_press: Some(send(AccountsMessage::Select(account.id.clone()))),
                on_right_press: None,
            }
        })
        .collect();
    SettingRow {
        layout: RowLayout::Bare,
        ..SettingRow::text(String::new(), None, data_table(&columns, rows, palette))
    }
}

/// "Im Index zusammen": the sums over all mailboxes; none before the app
/// knows any.
pub fn total_row<'a>(view: &SettingsView<'a>) -> Option<SettingRow<'a>> {
    let mail: &MailFacts = &view.facts.mail;
    if mail.accounts.is_empty() {
        return None;
    }
    let since_day = mail
        .accounts
        .iter()
        .find_map(|facts| facts.since_day.clone())
        .unwrap_or_default();
    let text = fill_template(
        view.lang.text(Msg::SettingsAccountsIndexTotal),
        &[
            ("{count}", &grouped(mail.mails())),
            ("{day}", &since_day),
            ("{attachments}", &grouped(mail.with_attachments())),
            ("{size}", &size_shown(mail.bytes(), view.lang)),
        ],
    );
    Some(SettingRow::adding_buttons(
        Some(text),
        None,
        Vec::new(),
        view.palette,
    ))
}

/// The settings of the chosen mailbox.
pub fn detail_rows<'a>(view: &SettingsView<'a>, account: &MailAccount) -> Vec<SettingRow<'a>> {
    let (lang, palette) = (view.lang, view.palette);
    let facts = view.facts.mail.of(&account.id);
    let id = account.id.clone();
    let info = |label: Msg, description: String, buttons: Vec<RowButton<Message>>| SettingRow {
        in_command_list: true,
        ..SettingRow::listed_buttons(
            lang.text(label).to_owned(),
            Some(description),
            None,
            buttons,
            palette,
        )
    };
    let button = |label: Msg, message: AccountsMessage| {
        RowButton::new(lang.text(label), Some(send(message)), Tone::Secondary)
    };
    let mut rows = vec![SettingRow::listed_buttons(
        format!("{} \u{b7} {}", account.name, account.address),
        Some(login_text(account.kind, lang).to_owned()),
        None,
        Vec::new(),
        palette,
    )];
    rows.push(info(
        Msg::SettingsAccountsColLogin,
        lang.text(if account.kind == MailKind::Outlook {
            Msg::SettingsAccountsAuthNoteOutlook
        } else {
            Msg::SettingsAccountsAuthNotePassword
        })
        .to_owned(),
        vec![button(
            Msg::SettingsAccountsSignInAgain,
            AccountsMessage::Edit(id.clone()),
        )],
    ));
    rows.push(info(
        Msg::SettingsAccountsFieldFolders,
        format!(
            "{} \u{b7} {}",
            folders_text(account, lang),
            lang.text(Msg::SettingsAccountsFoldersNote)
        ),
        vec![button(
            Msg::SettingsAccountsDetails,
            AccountsMessage::Edit(id.clone()),
        )],
    ));
    rows.push(info(
        Msg::SettingsAccountsSinceTitle,
        format!(
            "{} \u{b7} {}",
            range_text(account, facts, lang),
            lang.text(Msg::SettingsAccountsSinceNote)
        ),
        Vec::new(),
    ));
    rows.extend(learning_rows(view, &id, facts, &info, &button));
    rows.push(info(
        Msg::SettingsAccountsSendTitle,
        format!(
            "{} {}",
            lang.text(Msg::SettingsAccountsSendNote),
            fill_template(
                lang.text(Msg::SettingsAccountsSendSender),
                &[("{address}", account.address.as_str())],
            )
        ),
        Vec::new(),
    ));
    let pause = if account.paused {
        Msg::SettingsAccountsResume
    } else {
        Msg::SettingsAccountsPause
    };
    rows.push(info(
        Msg::SettingsAccountsAccountTitle,
        lang.text(Msg::SettingsAccountsAccountNote).to_owned(),
        vec![
            button(
                Msg::SettingsAccountsOpenInPanel,
                AccountsMessage::OpenInPanel(id.clone()),
            ),
            button(pause, AccountsMessage::TogglePause(id.clone())),
            button(
                Msg::SettingsAccountsRemoveButton,
                AccountsMessage::AskRemove(id),
            ),
        ],
    ));
    rows
}

/// The "Lernen" section: what Hermes does with the mail of the account, or
/// the way to what is missing for it.
fn learning_rows<'a>(
    view: &SettingsView<'a>,
    id: &str,
    facts: Option<&MailAccountFacts>,
    info: &impl Fn(Msg, String, Vec<RowButton<Message>>) -> SettingRow<'a>,
    button: &impl Fn(Msg, AccountsMessage) -> RowButton<Message>,
) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let open_ai = || {
        RowButton::new(
            lang.text(Msg::SettingsAccountsLearnOpenAi),
            Some(SettingsMessage::Select(SettingsFeature::Ai)),
            Tone::Secondary,
        )
    };
    let learning = facts.map(|known| &known.learning);
    let (state, buttons) = match learning {
        None | Some(MailLearning::StartsAfterSync) => (
            lang.text(Msg::SettingsAccountsLearnStarts).to_owned(),
            Vec::new(),
        ),
        Some(MailLearning::HermesOff) => (
            lang.text(Msg::SettingsAccountsLearnHermesOff).to_owned(),
            vec![open_ai()],
        ),
        Some(MailLearning::ModelMissing) => (
            lang.text(Msg::SettingsAccountsLearnModelMissing).to_owned(),
            vec![open_ai()],
        ),
        Some(MailLearning::Running {
            since,
            proposals,
            taken,
            with_ok,
            automatic,
            new,
            server,
        }) => {
            let mut parts = vec![fill_template(
                lang.text(Msg::SettingsAccountsLearnRunning),
                &[("{since}", since)],
            )];
            if let Some(server_name) = server {
                parts.push(fill_template(
                    lang.text(Msg::SettingsAccountsLearnServer),
                    &[("{server}", server_name)],
                ));
            }
            parts.push(fill_template(
                lang.text(Msg::SettingsAccountsLearnCounts),
                &[
                    ("{proposals}", &proposals.to_string()),
                    ("{taken}", &taken.to_string()),
                    ("{with_ok}", &with_ok.to_string()),
                    ("{automatic}", &automatic.to_string()),
                ],
            ));
            if *new > 0 {
                parts.push(fill_template(
                    lang.text(Msg::SettingsAccountsLearnNew),
                    &[("{count}", &new.to_string())],
                ));
            }
            (
                parts.join(" \u{b7} "),
                vec![button(
                    Msg::SettingsAccountsLearnSuggestions,
                    AccountsMessage::ShowSuggestions(id.to_owned()),
                )],
            )
        }
    };
    vec![
        info(
            Msg::SettingsAccountsLearnTitle,
            lang.text(Msg::SettingsAccountsLearnNote).to_owned(),
            Vec::new(),
        ),
        info(Msg::SettingsAccountsLearnLabel, state, buttons),
    ]
}
