//! The parts of the IMAP mailbox dialog: address, provider, password with the provider's steps,
//! the failure with what to do next, and the servers for those who enter them themselves.

use iced::widget::{column, container, row};
use iced::{Element, Length};
use ncrs_config::config::{MailProvider, MailSecurity, PasswordName};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_mail::MailError;
use ncrs_ui_kit::connect_rows::{failure_rows, FailureRow};
use ncrs_ui_kit::credential_dialog::form_line;
use ncrs_ui_kit::hermes_kit::{field_dropdown, MenuItem};
use ncrs_ui_kit::kit::{self, dim, disclosure, paragraph, Tone};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

use super::view::{password_field_of, security_choice, send};
use super::{AccountCard, AccountField, AccountsMessage, Phase};
use crate::message::SettingsMessage;

type Message = SettingsMessage;

/// The width of the port field next to the server.
const PORT_WIDTH: f32 = 100.0;

/// The width of the provider list.
const PROVIDER_WIDTH: f32 = 220.0;

pub(in crate::accounts) fn lines<'a>(
    card: &'a AccountCard,
    lang: Language,
    palette: &Palette,
    above: &impl Fn(Msg, Element<'a, Message>) -> Element<'a, Message>,
    text_input: &impl Fn(AccountField, &str) -> Element<'a, Message>,
) -> Vec<Element<'a, Message>> {
    let mut lines = vec![row![
        container(above(
            Msg::SettingsAccountsFieldAddress,
            text_input(AccountField::Address, ""),
        ))
        .width(Length::FillPortion(1)),
        container(above(
            password_label(card.provider),
            password_field_of(card, lang, palette),
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(spacing::XL)
    .into()];
    let failure = failure_block(card, lang, palette);
    let steps = card
        .provider
        .filter(|_| card.editing.is_none())
        .map(steps_of)
        .map(|(one, two)| {
            [
                paragraph(lang.text(one), palette),
                paragraph(lang.text(two), palette),
            ]
        });
    if matches!(card.error, Some(MailError::PasswordRejected(_))) {
        lines.extend(failure);
        lines.extend(steps.into_iter().flatten());
        lines.push(provider_line(card, lang, palette));
        lines.extend(provider_servers(card, lang, palette));
    } else {
        lines.push(provider_line(card, lang, palette));
        lines.extend(failure);
        lines.extend(provider_servers(card, lang, palette));
        lines.extend(steps.into_iter().flatten());
    }
    lines.push(
        column![
            dim(lang.text(Msg::SettingsAccountsKeychainNote), palette),
            dim(lang.text(Msg::SettingsAccountsTestNote), palette),
        ]
        .spacing(spacing::XS)
        .into(),
    );
    if card.editing.is_some() {
        lines.push(kit::button(
            lang.text(if card.phase == Phase::Checking {
                Msg::SettingsAccountsChecking
            } else {
                Msg::SettingsAccountsCheck
            }),
            card.can_check().then(|| send(AccountsMessage::Check)),
            Tone::Secondary,
            palette,
        ));
    }
    lines.push(servers_block(card, lang, palette, above, text_input));
    lines
}

fn password_label(provider: Option<MailProvider>) -> Msg {
    match provider.map(MailProvider::password_name) {
        Some(PasswordName::AppPassword) => Msg::SettingsAccountsFieldPassword,
        Some(PasswordName::MailPassword) => Msg::SettingsAccountsFieldPasswordMail,
        Some(PasswordName::Password) | None => Msg::SettingsAccountsFieldPasswordImap,
    }
}

fn steps_of(provider: MailProvider) -> (Msg, Msg) {
    match provider {
        MailProvider::Gmx => (
            Msg::SettingsAccountsStepGmxOne,
            Msg::SettingsAccountsStepGmxTwo,
        ),
        MailProvider::WebDe => (
            Msg::SettingsAccountsStepWebdeOne,
            Msg::SettingsAccountsStepWebdeTwo,
        ),
        MailProvider::Posteo => (
            Msg::SettingsAccountsStepPosteoOne,
            Msg::SettingsAccountsStepPosteoTwo,
        ),
        MailProvider::TOnline => (
            Msg::SettingsAccountsStepTonlineOne,
            Msg::SettingsAccountsStepTonlineTwo,
        ),
        MailProvider::ICloud => (
            Msg::SettingsAccountsStepIcloudOne,
            Msg::SettingsAccountsStepIcloudTwo,
        ),
        MailProvider::MailboxOrg => (
            Msg::SettingsAccountsStepMailboxOne,
            Msg::SettingsAccountsStepMailboxTwo,
        ),
        MailProvider::Ionos => (
            Msg::SettingsAccountsStepIonosOne,
            Msg::SettingsAccountsStepIonosTwo,
        ),
        MailProvider::Yahoo => (
            Msg::SettingsAccountsStepYahooOne,
            Msg::SettingsAccountsStepYahooTwo,
        ),
    }
}

fn provider_line<'a>(
    card: &AccountCard,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut items: Vec<MenuItem<Message>> = MailProvider::ALL
        .iter()
        .map(|&provider| {
            MenuItem::new(
                provider.name(),
                send(AccountsMessage::Provider(Some(provider))),
            )
        })
        .collect();
    items.push(MenuItem::new(
        lang.text(Msg::SettingsAccountsProviderOwn),
        send(AccountsMessage::Provider(None)),
    ));
    let selected = card
        .provider
        .and_then(|provider| {
            MailProvider::ALL
                .iter()
                .position(|&known| known == provider)
        })
        .unwrap_or(MailProvider::ALL.len());
    let provider_note = match (card.provider, card.address_domain()) {
        (Some(_), _) if !card.provider_locked => {
            Some(lang.text(Msg::SettingsAccountsProviderDetected).to_owned())
        }
        (None, Some(domain)) if !card.provider_locked => Some(fill_template(
            lang.text(Msg::SettingsAccountsProviderUnknown),
            &[("{domain}", domain.as_str())],
        )),
        _ => None,
    };
    let mut control = row![field_dropdown(PROVIDER_WIDTH, &items, selected, palette)]
        .spacing(spacing::M)
        .align_y(iced::alignment::Vertical::Center);
    if let Some(text) = provider_note {
        control = control.push(dim(text, palette));
    }
    form_line(
        lang.text(Msg::SettingsAccountsFieldProvider),
        control.into(),
        palette,
    )
}

/// The words and the reason of the failures the dialog knows what to say about.
fn failure_words(
    card: &AccountCard,
    lang: Language,
) -> Option<(String, String, Option<AccountsMessage>)> {
    let error = card.error.as_ref()?;
    let with_host = |msg: Msg, server: &str| {
        let host = if server.is_empty() {
            card.host.trim()
        } else {
            server
        };
        let provider = card.provider.map_or("", MailProvider::name);
        fill_template(
            lang.text(msg),
            &[("{host}", host), ("{provider}", provider)],
        )
    };
    Some(match error {
        MailError::PasswordRejected(detail) => {
            let reason = match card.provider {
                Some(MailProvider::Gmx | MailProvider::WebDe) => {
                    Msg::SettingsAccountsFailRejectedImap
                }
                Some(_) => Msg::SettingsAccountsFailRejectedProvider,
                None => Msg::SettingsAccountsFailRejectedPlain,
            };
            (
                lang.text(Msg::SettingsAccountsFailRejectedWord).to_owned(),
                with_host(reason, &detail.server),
                Some(AccountsMessage::ReenterPassword),
            )
        }
        MailError::HostNotFound(detail) => (
            lang.text(Msg::SettingsAccountsFailNotFoundWord).to_owned(),
            with_host(Msg::SettingsAccountsFailNotFoundReason, &detail.server),
            None,
        ),
        MailError::Refused(detail) => (
            lang.text(Msg::SettingsAccountsFailRefusedWord).to_owned(),
            with_host(Msg::SettingsAccountsFailRefusedReason, &detail.server),
            None,
        ),
        MailError::TimedOut => (
            lang.text(Msg::SettingsAccountsFailNoAnswerWord).to_owned(),
            with_host(Msg::SettingsAccountsFailNoAnswerReason, ""),
            None,
        ),
        MailError::Unreachable(detail) => (
            lang.text(Msg::SettingsAccountsFailDroppedWord).to_owned(),
            with_host(Msg::SettingsAccountsFailDroppedReason, &detail.server),
            None,
        ),
        MailError::Protocol(said) if said.starts_with("TLS") => (
            lang.text(Msg::SettingsAccountsFailTlsWord).to_owned(),
            with_host(Msg::SettingsAccountsFailTlsReason, ""),
            None,
        ),
        _ => return None,
    })
}

fn failure_block<'a>(
    card: &AccountCard,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let error = card.error.as_ref()?;
    let Some((word, reason, retry)) = failure_words(card, lang) else {
        let (reason, _) = super::view::error_words(card, lang)?;
        return Some(kit::error_line(format!("\u{26a0} {reason}"), palette));
    };
    let mut parts = column![failure_rows(
        vec![FailureRow {
            word,
            reasons: vec![reason],
            retry: retry.map(|message| {
                (
                    lang.text(Msg::SettingsAccountsReenterPassword).to_owned(),
                    send(message),
                )
            }),
        }],
        palette,
    )]
    .spacing(spacing::M);
    parts = parts.push(disclosure(
        lang.text(Msg::SettingsAccountsDetailsLabel),
        card.details_open,
        send(AccountsMessage::ToggleDetails),
        palette,
    ));
    if card.details_open {
        parts = parts.push(dim(details_text(error, lang), palette));
    }
    Some(parts.into())
}

