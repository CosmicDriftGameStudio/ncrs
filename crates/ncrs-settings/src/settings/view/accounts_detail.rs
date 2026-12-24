//! The settings of the mailbox that is chosen in the table: sign-in, folders,
//! period, learning, and folded away the attachments, the servers, sending and the account itself.

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};

use super::accounts_table::{folder_counts, never_synced};
use super::*;
use crate::accounts::error_text;
use crate::accounts::view::{since_label, REPAIR_FIELD_ID};
use crate::accounts::{AccountsMessage, SINCE_CHOICES};
use crate::facts::{MailAccountFacts, MailFolderFact, MailLearning, MailSyncState};
use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer};
use ncrs_config::SettingsFeature;
use ncrs_ui_kit::folder_grid::{folder_grid, FolderCell};
use ncrs_ui_kit::format::{grouped, size_compact};
use ncrs_ui_kit::hermes_kit::{chip, ChipKind};
use ncrs_ui_kit::setting_rows::{
    arrow_gutter, button_row, card_title, disclosure_row, grid_disclosure_row, on_cursor,
    pressable, status_text, strong_text, switch, RowButton, RowLayout,
};

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

/// One line of the control column of a row.
enum Line {
    Strong(String),
    Dim(String),
    Error(String),
}

fn lines_column<'a>(lines: &[Line], palette: &Palette) -> Element<'a, Message> {
    column(lines.iter().map(|line| match line {
        Line::Strong(words) => strong_text(words.clone(), palette),
        Line::Dim(words) => kit::dim(words.clone(), palette),
        Line::Error(words) => kit::error_line(words.clone(), palette),
    }))
    .spacing(spacing::XS / 2.0)
    .width(Length::Fill)
    .into()
}

/// A row of the details card: the label column with `description` dimmed under the label, the
/// control after it. The place of the fold arrow stays free so the labels stand in one column.
fn detail_row<'a>(
    label: String,
    description: Option<String>,
    control: Element<'a, Message>,
) -> SettingRow<'a> {
    SettingRow {
        layout: RowLayout::CardDetail,
        in_command_list: true,
        control_width: None,
        leading: Some(arrow_gutter()),
        ..SettingRow::text(label, description, control)
    }
}

/// A detail row with `lines` and, at its right, buttons the keyboard reaches one by one.
fn buttons_row<'a>(
    label: String,
    description: Option<String>,
    lines: Vec<Line>,
    buttons: Vec<RowButton<Message>>,
    palette: &Palette,
) -> SettingRow<'a> {
    let build = |marked: Option<usize>| -> Element<'a, Message> {
        row![
            lines_column(&lines, &on_cursor(palette, marked.is_some())),
            button_row(None, &buttons, marked, palette),
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Top)
        .into()
    };
    detail_row(label, description, build(None)).with_buttons(pressable(&buttons), build)
}

/// The lines at the left with `right` at the right end of the row.
fn with_right<'a>(
    lines: &[Line],
    right: Element<'a, Message>,
    palette: &Palette,
) -> Element<'a, Message> {
    row![lines_column(lines, palette), right]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Top)
        .into()
}

/// The settings of the chosen mailbox.
pub fn detail_rows<'a>(view: &SettingsView<'a>, account: &MailAccount) -> Vec<SettingRow<'a>> {
    let (lang, palette) = (view.lang, view.palette);
    let facts = view.facts.mail.of(&account.id);
    let id = account.id.clone();
    let mut rows = vec![sign_in_row(view, account, facts)];
    rows.push(folders_row(view, account, facts));
    rows.push(since_row(view, account));
    rows.push(learning_row(view, account, facts));
    rows.extend(more_rows(view, account, facts));
    let pause = if account.paused {
        Msg::SettingsAccountsResume
    } else {
        Msg::SettingsAccountsPause
    };
    let button = |label: Msg, message: AccountsMessage| {
        RowButton::new(lang.text(label), Some(send(message)), Tone::Secondary)
    };
    rows.push(buttons_row(
        lang.text(Msg::SettingsAccountsAccountTitle).to_owned(),
        None,
        vec![Line::Dim(
            lang.text(Msg::SettingsAccountsAccountNote).to_owned(),
        )],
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
        palette,
    ));
    rows
}

