//! The form: the head with the state of the send, the fields, the text with the answered mail
//! below it, the attachments and the buttons at the bottom.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_config::keymap::chord_label;
use ncrs_core::{Column, DateFormat, EntryDetails, FileEntry, Selection, SizeFormat};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::confirm::ConfirmButton;
use ncrs_ui_kit::file_row::{file_row, RowExtras, SizeProgress};
use ncrs_ui_kit::format::home_relative;
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::hermes_state_line::{hermes_state_line, HermesStateLine, StateWord};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{
    address_line, compose_head, draft_dialog, from_select, AddressLine, ComposeHead, DraftDialog,
    FromChoice, FromSelect, HeadTone, Suggestion,
};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::page_paragraph;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{self, font_size, size, spacing};
use ncrs_ui_kit::APP_FONT_BOLD;

use super::addresses::shown_recipient;
use super::message::Message as ComposeMessage;
use super::state::{Attachment, Compose, Field, Phase};
use super::texts::{drafts_path, recipient_label};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::fill;

pub(in crate::compose) const ID_TO: &str = "mail-compose-to";
const ID_CC: &str = "mail-compose-cc";
const ID_BCC: &str = "mail-compose-bcc";
const ID_SUBJECT: &str = "mail-compose-subject";
pub(in crate::compose) const ID_TEXT: &str = "mail-compose-text";
const SCROLL_ID: &str = "mail-compose";
const TEXT_HEIGHT: f32 = 240.0;
const TEXT_HEIGHT_WITH_QUOTE: f32 = 170.0;
const SEND_KEY: Named = Named::Enter;
const HERMES_KEY: &str = "F2";
const ATTACH_KEY: &str = "F5";

/// The key that sends, as this platform spells it.
pub fn send_key_label() -> String {
    let command = if cfg!(target_os = "macos") {
        Modifiers::LOGO
    } else {
        Modifiers::CTRL
    };
    chord_label(command, &Key::Named(SEND_KEY))
}

fn dim_small<'a>(
    content: impl iced::widget::text::IntoFragment<'a>,
    palette: &Palette,
) -> Element<'a, ComposeMessage> {
    text(content)
        .size(font_size::SMALL)
        .color(palette.dim_text)
        .wrapping(Wrapping::None)
        .into()
}

fn caption<'a>(label: String, palette: &Palette) -> Element<'a, ComposeMessage> {
    text(label)
        .size(font_size::SMALL)
        .font(APP_FONT_BOLD)
        .color(palette.dim_text)
        .wrapping(Wrapping::None)
        .into()
}

fn label_cell<'a>(label: &'a str, palette: &Palette) -> Element<'a, ComposeMessage> {
    container(
        text(label)
            .size(font_size::BODY)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    )
    .width(size::FORM_LABEL)
    .into()
}

/// "Senden", "Als Entwurf", "Verwerfen…" at the left, "Hermes schreibt den Text" at the right.
fn buttons<'a>(ctx: ViewCtx<'a>, is_enabled: bool) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let press = |message: ComposeMessage| is_enabled.then_some(message);
    row![
        kit::key_button(
            ctx.lang.text(Msg::MailViewComposeSend),
            &send_key_label(),
            press(ComposeMessage::Send),
            Tone::Primary,
            palette,
        ),
        kit::button(
            ctx.lang.text(Msg::MailViewComposeSaveDraft),
            press(ComposeMessage::SaveDraft),
            Tone::Secondary,
            palette,
        ),
        kit::button(
            ctx.lang.text(Msg::MailViewComposeDiscardButton),
            press(ComposeMessage::AskDiscard),
            Tone::Secondary,
            palette,
        ),
        Space::new().width(Length::Fill),
        kit::key_button(
            ctx.lang.text(Msg::MailViewComposeHermesText),
            HERMES_KEY,
            press(ComposeMessage::HermesText),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn head<'a>(form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let (tone, actions) = match &form.phase {
        Phase::Editing => (HeadTone::Plain, Vec::new()),
        Phase::Sending { done, total } => (
            HeadTone::Sending {
                fraction: (*done as f32 / (*total).max(1) as f32).clamp(0.0, 1.0),
            },
            Vec::new(),
        ),
        Phase::Sent { .. } => (
            HeadTone::Sent,
            vec![kit::text_link(
                ctx.lang.text(Msg::MailViewComposeOpenSent),
                ComposeMessage::OpenSent,
                palette,
            )],
        ),
        Phase::NotSent { failure, .. } => {
            let mut actions = vec![kit::small_button(
                ctx.lang.text(Msg::MailViewComposeSendAgain),
                Some(ComposeMessage::Send),
                Tone::Primary,
                palette,
            )];
            if failure.needs_account() {
                actions.push(kit::text_link(
                    ctx.lang.text(Msg::MailViewComposeOpenAccounts),
                    ComposeMessage::OpenAccounts,
                    palette,
                ));
            }
            (HeadTone::Failed, actions)
        }
    };
    compose_head(
        ComposeHead {
            title: &form.shown.head_title,
            tone,
            status: &form.shown.head_status,
            detail: &form.shown.head_detail,
            right: &form.shown.head_right,
            actions,
        },
        palette,
    )
}

