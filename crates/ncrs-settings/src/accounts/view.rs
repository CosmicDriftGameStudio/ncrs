//! The mailbox dialog of the Accounts page and the question before a mailbox is
//! removed. Pure views over [`AccountCard`]: nothing is sent or kept before the
//! person presses a button.

use iced::widget::{column, container, row, scrollable};
use iced::{Element, Size};
use ncrs_config::config::{MailKind, MailSecurity, MailSince};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_mail::MailError;
use ncrs_ui_kit::connect_rows::{error_outlined, labelled_above};
use ncrs_ui_kit::credential_dialog::{form_block, form_line};
use ncrs_ui_kit::format::{grouped, size_compact};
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

/// The width of the port field next to the server.
const PORT_WIDTH: f32 = 100.0;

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
    } else if card.editing.is_none() {
        AccountsMessage::Connect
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
    let enter = enter_message(card);
    let text_input = |field: AccountField, placeholder: &str| {
        text_field(
            placeholder,
            card.field(field),
            field_id(field),
            Some(move |typed: String| send(AccountsMessage::Typed(field, typed))),
            enter.clone(),
            palette,
        )
    };
    let above = |label: Msg, control: Element<'a, Message>| {
        labelled_above(lang.text(label), control, palette)
    };
    let new_gmail = card.kind == MailKind::Gmail && card.editing.is_none();
    let new_imap = card.kind == MailKind::Imap && card.editing.is_none();
    let mut lines: Vec<Element<'a, Message>> = Vec::new();
    if !new_gmail && !new_imap {
        lines.push(paragraph(lang.text(hint_of(card.kind)), palette));
    }
    // The name is optional and defaults to the address: it belongs to the later step that sets
    // the account up, not to the one that signs in.
    if card.editing.is_some() {
        lines.push(above(
            Msg::SettingsAccountsFieldName,
            text_input(AccountField::Name, card.address.trim()),
        ));
    }
    match card.kind {
        MailKind::Gmail => {
            lines.push(
                row![
                    above(
                        Msg::SettingsAccountsFieldAddress,
                        text_input(AccountField::Address, "")
                    ),
                    above(
                        Msg::SettingsAccountsFieldPassword,
                        password_field_of(card, lang, palette)
                    ),
                ]
                .spacing(spacing::XL)
                .into(),
            );
            if new_gmail && card.folders.is_none() {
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
            if new_gmail {
                lines.push(paragraph(
                    lang.text(Msg::SettingsAccountsGmailStepOne),
                    palette,
                ));
                lines.push(paragraph(
                    lang.text(Msg::SettingsAccountsGmailStepTwo),
                    palette,
                ));
            }
        }
        MailKind::Outlook => lines.push(above(
            Msg::SettingsAccountsFieldAddress,
            text_input(AccountField::Address, ""),
        )),
        MailKind::Imap => lines.extend(imap_fields(card, lang, palette, &above, &text_input)),
    }
    if card.kind == MailKind::Imap {
        let mut check_line = column![kit::button(
            lang.text(if card.phase == Phase::Checking {
                Msg::SettingsAccountsChecking
            } else {
                Msg::SettingsAccountsCheck
            }),
            card.can_check().then(|| send(AccountsMessage::Check)),
            Tone::Secondary,
            palette,
        )]
        .spacing(spacing::M);
        if let Some((reason, _)) =
            error_words(card, lang).filter(|_| card.error != Some(MailError::PasswordRejected))
        {
            check_line = check_line.push(error_line(format!("\u{26a0} {reason}"), palette));
        }
        lines.push(check_line.into());
    }
    lines.extend(status_lines(card, lang, palette));
    if card.editing.is_some() {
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
    let frame = Frame::new(
        title_of(card, lang),
        column(lines).spacing(if card.kind == MailKind::Imap {
            spacing::M
        } else {
            spacing::L
        }),
        if matches!(card.kind, MailKind::Gmail | MailKind::Imap) {
            DialogSize::Wide
        } else {
            DialogSize::Medium
        },
        window,
        lang,
        palette,
    )
    .on_close(send(AccountsMessage::Close))
    .hints(KeyHints {
        enter: true,
        tab: card.kind == MailKind::Imap,
    });
    let mut footer_buttons = buttons(card, lang, palette);
    // The Gmail board puts the steps' buttons at the left and Connect alone at the right; Esc still
    // closes.
    if new_gmail {
        let connect: Vec<_> = footer_buttons.pop().into_iter().collect();
        frame
            .start_buttons(footer_buttons)
            .buttons(connect)
            .into_element()
    } else {
        frame.buttons(footer_buttons).into_element()
    }
}

fn hint_of(kind: MailKind) -> Msg {
    match kind {
        MailKind::Outlook => Msg::SettingsAccountsHintOutlook,
        MailKind::Gmail => Msg::SettingsAccountsHintGmail,
        MailKind::Imap => Msg::SettingsAccountsHintImap,
    }
}

/// The incoming and the outgoing server of an IMAP mailbox, each in a part of its own.
fn imap_fields<'a>(
    card: &'a AccountCard,
    lang: Language,
    palette: &Palette,
    above: &impl Fn(Msg, Element<'a, Message>) -> Element<'a, Message>,
    text_input: &impl Fn(AccountField, &str) -> Element<'a, Message>,
) -> Vec<Element<'a, Message>> {
    let heading = |msg: Msg| -> Element<'a, Message> {
        iced::widget::text(lang.text(msg).to_owned())
            .size(ncrs_ui_kit::theme::font_size::BODY)
            .font(ncrs_ui_kit::APP_FONT_BOLD)
            .color(palette.text)
            .into()
    };
    let server_and_port = |host: Element<'a, Message>, port: Element<'a, Message>| {
        row![
            container(above(Msg::SettingsAccountsFieldHost, host)).width(iced::Length::Fill),
            container(above(Msg::SettingsAccountsFieldPort, port)).width(PORT_WIDTH),
        ]
        .spacing(spacing::XL)
        .into()
    };
    let same = card.smtp_host.trim().is_empty();
    let outgoing_host: Element<'a, Message> = if same {
        text_field(
            "",
            card.host.as_str(),
            field_id(AccountField::SmtpHost),
            None::<fn(String) -> Message>,
            send(AccountsMessage::Check),
            palette,
        )
    } else {
        text_input(AccountField::SmtpHost, "")
    };
    let outgoing_port: Element<'a, Message> = if same {
        text_field(
            "",
            card.smtp_port.as_str(),
            field_id(AccountField::SmtpPort),
            None::<fn(String) -> Message>,
            send(AccountsMessage::Check),
            palette,
        )
    } else {
        text_input(AccountField::SmtpPort, "")
    };
    let mut lines = vec![
        heading(Msg::SettingsAccountsIncomingTitle),
        server_and_port(
            text_input(AccountField::Host, ""),
            text_input(AccountField::Port, ""),
        ),
        security_choice(card.security, AccountsMessage::Security, lang, palette),
        above(
            Msg::SettingsAccountsFieldUser,
            text_input(AccountField::User, ""),
        ),
        above(
            Msg::SettingsAccountsFieldPasswordImap,
            password_field_of(card, lang, palette),
        ),
        dim(lang.text(Msg::SettingsAccountsHintImap), palette),
        kit::divider(palette),
        heading(Msg::SettingsAccountsOutgoingTitle),
        labelled_checkbox(
            if same { Check::On } else { Check::Off },
            Some(send(AccountsMessage::OutgoingSame(!same))),
            Some(lang.text(Msg::SettingsAccountsSameAsIncoming)),
            palette,
        ),
        server_and_port(outgoing_host, outgoing_port),
    ];
    if !same {
        lines.push(security_choice(
            card.smtp_security,
            AccountsMessage::SmtpSecurity,
            lang,
            palette,
        ));
    }
    lines.push(dim(
        lang.text(Msg::SettingsAccountsOutgoingSameNote),
        palette,
    ));
    lines
}