/// How the mailbox signs in. With a refused sign-in: what is wrong, what does not work until it
/// is put right and, for an app password, the field to put it right in place.
fn sign_in_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let label = lang.text(Msg::SettingsAccountsColLogin).to_owned();
    let note = lang
        .text(if account.kind == MailKind::Outlook {
            Msg::SettingsAccountsAuthNoteOutlook
        } else {
            Msg::SettingsAccountsAuthNotePassword
        })
        .to_owned();
    let Some(MailSyncState::Failed(sync_error)) = facts.map(|known| &known.sync) else {
        return buttons_row(
            label,
            None,
            vec![Line::Dim(note)],
            vec![RowButton::new(
                lang.text(Msg::SettingsAccountsSignInAgainRow),
                Some(send(AccountsMessage::Edit(account.id.clone()))),
                Tone::Secondary,
            )],
            palette,
        );
    };
    let last_sync = facts.and_then(|known| known.last_sync.as_deref());
    let full_reason = error_text(sync_error, &account.imap.host, lang);
    let (reason, explanation) = match full_reason.split_once(". ") {
        Some((first, rest)) => (first.to_owned(), Some(rest.to_owned())),
        None => (full_reason.trim_end_matches('.').to_owned(), None),
    };
    let headline = fill_template(
        lang.text(Msg::SettingsAccountsStateFailedSince),
        &[
            ("{reason}", &reason),
            ("{time}", last_sync.unwrap_or("\u{2013}")),
        ],
    );
    let follow_up = match last_sync {
        Some(time) => fill_template(
            lang.text(Msg::SettingsAccountsFailedFollowUp),
            &[("{name}", account.name.as_str()), ("{time}", time)],
        ),
        None => fill_template(
            lang.text(Msg::SettingsAccountsFailedFollowUpNoTime),
            &[("{name}", account.name.as_str())],
        ),
    };
    let mut lines = vec![Line::Error(headline)];
    lines.extend(explanation.map(Line::Strong));
    lines.push(Line::Dim(follow_up));
    if account.kind == MailKind::Outlook {
        return buttons_row(
            label,
            None,
            lines,
            vec![RowButton::new(
                lang.text(Msg::SettingsAccountsSignInAgainRow),
                Some(send(AccountsMessage::Edit(account.id.clone()))),
                Tone::Primary,
            )],
            palette,
        );
    }
    let mut column_lines = vec![lines_column(&lines, palette)];
    column_lines.extend(repair_field(view, account));
    detail_row(
        label,
        Some(note),
        iced::widget::Column::with_children(column_lines)
            .spacing(spacing::M)
            .into(),
    )
}