fn from_choice<'a>(
    state: &State,
    form: &'a Compose,
    ctx: ViewCtx<'a>,
) -> Element<'a, ComposeMessage> {
    let choices = form
        .shown
        .accounts
        .iter()
        .map(|account| {
            let chosen = account.account == form.account;
            let works = state.account_state(&account.account).is_ready();
            FromChoice {
                chip: &account.chip,
                address: &account.address,
                provider: &account.provider,
                trouble: &account.trouble,
                chosen,
                on_press: (works || chosen)
                    .then(|| ComposeMessage::FromChosen(account.account.clone())),
            }
        })
        .collect();
    let footer = form.shown.unavailable.first().map(|(_, reason)| {
        row![
            kit::error_line(reason.as_str(), ctx.palette),
            kit::text_link(
                ctx.lang.text(Msg::MailViewComposeOpenAccounts),
                ComposeMessage::OpenAccounts,
                ctx.palette,
            ),
        ]
        .spacing(spacing::XS)
        .into()
    });
    from_select(
        FromSelect {
            label: ctx.lang.text(Msg::MailViewFactFrom),
            choices,
            open: form.from_open && form.is_open_for_edits(),
            on_toggle: ComposeMessage::ToggleFrom,
            footer,
        },
        ctx.palette,
    )
}