fn password_field_of<'a>(
    card: &'a AccountCard,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let placeholder = if card.editing.is_some() {
        lang.text(Msg::SettingsAccountsPasswordKept)
    } else {
        ""
    };
    let field = secret_field(
        placeholder,
        card.field(AccountField::Password),
        field_id(AccountField::Password),
        Some(move |typed: String| send(AccountsMessage::Typed(AccountField::Password, typed))),
        enter_message(card),
        palette,
    );
    if card.error == Some(MailError::PasswordRejected) {
        let outlined = error_outlined(field, palette);
        match error_words(card, lang) {
            Some((reason, _)) if card.kind == MailKind::Imap => {
                column![outlined, error_line(format!("\u{26a0} {reason}"), palette)]
                    .spacing(spacing::XS)
                    .into()
            }
            _ => outlined,
        }
    } else {
        field
    }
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
/// The failure of the card as the reason and, when the words have one, the explanation.
fn error_words(card: &AccountCard, lang: Language) -> Option<(String, Option<String>)> {
    let error = card.error.as_ref()?;
    let host = card
        .account("shown")
        .map(|account| account.imap.host)
        .unwrap_or_default();
    let words = error_text(error, &host, lang);
    Some(match words.split_once(". ") {
        Some((first, rest)) => (first.to_owned(), Some(rest.to_owned())),
        None => (words, None),
    })
}

