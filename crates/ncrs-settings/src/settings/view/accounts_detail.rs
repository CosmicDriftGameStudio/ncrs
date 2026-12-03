//! The settings of the mailbox that is chosen in the table: sign-in, folders,
//! period, attachments, learning, sending and the account itself.

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};

use super::accounts_table::{folder_counts, never_synced, sync_text};
use super::*;
use crate::accounts::error_text;
use crate::accounts::view::since_label;
use crate::accounts::{AccountsMessage, SINCE_CHOICES};
use crate::facts::{MailAccountFacts, MailFolderFact, MailLearning, MailSyncState};
use ncrs_config::config::{MailAccount, MailKind};
use ncrs_config::SettingsFeature;
use ncrs_ui_kit::folder_grid::{folder_grid, FolderCell};
use ncrs_ui_kit::format::{grouped, size_compact};
use ncrs_ui_kit::hermes_kit::{chip, ChipKind};
use ncrs_ui_kit::kit::Check;
use ncrs_ui_kit::setting_rows::{card_title, status_text, RowButton, RowLayout};

/// How wide the controls of the rows are that carry a grid or a choice.
const WIDE_CONTROL: f32 = 640.0;

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

/// A dim line under a control.
fn note<'a>(content: String, palette: &Palette) -> Element<'a, Message> {
    status_text(content, palette.dim_text)
}

/// A control column: the lines right-aligned under each other.
fn stacked<'a>(lines: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(
        lines
            .into_iter()
            .fold(column![].spacing(spacing::M), |all, line| all.push(line))
            .align_x(alignment::Horizontal::Right),
    )
    .width(Length::Fill)
    .align_x(alignment::Horizontal::Right)
    .into()
}

fn row_with<'a>(
    label: String,
    description: String,
    control: Element<'a, Message>,
    width: Option<f32>,
) -> SettingRow<'a> {
    SettingRow {
        in_command_list: true,
        control_width: width,
        ..SettingRow::text(label, Some(description), control)
    }
}

/// The settings of the chosen mailbox.
pub fn detail_rows<'a>(view: &SettingsView<'a>, account: &MailAccount) -> Vec<SettingRow<'a>> {
    let (lang, palette) = (view.lang, view.palette);
    let facts = view.facts.mail.of(&account.id);
    let id = account.id.clone();
    let button = |label: Msg, message: AccountsMessage| {
        RowButton::new(lang.text(label), Some(send(message)), Tone::Secondary)
    };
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
    let mut rows = Vec::new();
    let failed = facts.is_some_and(|known| matches!(known.sync, MailSyncState::Failed(_)));
    if failed {
        rows.extend(repair_rows(view, account, facts));
    }
    rows.push(info(
        Msg::SettingsAccountsColLogin,
        lang.text(if account.kind == MailKind::Outlook {
            Msg::SettingsAccountsAuthNoteOutlook
        } else {
            Msg::SettingsAccountsAuthNotePassword
        })
        .to_owned(),
        vec![button(
            Msg::SettingsAccountsSignInAgainRow,
            AccountsMessage::Edit(id.clone()),
        )],
    ));
    rows.push(folders_row(view, account, facts));
    rows.push(since_row(view, account, facts));
    rows.push(attachments_row(view, account, facts));
    rows.push(learning_row(view, account, facts));
    rows.push(row_with(
        lang.text(Msg::SettingsAccountsSendTitle).to_owned(),
        lang.text(Msg::SettingsAccountsSendNote).to_owned(),
        note(
            fill_template(
                lang.text(Msg::SettingsAccountsSendSender),
                &[("{address}", account.address.as_str())],
            ),
            palette,
        ),
        Some(WIDE_CONTROL),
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
    for row in &mut rows {
        row.layout = RowLayout::CardForm;
    }
    rows
}

/// What is wrong with the sign-in and where to put it right: for an app password the field with
/// the test and Save right in the details, for Outlook the button that signs in again.
fn repair_rows<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> Vec<SettingRow<'a>> {
    let (lang, palette) = (view.lang, view.palette);
    let Some(MailSyncState::Failed(sync_error)) = facts.map(|known| &known.sync) else {
        return Vec::new();
    };
    let last_sync = facts.and_then(|known| known.last_sync.as_deref());
    let since = last_sync.unwrap_or("\u{2013}");
    let full_reason = error_text(sync_error, &account.imap.host, lang);
    let reason = full_reason.split('.').next().unwrap_or(&full_reason);
    let state = SettingRow {
        in_command_list: true,
        ..SettingRow::text(
            lang.text(Msg::SettingsAccountsStateTitle).to_owned(),
            None,
            iced::widget::text({
                let failed = fill_template(
                    lang.text(Msg::SettingsAccountsStateFailedSince),
                    &[("{reason}", reason), ("{time}", since)],
                );
                match last_sync {
                    Some(_) => format!("{failed} \u{b7} {}", sync_text(account, facts, lang)),
                    None => failed,
                }
            })
            .size(font_size::BODY)
            .color(palette.error)
            .into(),
        )
    };
    if account.kind == MailKind::Outlook {
        return vec![state];
    }
    let draft = view.state.account.as_ref().filter(|open| {
        open.inline
            && open
                .editing
                .as_ref()
                .is_some_and(|saved| saved.id == account.id)
    });
    let typed = draft
        .map(|open| open.password.expose().to_owned())
        .unwrap_or_default();
    let account_id = account.id.clone();
    let password_field = kit::secret_field(
        "",
        &typed,
        "mail-account-repair",
        Some({
            let id = account_id.clone();
            move |text: String| send(AccountsMessage::RepairTyped(id.clone(), text))
        }),
        send(AccountsMessage::Check),
        palette,
    );
    let shown_field = if draft.is_some_and(|open| open.error.is_some()) {
        ncrs_ui_kit::connect_rows::error_outlined(password_field, palette)
    } else {
        password_field
    };
    let can_check = draft.is_some_and(|open| open.can_check());
    let can_save = draft.is_some_and(|open| open.can_save());
    let buttons = iced::widget::row![
        kit::button(
            lang.text(Msg::SettingsAccountsCheck),
            can_check.then(|| send(AccountsMessage::Check)),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            lang.text(Msg::SettingsAccountsSave),
            can_save.then(|| send(AccountsMessage::Save)),
            Tone::Primary,
            palette,
        ),
    ]
    .spacing(spacing::M);
    let mut lines: Vec<Element<'a, Message>> = vec![shown_field, buttons.into()];
    if let Some(open) = draft {
        if let Some(failure) = &open.error {
            lines.push(kit::error_line(
                error_text(failure, &account.imap.host, lang),
                palette,
            ));
        } else if open.folders.is_some() {
            lines.push(ncrs_ui_kit::success_line::success_line(
                fill_template(
                    lang.text(Msg::SettingsAccountsRepairConnected),
                    &[("{address}", account.address.as_str())],
                ),
                palette,
            ));
        }
    }
    let password = row_with(
        lang.text(Msg::SettingsAccountsFieldPasswordImap).to_owned(),
        fill_template(
            lang.text(Msg::SettingsAccountsRepairNote),
            &[("{host}", account.imap.host.as_str())],
        ),
        column(lines).spacing(spacing::M).into(),
        Some(WIDE_CONTROL),
    );
    vec![state, password]
}