/// The password field with the test and Save, and what the test found.
fn repair_field<'a>(view: &SettingsView<'a>, account: &MailAccount) -> Vec<Element<'a, Message>> {
    let (lang, palette) = (view.lang, view.palette);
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
        REPAIR_FIELD_ID,
        Some(move |text: String| send(AccountsMessage::RepairTyped(account_id.clone(), text))),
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
    let entry = row![
        kit::dim_line(
            lang.text(Msg::SettingsAccountsFieldPasswordImap).to_owned(),
            palette
        ),
        container(shown_field).width(Length::Fill),
        kit::enter_button(
            lang.text(Msg::SettingsAccountsCheck),
            can_check.then(|| send(AccountsMessage::Check)),
            Tone::Primary,
            palette,
        ),
        kit::button(
            lang.text(Msg::SettingsAccountsSave),
            can_save.then(|| send(AccountsMessage::Save)),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let mut lines: Vec<Element<'a, Message>> = vec![
        entry.into(),
        kit::dim(
            fill_template(
                lang.text(Msg::SettingsAccountsRepairNote),
                &[("{host}", account.imap.host.as_str())],
            ),
            palette,
        ),
    ];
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
    lines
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

/// The folders, folded: the names that are read and under the label how many and how many mails.
/// Unfolded: the grid with their mail counts. Without a list from the server only the words and a
/// button for the dialog.
fn folders_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let gmail = account.kind == MailKind::Gmail;
    let title = lang
        .text(if gmail {
            Msg::SettingsAccountsLabelsReadTitle
        } else {
            Msg::SettingsAccountsFoldersReadTitle
        })
        .to_owned();
    let help = lang.text(Msg::SettingsAccountsFoldersHelp).to_owned();
    let listed = facts.map(|known| known.folders.as_slice()).unwrap_or(&[]);
    if listed.is_empty() {
        return buttons_row(
            title,
            None,
            vec![Line::Dim(help)],
            vec![RowButton::new(
                lang.text(Msg::SettingsAccountsDetails),
                Some(send(AccountsMessage::Edit(account.id.clone()))),
                Tone::Secondary,
            )],
            palette,
        );
    }
    let reads =
        |name: &str| account.folders.is_empty() || account.folders.iter().any(|f| f == name);
    let summary = folder_counts(account, facts).map(|(read, total)| {
        fill_template(
            lang.text(Msg::SettingsAccountsFoldersSummary),
            &[
                ("{read}", &read.to_string()),
                ("{total}", &total.to_string()),
                ("{mails}", &grouped(read_mails(account, listed), lang)),
            ],
        )
    });
    let open = view.state.account_folders_open;
    let hint = lang
        .text(if open {
            Msg::SettingsAccountsDiscloseClose
        } else {
            Msg::SettingsAccountsDiscloseOpen
        })
        .to_owned();
    if open {
        let names: Vec<&str> = listed.iter().map(|folder| folder.name.as_str()).collect();
        let toggles: Vec<Message> = listed
            .iter()
            .map(|folder| {
                let after: Vec<String> = names
                    .iter()
                    .filter(|name| (**name == folder.name) != reads(name))
                    .map(|name| (*name).to_owned())
                    .collect();
                let everything = after.len() == names.len();
                send(AccountsMessage::AskFolders(
                    account.id.clone(),
                    if everything { Vec::new() } else { after },
                ))
            })
            .collect();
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
        let grid_hint = lang.text(Msg::SettingsAccountsFoldersGridHint).to_owned();
        let cells_toggle = toggles.clone();
        let inbox = listed
            .iter()
            .find(|folder| folder.name.eq_ignore_ascii_case("INBOX"))
            .or(listed.first())
            .map(|folder| folder.name.clone())
            .unwrap_or_default();
        let everything = send(AccountsMessage::AskFolders(account.id.clone(), Vec::new()));
        let inbox_only = send(AccountsMessage::AskFolders(account.id.clone(), vec![inbox]));
        return grid_disclosure_row(
            title,
            summary,
            move |marked, colors| {
                let cells = listed
                    .iter()
                    .zip(&toggles)
                    .enumerate()
                    .map(|(at, (folder, toggle))| FolderCell {
                        name: ncrs_ui_kit::format::folder_name_shown(&folder.name, lang),
                        count: grouped(folder.mails, lang),
                        read: reads(&folder.name),
                        left_out: lang.text(Msg::SettingsAccountsFolderExcluded).to_owned(),
                        on_toggle: toggle.clone(),
                        focused: marked == Some(at),
                    })
                    .collect();
                column![
                    kit::dim(help.clone(), colors),
                    row![
                        kit::button(
                            lang.text(Msg::SettingsAccountsFoldersButtonAll),
                            Some(everything.clone()),
                            kit::Tone::Secondary,
                            colors,
                        ),
                        kit::button(
                            lang.text(Msg::SettingsAccountsFoldersButtonInboxOnly),
                            Some(inbox_only.clone()),
                            kit::Tone::Secondary,
                            colors,
                        ),
                    ]
                    .spacing(spacing::M),
                    folder_grid(cells, colors),
                    kit::dim(note_text.clone(), colors),
                ]
                .spacing(spacing::M)
                .into()
            },
            cells_toggle,
            grid_hint,
            send(AccountsMessage::ToggleFolders),
            palette,
        );
    }
    let read_names: Vec<&str> = listed
        .iter()
        .filter(|folder| reads(&folder.name))
        .map(|folder| folder.label.as_str())
        .collect();
    disclosure_row(
        false,
        title,
        summary,
        move |_, colors| {
            lines_column(
                &[Line::Strong(read_names.join(", ")), Line::Dim(help.clone())],
                colors,
            )
        },
        hint,
        send(AccountsMessage::ToggleFolders),
        palette,
    )
}

