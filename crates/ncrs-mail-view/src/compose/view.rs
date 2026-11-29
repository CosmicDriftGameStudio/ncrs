//! The form: the head with the buttons or the state of the send, the fields, the attachments
//! and the text with the answered mail below it.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_config::keymap::chord_label;
use ncrs_core::{EntryDetails, FileEntry, Selection};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::confirm::ConfirmButton;
use ncrs_ui_kit::file_row::{file_row, RowExtras, SizeProgress};
use ncrs_ui_kit::format::home_relative;
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{
    address_field, draft_dialog, segment_choice, send_progress_header, AddressField, DraftDialog,
    SegmentChoice, SegmentOption, SendPhase, SendProgress, Suggestion,
};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::page_paragraph;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{self, font_size, size, spacing};
use ncrs_ui_kit::APP_FONT_BOLD;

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
const TEXT_HEIGHT: f32 = 280.0;
const SEND_KEY: Named = Named::Enter;
const HERMES_KEY: &str = "F2";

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
            Tone::DangerOutline,
            palette,
        ),
        kit::key_button(
            ctx.lang.text(Msg::MailViewComposeHermesText),
            HERMES_KEY,
            press(ComposeMessage::HermesText),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .into()
}

/// What the form is and for whom, with where its draft lies.
fn titles<'a>(
    state: &'a State,
    form: &'a Compose,
    ctx: ViewCtx<'a>,
) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let mut head = column![
        text(&form.shown.form_title)
            .size(font_size::TITLE)
            .font(APP_FONT_BOLD)
            .wrapping(Wrapping::None),
        kit::dim(&form.shown.form_detail, palette),
    ]
    .spacing(spacing::XS);
    if form.draft_saved_in.is_some() {
        head = head.push(kit::dim(
            fill(
                ctx.lang,
                Msg::MailViewComposeDraftLies,
                &[("{path}", &drafts_path(state, form, ctx.lang))],
            ),
            palette,
        ));
    }
    head.into()
}

fn head<'a>(state: &'a State, form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, ComposeMessage> {
    let palette = ctx.palette;
    let progress = |phase: SendPhase, actions: Vec<Element<'a, ComposeMessage>>| {
        send_progress_header(
            SendProgress {
                phase,
                title: &form.shown.head_title,
                detail: Some(&form.shown.head_detail),
                actions,
            },
            palette,
        )
    };
    match &form.phase {
        Phase::Editing => column![titles(state, form, ctx), buttons(ctx, true)]
            .spacing(spacing::M)
            .into(),
        Phase::Sending { done, total } => column![
            titles(state, form, ctx),
            progress(
                SendPhase::Sending {
                    fraction: (*done as f32 / (*total).max(1) as f32).clamp(0.0, 1.0),
                    angle: 0.0,
                },
                Vec::new(),
            ),
            buttons(ctx, false),
        ]
        .spacing(spacing::M)
        .into(),
        Phase::Sent { .. } => progress(
            SendPhase::Sent,
            vec![kit::small_button(
                ctx.lang.text(Msg::MailViewComposeOpenSent),
                Some(ComposeMessage::OpenSent),
                Tone::Secondary,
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
                actions.push(kit::small_button(
                    ctx.lang.text(Msg::MailViewComposeOpenAccounts),
                    Some(ComposeMessage::OpenAccounts),
                    Tone::Secondary,
                    palette,
                ));
            }
            column![progress(SendPhase::Failed, actions), buttons(ctx, true)]
                .spacing(spacing::M)
                .into()
        }
    }
}

fn trouble<'a>(form: &'a Compose, ctx: ViewCtx<'a>) -> Option<Element<'a, ComposeMessage>> {
    if form.shown.trouble.is_empty() {
        return None;
    }
    Some(
        container(
            row![
                container(kit::warning_line(form.shown.trouble.as_str(), ctx.palette))
                    .width(Length::Fill),
                kit::small_button(
                    ctx.lang.text(Msg::MailViewComposeOpenAccounts),
                    Some(ComposeMessage::OpenAccounts),
                    Tone::Secondary,
                    ctx.palette,
                ),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        )
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(ctx.palette.error))
        .into(),
    )
}

fn from_choice<'a>(form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, ComposeMessage> {
    let options = form
        .shown
        .accounts
        .iter()
        .map(|(account, label)| SegmentOption {
            label: label.as_str(),
            count: None,
            on_press: ComposeMessage::FromChosen(account.clone()),
        })
        .collect();
    let selected = form
        .shown
        .accounts
        .iter()
        .position(|(account, _)| *account == form.account)
        .unwrap_or_default();
    let choice = segment_choice(
        SegmentChoice {
            title: ctx.lang.text(Msg::MailViewFactFrom),
            options,
            selected,
            key_hint: None,
            focused: false,
        },
        ctx.palette,
    );
    let mut column = column![choice].spacing(spacing::XS);
    for (label, reason) in &form.shown.unavailable {
        column = column.push(
            row![
                kit::dim(format!("{label}: {reason} ·"), ctx.palette),
                kit::text_link(
                    ctx.lang.text(Msg::MailViewComposeOpenAccounts),
                    ComposeMessage::OpenAccounts,
                    ctx.palette,
                ),
            ]
            .spacing(spacing::XS),
        );
    }
    column.into()
}