fn address_row<'a>(
    form: &'a Compose,
    field: Field,
    label: Msg,
    id: &'static str,
    trailing: Option<Element<'a, ComposeMessage>>,
    ctx: ViewCtx<'a>,
) -> Element<'a, ComposeMessage> {
    let value = match field {
        Field::To => &form.to_input,
        Field::Cc => &form.cc,
        Field::Bcc => &form.bcc,
        Field::Subject => &form.subject,
    };
    let editable = !form.is_sent();
    let suggestions = if form.suggest_field == field {
        form.shown
            .suggestions
            .iter()
            .map(|(name, detail)| Suggestion {
                name: name.as_str(),
                detail: detail.as_str(),
            })
            .collect()
    } else {
        Vec::new()
    };
    address_line(
        AddressLine {
            label: ctx.lang.text(label),
            value,
            id: iced::widget::Id::new(id),
            chips: if field == Field::To {
                form.to
                    .iter()
                    .enumerate()
                    .map(|(index, recipient)| {
                        (
                            shown_recipient(
                                recipient.name.as_deref().unwrap_or_default(),
                                &recipient.address,
                            ),
                            ComposeMessage::RemoveRecipient(index),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            },
            suggestions,
            chosen: Some(form.suggestion_chosen),
            on_input: editable.then(|| -> Box<dyn Fn(String) -> ComposeMessage> {
                Box::new(move |typed| ComposeMessage::Input(field, typed))
            }),
            on_submit: ComposeMessage::Submitted(field),
            on_pick: Box::new(ComposeMessage::SuggestionPicked),
            trailing,
            hint: ctx.lang.text(Msg::MailViewComposeSuggestionHint),
        },
        ctx.palette,
    )
}

fn subject_row<'a>(form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, ComposeMessage> {
    row![
        label_cell(ctx.lang.text(Msg::MailViewComposeSubject), ctx.palette),
        kit::text_field(
            "",
            &form.subject,
            iced::widget::Id::new(ID_SUBJECT),
            (!form.is_sent())
                .then_some(|typed: String| ComposeMessage::Input(Field::Subject, typed)),
            ComposeMessage::Submitted(Field::Subject),
            ctx.palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn entry_of(file: &Attachment) -> FileEntry {
    FileEntry {
        name: OsString::from(&file.name),
        path: PathBuf::from(&file.name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: file.size,
        modified: None,
        folder_size: None,
        details: EntryDetails::default(),
    }
}

/// Where the file lies and how it came in, after what Hermes did with it.
fn attachment_detail(file: &Attachment, ctx: ViewCtx<'_>) -> String {
    let mut parts: Vec<String> = file
        .path
        .parent()
        .map(|folder| home_relative(folder, ctx.home))
        .into_iter()
        .collect();
    if file.by_f5 {
        parts.push(ctx.lang.text(Msg::MailViewComposeAttachedByF5).to_owned());
    }
    parts.join(" · ")
}

/// No date and no Hermes column: the name takes the width they would hold.
const ATTACHMENT_COLUMNS: [Column; 3] = [Column::Icon, Column::Name, Column::Size];

/// One line per attachment: the file row, what Hermes did with the file, and the cross.
fn attachment_row<'a>(
    index: usize,
    file: &Attachment,
    ctx: ViewCtx<'a>,
) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let listed = file_row(
        &entry_of(file),
        Selection::default(),
        true,
        palette,
        |_click| ComposeMessage::Noop,
        Row::new(),
        RowExtras {
            columns: ColumnLayout {
                columns: &ATTACHMENT_COLUMNS,
                widths: &[],
                date_format: DateFormat::Iso,
                size_format: SizeFormat::Readable,
                lang: ctx.lang,
                git: false,
            },
            special: None,
            hermes: None,
            compare: CompareCell::default(),
            hit_scope: None,
            third_line: None,
            has_note: false,
            git: GitCell::default(),
            size_progress: SizeProgress::default(),
        },
    );
    let detail = attachment_detail(file, ctx);
    let state_line: Element<'a, ComposeMessage> = if file.filed_in.is_some() {
        hermes_state_line(
            HermesStateLine {
                word: StateWord::File(HermesFileState::Filed),
                note: "",
                detail: &detail,
                with_icon: true,
                word_ink: None,
                detail_ink: palette.dim_text,
                font: font_size::SMALL,
                lang: ctx.lang,
            },
            palette,
        )
    } else {
        dim_small(detail, palette)
    };
    row![
        container(listed).width(Length::FillPortion(3)),
        container(state_line).width(Length::FillPortion(2)),
        kit::small_button(
            "×",
            Some(ComposeMessage::RemoveAttachment(index)),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::XS)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn attachments<'a>(form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let mut title = row![caption(
        ctx.lang
            .text(Msg::MailViewComposeAttachments)
            .to_uppercase(),
        palette
    )]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if !form.attachments.is_empty() {
        title = title.push(dim_small(form.shown.attachments_total.as_str(), palette));
    }
    title = title
        .push(Space::new().width(Length::Fill))
        .push(kit::small_button(
            ctx.lang.text(Msg::MailViewComposeAddFile),
            Some(ComposeMessage::AddAttachment),
            Tone::Secondary,
            palette,
        ));
    let rows = column(
        form.attachments
            .iter()
            .enumerate()
            .map(|(index, file)| attachment_row(index, file, ctx)),
    );
    let hint = row![
        kit::key_cap(ATTACH_KEY, palette),
        dim_small(ctx.lang.text(Msg::MailViewComposeF5Hint), palette),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    column![title, rows, hint].spacing(spacing::XS).into()
}

/// The text field with the answered mail below it, dim and set off by a rule at the left.
fn text_block<'a>(form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let title = row![
        caption(
            ctx.lang.text(Msg::MailViewComposeText).to_uppercase(),
            palette
        ),
        dim_small(ctx.lang.text(Msg::MailViewComposePlainText), palette),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let height = if form.quote.is_some() {
        TEXT_HEIGHT_WITH_QUOTE
    } else {
        TEXT_HEIGHT
    };
    let mut body = column![container(kit::text_area_sending(
        &form.editor.0,
        ID_TEXT,
        (!form.is_sent()).then_some(ComposeMessage::Edited),
        ComposeMessage::Send,
        palette,
    ))
    .height(Length::Fixed(height))]
    .spacing(spacing::M);
    if let Some(quote) = &form.quote {
        body = body.push(
            row![
                theme::vertical_rule(palette.border_inactive),
                column![
                    kit::dim(quote.header.as_str(), palette),
                    page_paragraph(quote.body.as_str(), font_size::BODY, palette.dim_text),
                ]
                .spacing(spacing::XS),
            ]
            .spacing(spacing::M),
        );
    }
    column![
        title,
        container(body)
            .padding(spacing::M)
            .width(Length::Fill)
            .style(theme::outlined_in(palette.border_inactive))
    ]
    .spacing(spacing::XS)
    .into()
}

/// The form in the place of the panels.
pub fn page<'a>(state: &'a State, form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let cc_link = kit::text_link(
        ctx.lang.text(if form.show_cc {
            Msg::MailViewComposeHideCc
        } else {
            Msg::MailViewComposeShowCc
        }),
        ComposeMessage::ToggleCc,
        palette,
    );
    let mut content = column![
        head(form, ctx),
        from_choice(state, form, ctx),
        address_row(
            form,
            Field::To,
            Msg::MailViewFactTo,
            ID_TO,
            Some(cc_link),
            ctx
        ),
    ]
    .spacing(spacing::M);
    if form.show_cc {
        content = content
            .push(address_row(
                form,
                Field::Cc,
                Msg::MailViewComposeCc,
                ID_CC,
                None,
                ctx,
            ))
            .push(address_row(
                form,
                Field::Bcc,
                Msg::MailViewComposeBcc,
                ID_BCC,
                None,
                ctx,
            ));
    }
    content = content
        .push(subject_row(form, ctx))
        .push(text_block(form, ctx))
        .push(attachments(form, ctx));
    if !form.is_sent() {
        content = content.push(buttons(ctx, !form.is_sending()));
    }
    content = content
        .push(theme::horizontal_rule(palette.border_inactive))
        .push(
            row![
                dim_small(form.shown.hint_keys.as_str(), palette),
                Space::new().width(Length::Fill),
                dim_small(form.shown.hint_drafts.as_str(), palette),
            ]
            .align_y(alignment::Vertical::Center),
        );
    let padded = container(content).padding(spacing::L).width(Length::Fill);
    page_scroll_padded(SCROLL_ID, padded.into(), Padding::ZERO).map(Message::Compose)
}