fn details_text(error: &MailError, lang: Language) -> String {
    let found = match error {
        MailError::PasswordRejected(detail)
        | MailError::HostNotFound(detail)
        | MailError::Refused(detail)
        | MailError::Unreachable(detail) => Some(detail),
        _ => None,
    };
    match found {
        Some(detail) if !detail.said.is_empty() => {
            let label = if detail.server.is_empty() {
                lang.text(Msg::SettingsAccountsDetailsSystem).to_owned()
            } else {
                fill_template(
                    lang.text(Msg::SettingsAccountsDetailsAnswer),
                    &[("{server}", detail.server.as_str())],
                )
            };
            format!("{label}: {}", detail.said)
        }
        _ => lang.text(Msg::SettingsAccountsDetailsNone).to_owned(),
    }
}

fn servers_block<'a>(
    card: &'a AccountCard,
    lang: Language,
    palette: &Palette,
    above: &impl Fn(Msg, Element<'a, Message>) -> Element<'a, Message>,
    text_input: &impl Fn(AccountField, &str) -> Element<'a, Message>,
) -> Element<'a, Message> {
    let servers_note = if card.servers_open {
        if card.servers_toggled || card.provider_locked {
            None
        } else {
            Some(Msg::SettingsAccountsServersAutoNote)
        }
    } else {
        Some(Msg::SettingsAccountsServersClosedNote)
    };
    let mut block = column![].spacing(spacing::M);
    block = block.push(disclosure(
        lang.text(Msg::SettingsAccountsServersToggle),
        card.servers_open,
        send(AccountsMessage::ToggleServers),
        palette,
    ));
    if let Some(key) = servers_note {
        block = block.push(dim(lang.text(key), palette));
    }
    if !card.servers_open {
        return block.into();
    }
    let server_and_port = |host: Element<'a, Message>, port: Element<'a, Message>| {
        row![
            container(above(Msg::SettingsAccountsFieldHost, host)).width(Length::Fill),
            container(above(Msg::SettingsAccountsFieldPort, port)).width(PORT_WIDTH),
        ]
        .spacing(spacing::XL)
    };
    let same = card.smtp_host.trim().is_empty();
    let outgoing_host: Element<'a, Message> = if same {
        kit::text_field(
            "",
            card.host.as_str(),
            super::view::field_id(AccountField::SmtpHost),
            None::<fn(String) -> Message>,
            send(AccountsMessage::Check),
            palette,
        )
    } else {
        text_input(AccountField::SmtpHost, "")
    };
    let outgoing_port: Element<'a, Message> = if same {
        kit::text_field(
            "",
            card.smtp_port.as_str(),
            super::view::field_id(AccountField::SmtpPort),
            None::<fn(String) -> Message>,
            send(AccountsMessage::Check),
            palette,
        )
    } else {
        text_input(AccountField::SmtpPort, "")
    };
    block = block
        .push(heading(Msg::SettingsAccountsIncomingTitle, lang, palette))
        .push(server_and_port(
            text_input(AccountField::Host, ""),
            text_input(AccountField::Port, ""),
        ))
        .push(security_choice(
            card.security,
            AccountsMessage::Security,
            lang,
            palette,
        ))
        .push(dim(lang.text(Msg::SettingsAccountsSslNote), palette))
        .push(above(
            Msg::SettingsAccountsFieldUser,
            text_input(AccountField::User, ""),
        ))
        .push(dim(lang.text(Msg::SettingsAccountsUserNote), palette))
        .push(heading(Msg::SettingsAccountsOutgoingTitle, lang, palette))
        .push(server_and_port(outgoing_host, outgoing_port));
    if !same {
        block = block.push(security_choice(
            card.smtp_security,
            AccountsMessage::SmtpSecurity,
            lang,
            palette,
        ));
    }
    block = block
        .push(form_line(
            lang.text(Msg::SettingsAccountsFieldLogin),
            dim(lang.text(Msg::SettingsAccountsSameAsIncoming), palette),
            palette,
        ))
        .push(dim(lang.text(Msg::SettingsAccountsItNote), palette))
        .push(kit::button(
            lang.text(Msg::SettingsAccountsItButton),
            Some(send(AccountsMessage::CopyItQuestion)),
            Tone::Secondary,
            palette,
        ));
    block.into()
}

