//! The mailbox dialog of the Accounts page and the question before a mailbox is
//! removed. Pure views over [`AccountCard`]: nothing is sent or kept before the
//! person presses a button.

use iced::widget::{column, container, scrollable};
use iced::{Element, Size};
use ncrs_config::config::{MailKind, MailSecurity, MailSince};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::credential_dialog::{form_block, form_line, CredentialForm};
use ncrs_ui_kit::format::{grouped, size_shown};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{
    self, dim, enter_button, error_line, labelled_checkbox, paragraph, secret_field, text_field,
    Check, Tone,
};
use ncrs_ui_kit::mail_kit::{segment_choice, SegmentChoice, SegmentOption};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::setting_rows::switch;
use ncrs_ui_kit::theme::spacing;

use super::{error_text, AccountCard, AccountField, AccountsMessage, Phase, SINCE_CHOICES};
use crate::facts::MailAccountFacts;
use crate::message::SettingsMessage;

type Message = SettingsMessage;

/// The height of the list of folders; a mailbox can have dozens.
const FOLDER_LIST_HEIGHT: f32 = 150.0;

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

fn field_id(field: AccountField) -> &'static str {
    match field {
        AccountField::Name => "mail-account-name",
        AccountField::Address => "mail-account-address",
        AccountField::User => "mail-account-user",
        AccountField::Host => "mail-account-host",
        AccountField::Port => "mail-account-port",
        AccountField::SmtpHost => "mail-account-smtp-host",
        AccountField::SmtpPort => "mail-account-smtp-port",
        AccountField::Password => "mail-account-password",
    }
}

fn title_of(card: &AccountCard, lang: Language) -> String {
    if let Some(saved) = &card.editing {
        return fill_template(
            lang.text(Msg::SettingsAccountsTitleEdit),
            &[("{name}", saved.name.as_str())],
        );
    }
    lang.text(match card.kind {
        MailKind::Outlook => Msg::SettingsAccountsTitleOutlook,
        MailKind::Gmail => Msg::SettingsAccountsTitleGmail,
        MailKind::Imap => Msg::SettingsAccountsTitleImap,
    })
    .to_owned()
}

/// What Enter in a field does: save when that is possible, else the next step.
fn enter_message(card: &AccountCard) -> Message {
    send(if card.can_save() {
        AccountsMessage::Save
    } else if card.kind == MailKind::Outlook {
        AccountsMessage::SignIn
    } else {
        AccountsMessage::Check
    })
}