/// The question when the form is left, when there is one.
pub fn ask_dialog<'a>(
    state: &'a State,
    form: &'a Compose,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let ask = form.ask?;
    let to = recipient_label(form, ctx.lang);
    let (title, body) = if ask.can_keep {
        (
            Msg::MailViewComposeAskTitle,
            fill(
                ctx.lang,
                Msg::MailViewComposeAskBody,
                &[
                    ("{to}", &to),
                    ("{path}", &drafts_path(state, form, ctx.lang)),
                ],
            ),
        )
    } else {
        (
            Msg::MailViewComposeDiscardTitle,
            fill(ctx.lang, Msg::MailViewComposeDiscardBody, &[("{to}", &to)]),
        )
    };
    let dialog = draft_dialog(
        DraftDialog {
            title: ctx.lang.text(title).to_owned(),
            body,
            keep: ask.can_keep.then(|| ConfirmButton {
                label: ctx.lang.text(Msg::MailViewComposeKeep),
                key: Some(kit::ENTER_KEY.to_owned()),
            }),
            discard: ConfirmButton {
                label: ctx.lang.text(Msg::MailViewComposeDiscard),
                key: None,
            },
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: None,
            },
            focus: ask.focus,
            on_keep: ComposeMessage::Keep,
            on_discard: ComposeMessage::Discard,
            on_cancel: ComposeMessage::AskCancel,
            window: ctx.window,
            lang: ctx.lang,
            hint: Some(ctx.lang.text(Msg::MailViewComposeAskHint).to_owned()),
        },
        ctx.palette,
    );
    Some(dialog.map(Message::Compose))
}