/// Who the browser sign-in was for: what Microsoft named, else what was typed. Only once the
/// sign-in is done.
fn signed_in_address(card: &AccountCard) -> Option<&str> {
    if card.kind != MailKind::Outlook || card.refresh_token.is_none() {
        return None;
    }
    Some(
        card.signed_in_address
            .as_deref()
            .unwrap_or(card.address.trim()),
    )
}

fn signed_in_text(address: &str, folders: usize, lang: Language) -> String {
    fill_template(
        lang.text(Msg::SettingsAccountsSignedIn),
        &[("{address}", address), ("{count}", &folders.to_string())],
    )
}

/// "Signed in as …" once the browser sign-in is done.
pub fn signed_in_line(card: &AccountCard, folders: usize, lang: Language) -> Option<String> {
    signed_in_address(card).map(|address| signed_in_text(address, folders, lang))
}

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
    if let (Some(error), Some((reason, explanation))) =
        (card.error.as_ref(), error_words(card, lang))
    {
        match super::connect_view::sign_in_failure(error, lang, palette) {
            Some(failure) if card.kind == MailKind::Outlook => lines.push(failure),
            _ => {
                // The IMAP dialog puts the reason beside its test button.
                if card.kind != MailKind::Imap {
                    lines.push(error_line(format!("\u{26a0} {reason}"), palette));
                }
                if let Some(rest) = explanation {
                    lines.push(dim(rest, palette));
                }
            }
        }
    }
    if let Some(note) = &card.write_note {
        lines.push(error_line(note.clone(), palette));
    }
    if card.connected && card.signed_in_again {
        if let Some(address) = signed_in_address(card) {
            lines.push(paragraph(
                format!(
                    "\u{2713} {}",
                    fill_template(
                        lang.text(Msg::SettingsAccountsSignedInAgainSaved),
                        &[("{address}", address)],
                    )
                ),
                palette,
            ));
        }
    }
    match card.folders.as_ref().filter(|_| card.editing.is_some()) {
        Some(listed) => {
            lines.push(dim(
                match signed_in_address(card) {
                    Some(address) => signed_in_text(address, listed.len(), lang),
                    None => fill_template(
                        lang.text(Msg::SettingsAccountsConnected),
                        &[
                            ("{address}", card.address.trim()),
                            ("{count}", &listed.len().to_string()),
                        ],
                    ),
                },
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
    } else if card.kind == MailKind::Gmail {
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
    if card.kind == MailKind::Gmail && card.editing.is_none() {
        buttons.remove(0);
        buttons.insert(
            0,
            kit::button(
                lang.text(Msg::SettingsAccountsOpenGoogle),
                Some(send(AccountsMessage::OpenGoogle)),
                Tone::Secondary,
                palette,
            ),
        );
    }
    let new_with_password = card.editing.is_none() && card.kind != MailKind::Outlook;
    let (save, label) = if new_with_password {
        (
            card.can_check().then(|| send(AccountsMessage::Connect)),
            Msg::SettingsAccountsConnect,
        )
    } else {
        (
            card.can_save().then(|| send(AccountsMessage::Save)),
            Msg::SettingsAccountsSave,
        )
    };
    buttons.push(enter_button(lang.text(label), save, Tone::Primary, palette));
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
            ],
        ),
        None => fill_template(
            lang.text(Msg::SettingsAccountsRemoveQuestion),
            &[("{name}", name)],
        ),
    }
}

/// What leaves the index and the keychain with the mailbox; empty without figures from the app.
pub fn remove_note_text(
    kind: MailKind,
    counts: Option<&MailAccountFacts>,
    lang: Language,
) -> Option<String> {
    counts.map(|facts| {
        fill_template(
            lang.text(match kind {
                MailKind::Outlook => Msg::SettingsAccountsRemoveIndexNoteSignIn,
                MailKind::Gmail | MailKind::Imap => Msg::SettingsAccountsRemoveIndexNote,
            }),
            &[
                ("{mails}", &grouped(facts.mails, lang)),
                ("{size}", &size_compact(facts.bytes, lang)),
            ],
        )
    })
}

/// The question before a mailbox goes: its password or sign-in leaves the keychain.
pub fn remove_dialog<'a>(
    name: &str,
    kind: MailKind,
    counts: Option<&MailAccountFacts>,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let question = paragraph(remove_question_text(name, counts, lang), palette);
    let body: Element<'a, Message> = match remove_note_text(kind, counts, lang) {
        Some(note) => column![question, dim(note, palette)]
            .spacing(spacing::M)
            .into(),
        None => question,
    };
    Frame::new(
        fill_template(
            lang.text(Msg::SettingsAccountsRemoveTitle),
            &[("{name}", name)],
        ),
        body,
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
            Tone::Danger,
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