/// "PRIVAT · privat@outlook.de" with how the account signs in at the right.
/// The head band of the details card: name and address, how the mailbox signs in at the right.
pub fn detail_card_title(view: &SettingsView<'_>, account: &MailAccount) -> String {
    let how = match account.kind {
        MailKind::Outlook => Msg::SettingsAccountsCardNoteOutlook,
        MailKind::Gmail => Msg::SettingsAccountsAuthGmail,
        MailKind::Imap => Msg::SettingsAccountsAuthImap,
    };
    card_title(
        &format!("{} \u{b7} {}", account.name, account.address),
        view.lang.text(how),
    )
}

/// The mails of the folders the account reads; a folder left out does not count.
fn read_mails(account: &MailAccount, listed: &[MailFolderFact]) -> u64 {
    listed
        .iter()
        .filter(|folder| account.folders.is_empty() || account.folders.contains(&folder.name))
        .map(|folder| folder.mails)
        .sum()
}

/// The folders as a grid with their mail counts; without a list from the
/// server only the words and a button for the dialog.
fn folders_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let gmail = account.kind == MailKind::Gmail;
    let title = lang.text(if gmail {
        Msg::SettingsAccountsLabelsReadTitle
    } else {
        Msg::SettingsAccountsFoldersReadTitle
    });
    let count = folder_counts(account, facts)
        .map(|(read, total)| {
            fill_template(
                lang.text(Msg::SettingsAccountsFoldersOf),
                &[
                    ("{read}", &read.to_string()),
                    ("{total}", &total.to_string()),
                ],
            )
        })
        .unwrap_or_default();
    let label = format!("{title} {count}");
    let help = lang.text(Msg::SettingsAccountsFoldersHelp).to_owned();
    let listed = facts.map(|known| known.folders.as_slice()).unwrap_or(&[]);
    if listed.is_empty() {
        return SettingRow {
            in_command_list: true,
            ..SettingRow::listed_buttons(
                label,
                Some(help),
                None,
                vec![RowButton::new(
                    lang.text(Msg::SettingsAccountsDetails),
                    Some(send(AccountsMessage::Edit(account.id.clone()))),
                    Tone::Secondary,
                )],
                palette,
            )
        };
    }
    let reads =
        |name: &str| account.folders.is_empty() || account.folders.iter().any(|f| f == name);
    let names: Vec<&str> = listed.iter().map(|folder| folder.name.as_str()).collect();
    let cells = listed
        .iter()
        .map(|folder| {
            let after: Vec<String> = names
                .iter()
                .filter(|name| (**name == folder.name) != reads(name))
                .map(|name| (*name).to_owned())
                .collect();
            let everything = after.len() == names.len();
            FolderCell {
                name: folder.label.clone(),
                count: grouped(folder.mails, lang),
                read: reads(&folder.name),
                left_out: lang.text(Msg::SettingsAccountsFolderExcluded).to_owned(),
                on_toggle: send(AccountsMessage::SetFolders(
                    account.id.clone(),
                    if everything { Vec::new() } else { after },
                )),
            }
        })
        .collect();
    let mut lines = vec![folder_grid(cells, palette)];
    let note_text = match facts {
        Some(known) if gmail => fill_template(
            lang.text(Msg::SettingsAccountsLabelsOnceNote),
            &[
                (
                    "{labels}",
                    &grouped(read_mails(account, &known.folders), lang),
                ),
                ("{mails}", &grouped(known.mails, lang)),
                ("{size}", &size_compact(known.bytes, lang)),
            ],
        ),
        _ => lang.text(Msg::SettingsAccountsFoldersKeptNote).to_owned(),
    };
    lines.push(
        iced::widget::text(note_text)
            .size(font_size::BODY)
            .color(palette.dim_text)
            .width(Length::Fill)
            .into(),
    );
    row_with(
        label,
        help,
        column(lines).spacing(spacing::M).into(),
        Some(WIDE_CONTROL),
    )
}