fn address_row<'a>(
    form: &'a Compose,
    field: Field,
    label: Msg,
    id: &'static str,
    ctx: ViewCtx<'a>,
) -> Element<'a, ComposeMessage> {
    let value = match field {
        Field::To => &form.to,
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
    address_field(
        AddressField {
            label: ctx.lang.text(label),
            placeholder: "",
            value,
            id: iced::widget::Id::new(id),
            suggestions,
            chosen: Some(form.suggestion_chosen),
            on_input: editable.then(|| -> Box<dyn Fn(String) -> ComposeMessage> {
                Box::new(move |typed| ComposeMessage::Input(field, typed))
            }),
            on_submit: ComposeMessage::Submitted(field),
            on_pick: Box::new(ComposeMessage::SuggestionPicked),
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

/// The second line of an attachment: where the file lies and what Hermes did with it.
fn attachment_detail(file: &Attachment, ctx: ViewCtx<'_>) -> String {
    let mut parts: Vec<String> = file
        .path
        .parent()
        .map(|folder| home_relative(folder, ctx.home))
        .into_iter()
        .collect();
    if let Some(folder) = &file.filed_in {
        parts.push(fill(
            ctx.lang,
            Msg::MailViewComposeAttachmentFiled,
            &[("{folder}", folder)],
        ));
    }
    if file.by_f5 {
        parts.push(ctx.lang.text(Msg::MailViewComposeAttachedByF5).to_owned());
    }
    parts.join(" · ")
}

fn attachment_row<'a>(
    index: usize,
    file: &Attachment,
    ctx: ViewCtx<'a>,
) -> Element<'a, ComposeMessage> {
    let listed = file_row(
        &entry_of(file),
        Selection::default(),
        true,
        ctx.palette,
        |_click| ComposeMessage::Noop,
        Row::new(),
        RowExtras {
            columns: ColumnLayout::standard(ctx.lang),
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
    row![
        column![
            listed,
            container(kit::dim(attachment_detail(file, ctx), ctx.palette))
                .padding(Padding::ZERO.left(spacing::L))
        ]
        .width(Length::Fill),
        kit::small_button(
            "×",
            Some(ComposeMessage::RemoveAttachment(index)),
            Tone::Secondary,
            ctx.palette,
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
    column![title, rows].spacing(spacing::XS).into()
}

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
    let mut block = column![
        title,
        container(kit::text_area_sending(
            &form.editor.0,
            ID_TEXT,
            (!form.is_sent()).then_some(ComposeMessage::Edited),
            ComposeMessage::Send,
            palette,
        ))
        .height(Length::Fixed(TEXT_HEIGHT)),
    ]
    .spacing(spacing::XS);
    if let Some(quote) = &form.quote {
        block = block.push(
            container(
                column![
                    kit::dim(quote.header.as_str(), palette),
                    page_paragraph(quote.body.as_str(), font_size::BODY, palette.dim_text),
                ]
                .spacing(spacing::XS),
            )
            .padding(spacing::M)
            .width(Length::Fill)
            .style(theme::outlined_in(palette.border_inactive)),
        );
    }
    block.into()
}

/// The form in the place of the panels.
pub fn page<'a>(state: &'a State, form: &'a Compose, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut content = column![head(state, form, ctx)].spacing(spacing::M);
    if let Some(banner) = trouble(form, ctx) {
        content = content.push(banner);
    }
    content = content
        .push(from_choice(form, ctx))
        .push(address_row(
            form,
            Field::To,
            Msg::MailViewFactTo,
            ID_TO,
            ctx,
        ))
        .push(row![
            Space::new().width(size::FORM_LABEL + spacing::M),
            kit::small_button(
                ctx.lang.text(if form.show_cc {
                    Msg::MailViewComposeHideCc
                } else {
                    Msg::MailViewComposeShowCc
                }),
                Some(ComposeMessage::ToggleCc),
                Tone::Secondary,
                palette,
            ),
        ]);
    if form.show_cc {
        content = content
            .push(address_row(
                form,
                Field::Cc,
                Msg::MailViewComposeCc,
                ID_CC,
                ctx,
            ))
            .push(address_row(
                form,
                Field::Bcc,
                Msg::MailViewComposeBcc,
                ID_BCC,
                ctx,
            ));
    }
    content = content
        .push(subject_row(form, ctx))
        .push(theme::horizontal_rule(palette.border_inactive))
        .push(attachments(form, ctx))
        .push(text_block(form, ctx));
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
                key: Some("Esc".to_owned()),
            },
            focus: ask.focus,
            on_keep: ComposeMessage::Keep,
            on_discard: ComposeMessage::Discard,
            on_cancel: ComposeMessage::AskCancel,
            window: ctx.window,
            lang: ctx.lang,
            hint: Some(ctx.lang.text(Msg::MailViewConfirmHint).to_owned()),
        },
        ctx.palette,
    );
    Some(dialog.map(Message::Compose))
}