/// The two servers of the provider, one line each.
fn provider_servers<'a>(
    card: &AccountCard,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let Some((imap, smtp)) = card.provider.map(MailProvider::servers) else {
        return Vec::new();
    };
    [
        (Msg::SettingsAccountsLineRead, imap),
        (Msg::SettingsAccountsLineSend, smtp),
    ]
    .into_iter()
    .map(|(label, server)| {
        form_line(
            lang.text(label),
            dim(
                server_line(&server.host, server.port, server.security, lang),
                palette,
            ),
            palette,
        )
    })
    .collect()
}

fn heading<'a>(msg: Msg, lang: Language, palette: &Palette) -> Element<'a, Message> {
    iced::widget::text(lang.text(msg).to_owned())
        .size(ncrs_ui_kit::theme::font_size::BODY)
        .font(ncrs_ui_kit::APP_FONT_BOLD)
        .color(palette.text)
        .into()
}

/// What the server settings of a provider are, one line each; kept next to the dialog so a
/// provider's servers show as plain text.
fn server_line(host: &str, port: u16, security: MailSecurity, lang: Language) -> String {
    fill_template(
        lang.text(Msg::SettingsAccountsServerLine),
        &[
            ("{host}", host),
            ("{port}", &port.to_string()),
            (
                "{security}",
                lang.text(match security {
                    MailSecurity::Tls => Msg::SettingsAccountsSecurityTls,
                    MailSecurity::StartTls => Msg::SettingsAccountsSecurityStarttls,
                }),
            ),
        ],
    )
}