fn since_row<'a>(view: &SettingsView<'a>, account: &MailAccount) -> SettingRow<'a> {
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
    detail_row(
        lang.text(Msg::SettingsAccountsSinceTitle).to_owned(),
        None,
        with_right(
            &[Line::Dim(
                lang.text(Msg::SettingsAccountsSinceNote).to_owned(),
            )],
            kit::segmented(&options, selected, true, palette),
            palette,
        ),
    )
}

/// What Hermes does with the mail of the account: the switch, the state in words, the new
/// proposals and the way to what is missing.
fn learning_row<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let id = account.id.as_str();
    let learning = facts.map(|known| &known.learning);
    let mut below: Vec<Element<'a, Message>> = Vec::new();
    let mut server_line: Option<String> = None;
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
                &fill_template(
                    lang.text(Msg::SettingsAccountsLearnLoadModel),
                    &[(
                        "{size}",
                        &ncrs_ui_kit::format::size_shown(ncrs_ai::LOCAL_MODEL.size, lang),
                    )],
                ),
                Some(SettingsMessage::Select(SettingsFeature::Ai)),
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
                server_line = Some(fill_template(
                    lang.text(Msg::SettingsAccountsLearnServer),
                    &[("{server}", server_name)],
                ));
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
    let on = account.learn && !waiting_for_model;
    // The button of the reason is the only control while Hermes or its model is missing.
    let switch_when_ready: Option<Element<'a, Message>> = (!waiting_for_model).then(|| {
        switch(
            on,
            send(AccountsMessage::SetLearn(
                account.id.clone(),
                !account.learn,
            )),
            lang,
            palette,
        )
    });
    let mut middle = vec![lines_column(
        &[
            Line::Strong(lang.text(Msg::SettingsAccountsLearnLabel).to_owned()),
            Line::Dim(lang.text(Msg::SettingsAccountsLearnNote).to_owned()),
            Line::Strong(state),
        ],
        palette,
    )];
    if let Some(line) = server_line {
        middle.push(
            row![
                kit::dim(line, palette),
                kit::text_link(
                    lang.text(Msg::SettingsAccountsLearnOpenAi),
                    SettingsMessage::Select(SettingsFeature::Ai),
                    palette,
                ),
            ]
            .spacing(spacing::M)
            .into(),
        );
    }
    let mut right = iced::widget::Column::new()
        .spacing(spacing::M)
        .align_x(alignment::Horizontal::Right);
    if let Some(switch_element) = switch_when_ready {
        right = right.push(switch_element);
    }
    for element in below {
        right = right.push(element);
    }
    detail_row(
        lang.text(Msg::SettingsAccountsLearnTitle).to_owned(),
        Some(lang.text(Msg::SettingsAccountsLearnHermesName).to_owned()),
        row![
            iced::widget::Column::with_children(middle)
                .spacing(spacing::XS)
                .width(Length::Fill),
            right,
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Top)
        .into(),
    )
}