fn since_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let options: Vec<(&str, Message)> = SINCE_CHOICES
        .into_iter()
        .map(|since| {
            (
                lang.text(since_label(since)),
                send(AccountsMessage::SetSince(account.id.clone(), since)),
            )
        })
        .collect();
    let selected = SINCE_CHOICES
        .iter()
        .position(|since| *since == account.since)
        .unwrap_or(SINCE_CHOICES.len() - 1);
    let mut lines = vec![kit::segmented(&options, selected, true, palette)];
    if let Some(known) = facts.filter(|known| !never_synced(known)) {
        if let Some(day) = known.since_day.as_deref() {
            lines.push(note(
                fill_template(
                    lang.text(Msg::SettingsAccountsSinceStats),
                    &[
                        ("{day}", day),
                        ("{mails}", &grouped(known.mails, lang)),
                        ("{size}", &size_compact(known.bytes, lang)),
                    ],
                ),
                palette,
            ));
        }
    }
    row_with(
        lang.text(Msg::SettingsAccountsSinceTitle).to_owned(),
        lang.text(Msg::SettingsAccountsSinceNote).to_owned(),
        stacked(lines),
        Some(WIDE_CONTROL),
    )
}

fn attachments_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let toggle = row![
        note(
            lang.text(Msg::SettingsAccountsAttachmentsToggle).to_owned(),
            palette
        ),
        kit::checkbox(
            if account.skip_attachments {
                Check::Off
            } else {
                Check::On
            },
            Some(send(AccountsMessage::SetSkipAttachments(
                account.id.clone(),
                !account.skip_attachments,
            ))),
            palette,
        ),
        note(
            lang.text(if account.skip_attachments {
                Msg::SettingsAccountsSwitchOff
            } else {
                Msg::SettingsAccountsSwitchOn
            })
            .to_owned(),
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let mut lines: Vec<Element<'a, Message>> = vec![toggle.into()];
    if let Some(known) = facts.filter(|known| !never_synced(known)) {
        lines.push(note(
            fill_template(
                lang.text(Msg::SettingsAccountsAttachmentsStats),
                &[
                    ("{count}", &grouped(known.with_attachments, lang)),
                    ("{size}", &size_compact(known.attachment_bytes, lang)),
                    ("{text}", &size_compact(known.text_bytes, lang)),
                ],
            ),
            palette,
        ));
    }
    row_with(
        lang.text(Msg::SettingsAccountsFieldAttachments).to_owned(),
        lang.text(Msg::SettingsAccountsAttachmentsHelp).to_owned(),
        stacked(lines),
        Some(WIDE_CONTROL),
    )
}

/// What Hermes does with the mail of the account: the box, the state in
/// words, the new proposals and the way to what is missing.
fn learning_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let id = account.id.as_str();
    let open_ai = || {
        kit::text_link(
            lang.text(Msg::SettingsAccountsLearnOpenAi),
            SettingsMessage::Select(SettingsFeature::Ai),
            palette,
        )
    };
    let learning = facts.map(|known| &known.learning);
    let mut below: Vec<Element<'a, Message>> = Vec::new();
    let mut link_inline = false;
    let waiting_for_model = matches!(
        learning,
        Some(MailLearning::HermesOff | MailLearning::ModelMissing)
    );
    let state = match learning {
        None | Some(MailLearning::StartsAfterSync) => {
            lang.text(Msg::SettingsAccountsLearnStarts).to_owned()
        }
        Some(MailLearning::HermesOff) => {
            below.push(kit::button(
                lang.text(Msg::SettingsAccountsLearnTurnOnHermes),
                Some(SettingsMessage::Select(SettingsFeature::Ai)),
                Tone::Secondary,
                palette,
            ));
            lang.text(Msg::SettingsAccountsLearnHermesOff).to_owned()
        }
        Some(MailLearning::ModelMissing) => {
            below.push(kit::button(
                lang.text(Msg::SettingsAccountsLearnLoadModel),
                Some(SettingsMessage::Select(SettingsFeature::Index)),
                Tone::Secondary,
                palette,
            ));
            lang.text(Msg::SettingsAccountsLearnModelMissing).to_owned()
        }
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
            let counts = fill_template(
                lang.text(Msg::SettingsAccountsLearnCounts),
                &[
                    ("{proposals}", &proposals.to_string()),
                    ("{taken}", &taken.to_string()),
                    ("{with_ok}", &with_ok.to_string()),
                    ("{automatic}", &automatic.to_string()),
                ],
            );
            if let Some(server_name) = server {
                parts.push(fill_template(
                    lang.text(Msg::SettingsAccountsLearnServer),
                    &[("{server}", server_name)],
                ));
                link_inline = true;
            } else {
                parts.push(counts);
            }
            let mut actions = row![]
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center);
            if *new > 0 {
                actions = actions.push(chip(
                    &fill_template(
                        lang.text(Msg::SettingsAccountsLearnNew),
                        &[("{count}", &new.to_string())],
                    ),
                    ChipKind::Automatic,
                    None,
                    palette,
                ));
            }
            actions = actions.push(kit::button(
                lang.text(Msg::SettingsAccountsLearnSuggestions),
                Some(send(AccountsMessage::ShowSuggestions(id.to_owned()))),
                Tone::Secondary,
                palette,
            ));
            below.push(actions.into());
            parts.join(" \u{b7} ")
        }
    };
    let mut lines: Vec<Element<'a, Message>> = vec![
        row![
            kit::checkbox(
                if account.learn && !waiting_for_model {
                    Check::On
                } else {
                    Check::Off
                },
                (!waiting_for_model).then(|| {
                    send(AccountsMessage::SetLearn(
                        account.id.clone(),
                        !account.learn,
                    ))
                }),
                palette,
            ),
            note(
                lang.text(Msg::SettingsAccountsLearnLabel).to_owned(),
                palette
            ),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into(),
        if link_inline {
            row![note(format!("{state} \u{b7}"), palette), open_ai()]
                .spacing(spacing::XS)
                .align_y(alignment::Vertical::Center)
                .into()
        } else {
            note(state, palette)
        },
    ];
    lines.extend(below);
    row_with(
        lang.text(Msg::SettingsAccountsLearnTitle).to_owned(),
        lang.text(Msg::SettingsAccountsLearnNote).to_owned(),
        stacked(lines),
        Some(WIDE_CONTROL),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, mails: u64) -> MailFolderFact {
        MailFolderFact {
            name: name.to_owned(),
            label: name.to_owned(),
            mails,
        }
    }

    fn gmail(folders: &str) -> MailAccount {
        ncrs_config::config::from_text(&format!(
            "[[mail.account]]\nid = \"g@gmail.com\"\naddress = \"g@gmail.com\"\nkind = \"gmail\"\n{folders}\n"
        ))
        .unwrap()
        .mail_accounts
        .remove(0)
    }

    #[test]
    fn the_labels_note_counts_only_the_labels_that_are_read() {
        let listed = [
            folder("Posteingang", 1380),
            folder("Spam", 94),
            folder("Belege", 402),
        ];
        let account = gmail("folders = [\"Posteingang\", \"Belege\"]");
        assert_eq!(read_mails(&account, &listed), 1782);
    }

    #[test]
    fn without_a_choice_every_label_counts() {
        let listed = [folder("Posteingang", 1380), folder("Spam", 94)];
        assert_eq!(read_mails(&gmail(""), &listed), 1474);
    }
}
