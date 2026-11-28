//! One mail: its head with the attachments, the boxes for what went wrong, and the text. The
//! same page is the preview in the other panel and the mail read big.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::widget::{column, container, row, Column, Row};
use iced::{Element, Length, Padding};
use ncrs_core::{EntryDetails, FileEntry, Selection};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{file_row, RowClick, RowExtras, SizeProgress};
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{mail_header, MailFact, MailHeader};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::page_paragraph;
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::source::{AttachmentItem, AttachmentProblem};
use crate::state::State;
use crate::texts::fill;

const PREVIEW_ID: &str = "mail-preview";

fn entry_of(attachment: &AttachmentItem) -> FileEntry {
    FileEntry {
        name: OsString::from(&attachment.file_name),
        path: PathBuf::from(&attachment.file_name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: attachment.size,
        modified: None,
        folder_size: None,
        details: EntryDetails::default(),
    }
}

fn attachment<'a>(item: &'a AttachmentItem, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let open = item.filed_as.clone().map(Message::ShowFile);
    let listed = file_row(
        &entry_of(item),
        Selection::default(),
        true,
        palette,
        move |click| match (click, open.clone()) {
            (RowClick::Open, Some(message)) => message,
            _ => Message::Noop,
        },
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
    let mut block = Column::new().push(listed);
    if let Some(path) = &item.filed_as {
        block = block.push(
            container(kit::small_button(
                ctx.lang.text(Msg::MailViewShowFile),
                Some(Message::ShowFile(path.clone())),
                Tone::Secondary,
                palette,
            ))
            .padding([spacing::XS, spacing::M]),
        );
    }
    if item.problem == Some(AttachmentProblem::Encrypted) {
        block = block.push(kit::warning_box(
            fill(
                ctx.lang,
                Msg::MailViewAttachmentEncrypted,
                &[("{name}", &item.file_name)],
            ),
            palette,
        ));
    }
    block.into()
}

fn actions<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let button = |shortcut: Shortcut| {
        kit::key_button(
            ctx.lang.text(shortcut.label_message()),
            &ctx.keys.label(shortcut),
            Some(shortcut.message()),
            Tone::Secondary,
            ctx.palette,
        )
    };
    row![
        button(Shortcut::Reply),
        button(Shortcut::ReplyAll),
        button(Shortcut::AskHermes),
    ]
    .spacing(spacing::M)
    .into()
}

fn gone_box<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut content = column![
        kit::warning_line(state.shown.gone_title.as_str(), palette),
        kit::dim(ctx.lang.text(Msg::MailViewGoneBody), palette),
    ]
    .spacing(spacing::XS);
    if !state.stored_shown {
        content = content.push(kit::button(
            ctx.lang.text(Msg::MailViewReadStored),
            Some(Message::ReadStored),
            Tone::Secondary,
            palette,
        ));
    }
    container(content)
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(palette.dim_text))
        .into()
}

pub fn page<'a>(state: &'a State, ctx: ViewCtx<'a>, big: bool) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(item) = state.current() else {
        return container(kit::dim(ctx.lang.text(Msg::MailViewPreviewEmpty), palette))
            .padding(spacing::L)
            .into();
    };
    let body = state.body();
    let mut facts = vec![MailFact {
        label: ctx.lang.text(Msg::MailViewFactFrom),
        value: body.map_or(item.sender.as_str(), |loaded| loaded.from.as_str()),
    }];
    if let Some(loaded) = body {
        facts.push(MailFact {
            label: ctx.lang.text(Msg::MailViewFactTo),
            value: &loaded.to,
        });
    }
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactDate),
        value: &state.shown.date,
    });
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactAccount),
        value: &state.shown.account_line,
    });
    let attachments = body.map_or_else(Vec::new, |loaded| {
        loaded
            .attachments
            .iter()
            .map(|listed| attachment(listed, ctx))
            .collect()
    });
    let mut page = column![
        mail_header(
            MailHeader {
                subject: &item.subject,
                facts,
                attachments_title: &state.shown.attachments_title,
                attachments,
            },
            palette,
        ),
        theme::horizontal_rule(palette.border_inactive),
    ];
    let mut text_block = Column::new().spacing(spacing::M).padding(spacing::L);
    if big {
        text_block = text_block.push(actions(ctx));
    }
    if item.gone_since.is_some() {
        text_block = text_block.push(gone_box(state, ctx));
    }
    let text_hidden = item.gone_since.is_some() && !state.stored_shown;
    match body {
        Some(loaded) if !text_hidden => {
            let words: Element<'a, Message> = if loaded.text.trim().is_empty() {
                kit::dim(ctx.lang.text(Msg::MailViewNoText), palette)
            } else {
                page_paragraph(loaded.text.as_str(), font_size::BODY, palette.text)
            };
            text_block = text_block.push(words);
        }
        Some(_) => {}
        None => {
            text_block = text_block.push(kit::dim(ctx.lang.text(Msg::MailViewLoading), palette));
        }
    }
    page = page.push(text_block);
    let id = if big {
        crate::update::READ_ID
    } else {
        PREVIEW_ID
    };
    page_scroll_padded(id, page.into(), Padding::ZERO)
}