fn attachments_switch<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    on_cursor_row: bool,
) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let colors = on_cursor(palette, on_cursor_row);
    let reads = !account.skip_attachments;
    let press = send(AccountsMessage::SetSkipAttachments(
        account.id.clone(),
        reads,
    ));
    // Enter folds the row, so the box has no mark of its own on the cursor row.
    let tick = if on_cursor_row {
        let state = if reads {
            kit::Check::On
        } else {
            kit::Check::Off
        };
        let word = lang.text(if reads {
            Msg::SettingsOn
        } else {
            Msg::SettingsOff
        });
        row![
            kit::checkbox_on_cursor(state, Some(press), palette),
            status_text(word.to_owned(), colors.dim_text),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into()
    } else {
        switch(reads, press, lang, palette)
    };
    row![
        kit::dim_line(
            lang.text(Msg::SettingsAccountsAttachmentsToggle).to_owned(),
            &colors
        ),
        tick,
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// "imap.firma.example · Port 993 · Verschlüsselung SSL/TLS".
fn server_line(server: &MailServer, lang: Language) -> String {
    let security = lang.text(match server.security {
        MailSecurity::Tls => Msg::SettingsAccountsSecurityTls,
        MailSecurity::StartTls => Msg::SettingsAccountsSecurityStarttls,
    });
    fill_template(
        lang.text(Msg::SettingsAccountsServerLineDetail),
        &[
            ("{host}", server.host.as_str()),
            ("{port}", &server.port.to_string()),
            ("{security}", security),
        ],
    )
}

/// "More about this account": folded it says what is inside and keeps the attachments switch in
/// reach; unfolded come the attachments, the two servers and sending as rows of their own.
fn more_rows<'a>(
    view: &SettingsView<'a>,
    account: &MailAccount,
    facts: Option<&MailAccountFacts>,
) -> Vec<SettingRow<'a>> {
    let (lang, palette) = (view.lang, view.palette);
    let open = view.state.account_more_open;
    let synced = facts.filter(|known| !never_synced(known));
    let hint = lang
        .text(if open {
            Msg::SettingsAccountsDiscloseClose
        } else {
            Msg::SettingsAccountsDiscloseOpen
        })
        .to_owned();
    let summary = lang.text(Msg::SettingsAccountsMoreSummary).to_owned();
    let content = |on_cursor_row: bool, colors: &Palette| -> Element<'a, Message> {
        match synced.filter(|_| !open) {
            Some(known) => row![
                attachments_switch(view, account, on_cursor_row),
                kit::dim(
                    fill_template(
                        lang.text(Msg::SettingsAccountsMoreClosedLine),
                        &[
                            ("{count}", &grouped(known.with_attachments, lang)),
                            ("{address}", account.address.as_str()),
                        ],
                    ),
                    colors,
                ),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Top)
            .into(),
            None => kit::dim(summary.clone(), colors),
        }
    };
    let mut rows = vec![disclosure_row(
        open,
        lang.text(Msg::SettingsAccountsMoreTitle).to_owned(),
        None,
        content,
        hint,
        send(AccountsMessage::ToggleMore),
        palette,
    )];
    if !open {
        return rows;
    }
    let mut attachment_lines = vec![Line::Dim(
        lang.text(Msg::SettingsAccountsAttachmentsHelp).to_owned(),
    )];
    if let Some(known) = synced {
        attachment_lines.push(Line::Dim(fill_template(
            lang.text(Msg::SettingsAccountsAttachmentsStats),
            &[
                ("{count}", &grouped(known.with_attachments, lang)),
                ("{size}", &size_compact(known.attachment_bytes, lang)),
                ("{text}", &size_compact(known.text_bytes, lang)),
            ],
        )));
    }
    rows.push(detail_row(
        lang.text(Msg::SettingsAccountsFieldAttachments).to_owned(),
        None,
        with_right(
            &attachment_lines,
            attachments_switch(view, account, false),
            palette,
        ),
    ));
    let details = || {
        vec![RowButton::new(
            lang.text(Msg::SettingsAccountsDetails),
            Some(send(AccountsMessage::Edit(account.id.clone()))),
            Tone::Secondary,
        )]
    };
    rows.push(buttons_row(
        lang.text(Msg::SettingsAccountsDetailIncoming).to_owned(),
        None,
        vec![
            Line::Strong(server_line(&account.imap, lang)),
            Line::Dim(fill_template(
                lang.text(Msg::SettingsAccountsServerUser),
                &[("{user}", account.user.as_str())],
            )),
        ],
        details(),
        palette,
    ));
    let outgoing = match &account.smtp {
        Some(smtp) => vec![Line::Strong(server_line(smtp, lang))],
        None => vec![
            Line::Strong(format!(
                "{}{}",
                lang.text(Msg::SettingsAccountsServerSame),
                server_line(&account.imap, lang)
            )),
            Line::Dim(lang.text(Msg::SettingsAccountsServerSameNote).to_owned()),
        ],
    };
    rows.push(detail_row(
        lang.text(Msg::SettingsAccountsDetailOutgoing).to_owned(),
        None,
        lines_column(&outgoing, palette),
    ));
    rows.push(detail_row(
        lang.text(Msg::SettingsAccountsSendTitle).to_owned(),
        None,
        with_right(
            &[Line::Dim(
                lang.text(Msg::SettingsAccountsSendNote).to_owned(),
            )],
            kit::dim_line(
                fill_template(
                    lang.text(Msg::SettingsAccountsSendSender),
                    &[("{address}", account.address.as_str())],
                ),
                palette,
            ),
            palette,
        ),
    ));
    rows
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