pub fn card_dialog<'a>(
    card: &'a AccountCard,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    if card.connected {
        return connected_dialog(card, window, lang, palette);
    }
    let enter = enter_message(card);
    let text_line = |label: Msg, field: AccountField, placeholder: &str| {
        form_line(
            lang.text(label),
            text_field(
                placeholder,
                card.field(field),
                field_id(field),
                Some(move |typed: String| send(AccountsMessage::Typed(field, typed))),
                enter.clone(),
                palette,
            ),
            palette,
        )
    };
    let hint = match card.kind {
        MailKind::Outlook => Msg::SettingsAccountsHintOutlook,
        MailKind::Gmail => Msg::SettingsAccountsHintGmail,
        MailKind::Imap => Msg::SettingsAccountsHintImap,
    };
    let mut lines: Vec<Element<'a, Message>> = vec![paragraph(lang.text(hint), palette)];
    if card.kind == MailKind::Gmail {
        lines.push(kit::button(
            lang.text(Msg::SettingsAccountsOpenGoogle),
            Some(send(AccountsMessage::OpenGoogle)),
            Tone::Secondary,
            palette,
        ));
        if card.folders.is_none() && card.editing.is_none() {
            if let Some((imap, smtp)) = card.kind.preset() {
                lines.push(dim(
                    fill_template(
                        lang.text(Msg::SettingsAccountsGmailServers),
                        &[
                            ("{imap}", &format!("{}:{}", imap.host, imap.port)),
                            ("{smtp}", &format!("{}:{}", smtp.host, smtp.port)),
                        ],
                    ),
                    palette,
                ));
            }
        }
    }
    // The name is optional and defaults to the address: it belongs to the later step that sets
    // the account up, not to the one that signs in.
    let set_up = card.folders.is_some() || card.editing.is_some();
    if set_up {
        lines.push(text_line(
            Msg::SettingsAccountsFieldName,
            AccountField::Name,
            card.address.trim(),
        ));
    }
    lines.push(text_line(
        Msg::SettingsAccountsFieldAddress,
        AccountField::Address,
        "",
    ));
    if card.kind == MailKind::Imap {
        lines.push(text_line(
            Msg::SettingsAccountsFieldUser,
            AccountField::User,
            "",
        ));
        lines.push(text_line(
            Msg::SettingsAccountsFieldHost,
            AccountField::Host,
            "",
        ));
        lines.push(text_line(
            Msg::SettingsAccountsFieldPort,
            AccountField::Port,
            "",
        ));
        lines.push(security_choice(
            card.security,
            AccountsMessage::Security,
            lang,
            palette,
        ));
        lines.push(dim(lang.text(Msg::SettingsAccountsOutgoingTitle), palette));
        lines.push(form_line(
            lang.text(Msg::SettingsAccountsFieldHost),
            text_field(
                &card.host,
                card.field(AccountField::SmtpHost),
                field_id(AccountField::SmtpHost),
                Some(|typed: String| send(AccountsMessage::Typed(AccountField::SmtpHost, typed))),
                enter.clone(),
                palette,
            ),
            palette,
        ));
        lines.push(text_line(
            Msg::SettingsAccountsFieldPort,
            AccountField::SmtpPort,
            "",
        ));
        lines.push(security_choice(
            card.smtp_security,
            AccountsMessage::SmtpSecurity,
            lang,
            palette,
        ));
        lines.push(dim(lang.text(Msg::SettingsAccountsOutgoingNote), palette));
    }
    if card.kind != MailKind::Outlook {
        let placeholder = if card.editing.is_some() {
            lang.text(Msg::SettingsAccountsPasswordKept)
        } else {
            ""
        };
        lines.push(form_line(
            lang.text(Msg::SettingsAccountsFieldPassword),
            secret_field(
                placeholder,
                card.field(AccountField::Password),
                field_id(AccountField::Password),
                Some(move |typed: String| {
                    send(AccountsMessage::Typed(AccountField::Password, typed))
                }),
                enter.clone(),
                palette,
            ),
            palette,
        ));
    }
    lines.extend(status_lines(card, lang, palette));
    if card.folders.is_some() || card.editing.is_some() {
        lines.push(segment_choice(
            SegmentChoice {
                title: lang.text(Msg::SettingsAccountsFieldSince),
                options: SINCE_CHOICES
                    .iter()
                    .map(|&since| SegmentOption {
                        label: lang.text(since_label(since)),
                        count: None,
                        on_press: send(AccountsMessage::Since(since)),
                    })
                    .collect(),
                selected: SINCE_CHOICES
                    .iter()
                    .position(|&choice| choice == card.since)
                    .unwrap_or(usize::MAX),
                key_hint: None,
                focused: false,
            },
            palette,
        ));
        lines.push(form_line(
            lang.text(Msg::SettingsAccountsFieldAttachments),
            iced::widget::row![
                switch(
                    !card.skip_attachments,
                    send(AccountsMessage::ToggleAttachments),
                    lang,
                    palette,
                ),
                dim(lang.text(Msg::SettingsAccountsAttachmentsNote), palette),
            ]
            .spacing(spacing::M)
            .align_y(iced::alignment::Vertical::Center)
            .into(),
            palette,
        ));
    }
    CredentialForm {
        title: title_of(card, lang),
        lines,
        buttons: buttons(card, lang, palette),
        cancel: send(AccountsMessage::Close),
    }
    .view(window, lang, palette)
}

/// The step after Save of a new mailbox: connected, the first sync starts,
/// Enter shows the settings of the account.
fn connected_dialog<'a>(
    card: &'a AccountCard,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let open = card.announce.clone().map(AccountsMessage::OpenAccount);
    CredentialForm {
        title: title_of(card, lang),
        lines: vec![paragraph(
            fill_template(
                lang.text(Msg::SettingsAccountsConnectedFirstSync),
                &[("{address}", card.address.trim())],
            ),
            palette,
        )],
        buttons: vec![enter_button(
            lang.text(Msg::SettingsAccountsOpenAccount),
            open.map(send),
            Tone::Primary,
            palette,
        )],
        cancel: send(AccountsMessage::Close),
    }
    .view(window, lang, palette)
}

fn security_choice<'a>(
    selected: MailSecurity,
    choose: fn(MailSecurity) -> AccountsMessage,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    segment_choice(
        SegmentChoice {
            title: lang.text(Msg::SettingsAccountsFieldSecurity),
            options: vec![
                SegmentOption {
                    label: lang.text(Msg::SettingsAccountsSecurityTls),
                    count: None,
                    on_press: send(choose(MailSecurity::Tls)),
                },
                SegmentOption {
                    label: lang.text(Msg::SettingsAccountsSecurityStarttls),
                    count: None,
                    on_press: send(choose(MailSecurity::StartTls)),
                },
            ],
            selected: usize::from(selected == MailSecurity::StartTls),
            key_hint: None,
            focused: false,
        },
        palette,
    )
}

/// The label of a period of the choice.
pub fn since_label(since: MailSince) -> Msg {
    match since {
        MailSince::Months(6) => Msg::SettingsAccountsSince6m,
        MailSince::Months(12) => Msg::SettingsAccountsSince1y,
        MailSince::Months(24) => Msg::SettingsAccountsSince2y,
        MailSince::All | MailSince::Months(_) => Msg::SettingsAccountsSinceAll,
    }
}

/// The wait, the failure, and the folders the server listed.
fn status_lines<'a>(
    card: &'a AccountCard,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let mut lines: Vec<Element<'a, Message>> = Vec::new();
    match card.phase {
        Phase::Checking => lines.push(dim(lang.text(Msg::SettingsAccountsChecking), palette)),
        Phase::SigningIn => {
            lines.push(paragraph(lang.text(Msg::SettingsAccountsWaiting), palette));
            lines.push(dim(lang.text(Msg::SettingsAccountsWaitingNote), palette));
            lines.push(kit::button(
                lang.text(Msg::SettingsAccountsCopyLink),
                Some(send(AccountsMessage::CopyLink)),
                Tone::Secondary,
                palette,
            ));
        }
        Phase::Idle => {}
    }
    if let Some(error) = &card.error {
        let host = card
            .account("shown")
            .map(|account| account.imap.host)
            .unwrap_or_default();
        lines.push(error_line(error_text(error, &host, lang), palette));
    }
    if let Some(note) = &card.write_note {
        lines.push(error_line(note.clone(), palette));
    }
    match &card.folders {
        Some(listed) => {
            lines.push(dim(
                fill_template(
                    lang.text(Msg::SettingsAccountsConnected),
                    &[
                        ("{address}", card.address.trim()),
                        ("{count}", &listed.len().to_string()),
                    ],
                ),
                palette,
            ));
            let rows = listed.iter().enumerate().map(|(index, folder)| {
                labelled_checkbox(
                    if folder.on { Check::On } else { Check::Off },
                    Some(send(AccountsMessage::ToggleFolder(index))),
                    Some(folder.display.as_str()),
                    palette,
                )
            });
            lines.push(form_block(
                lang.text(Msg::SettingsAccountsFieldFolders),
                container(scrollable(column(rows)))
                    .max_height(FOLDER_LIST_HEIGHT)
                    .into(),
                palette,
            ));
            if card.nothing_chosen() {
                lines.push(error_line(
                    lang.text(Msg::SettingsAccountsFoldersNone),
                    palette,
                ));
            }
        }
        None if card.editing.is_some() => {
            lines.push(dim(lang.text(Msg::SettingsAccountsFoldersUnknown), palette))
        }
        None => {}
    }
    lines
}

fn buttons<'a>(card: &AccountCard, lang: Language, palette: &Palette) -> Vec<Element<'a, Message>> {
    let cancel = if card.phase == Phase::SigningIn {
        AccountsMessage::CancelWait
    } else {
        AccountsMessage::Close
    };
    let mut buttons = vec![kit::button(
        lang.text(Msg::DialogCancel),
        Some(send(cancel)),
        Tone::Secondary,
        palette,
    )];
    if card.kind == MailKind::Outlook {
        let label = if card.editing.is_some() {
            Msg::SettingsAccountsSignInAgain
        } else {
            Msg::SettingsAccountsSignIn
        };
        buttons.push(kit::button(
            lang.text(label),
            card.can_sign_in().then(|| send(AccountsMessage::SignIn)),
            Tone::Secondary,
            palette,
        ));
    } else {
        let label = if card.phase == Phase::Checking {
            Msg::SettingsAccountsChecking
        } else {
            Msg::SettingsAccountsCheck
        };
        buttons.push(kit::button(
            lang.text(label),
            card.can_check().then(|| send(AccountsMessage::Check)),
            Tone::Secondary,
            palette,
        ));
    }
    let save = card.can_save().then(|| send(AccountsMessage::Save));
    buttons.push(enter_button(
        lang.text(Msg::SettingsAccountsSave),
        save,
        Tone::Primary,
        palette,
    ));
    buttons
}

/// What goes with the mailbox: the rules, the links of files, the index
/// entries. Without figures from the app the short question stands.
pub fn remove_question_text(
    name: &str,
    counts: Option<&MailAccountFacts>,
    lang: Language,
) -> String {
    match counts {
        Some(facts) => fill_template(
            lang.text(Msg::SettingsAccountsRemoveQuestionCounts),
            &[
                ("{name}", name),
                ("{rules}", &facts.rules.to_string()),
                ("{files}", &facts.filed_files.to_string()),
                ("{mails}", &grouped(facts.mails)),
                ("{size}", &size_shown(facts.bytes, lang)),
            ],
        ),
        None => fill_template(
            lang.text(Msg::SettingsAccountsRemoveQuestion),
            &[("{name}", name)],
        ),
    }
}

/// The question before a mailbox goes: its password or sign-in leaves the keychain.
pub fn remove_dialog<'a>(
    name: &str,
    counts: Option<&MailAccountFacts>,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    Frame::new(
        lang.text(Msg::SettingsAccountsRemoveTitle),
        paragraph(remove_question_text(name, counts, lang), palette),
        DialogSize::Small,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::DialogCancel),
            Some(send(AccountsMessage::CancelRemove)),
            Tone::Secondary,
            palette,
        ),
        kit::button(
            lang.text(Msg::SettingsServersRemove),
            Some(send(AccountsMessage::ConfirmRemove)),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(send(AccountsMessage::CancelRemove))
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}
