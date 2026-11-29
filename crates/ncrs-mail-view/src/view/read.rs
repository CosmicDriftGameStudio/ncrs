//! One mail read big (F3): the head with its buttons, the band that says what Hermes did, the
//! attachments as file rows, the text and the sender's earlier mails.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::widget::{column, container, row, text, Column};
use iced::{alignment, Element, Length, Padding};
use ncrs_core::{EntryDetails, FileEntry, Selection};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{file_row, state_glyph, RowClick, RowExtras, SizeProgress};
use ncrs_ui_kit::format::{home_relative, size_compact, stamp_with_weekday};
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::kit::{self, Icon, Tone};
use ncrs_ui_kit::mail_kit::{
    mail_attachment_line, mail_read_head, mail_section_bar, mail_state_band, MailAttachmentLine,
    MailFact, MailReadHead, MailStateBand,
};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::theme::{self, font_size, spacing};
use ncrs_ui_kit::APP_FONT_BOLD;

use super::body;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::source::{AttachmentItem, AttachmentProblem, MailFiling};
use crate::state::State;
use crate::texts::fill;

const ATTACHMENT_FILE_WIDTH: f32 = 440.0;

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

fn buttons<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let key_button = |shortcut: Shortcut| {
        kit::key_button(
            ctx.lang.text(shortcut.label_message()),
            &ctx.keys.label(shortcut),
            Some(shortcut.message()),
            Tone::Secondary,
            ctx.palette,
        )
    };
    vec![
        kit::segmented(
            &[
                (
                    ctx.lang.text(Msg::MailViewTabView),
                    Message::ShowSource(false),
                ),
                (
                    ctx.lang.text(Msg::MailViewTabSource),
                    Message::ShowSource(true),
                ),
            ],
            usize::from(state.show_source),
            true,
            ctx.palette,
        ),
        key_button(Shortcut::Reply),
        key_button(Shortcut::ReplyAll),
        key_button(Shortcut::AskHermes),
    ]
}

fn head<'a>(
    state: &'a State,
    ctx: ViewCtx<'a>,
    date: &str,
    folder_line: &str,
) -> Element<'a, Message> {
    let (Some(item), body) = (state.current(), state.body()) else {
        return column![].into();
    };
    let from = body.map_or(item.sender.as_str(), |loaded| loaded.from.as_str());
    let mut left = vec![MailFact {
        label: ctx.lang.text(Msg::MailViewFactFrom),
        value: from,
        chip: "",
    }];
    if let Some(loaded) = body {
        left.push(MailFact {
            label: ctx.lang.text(Msg::MailViewFactTo),
            value: &loaded.to,
            chip: "",
        });
    }
    let right = vec![
        MailFact {
            label: ctx.lang.text(Msg::MailViewFactDate),
            value: date,
            chip: "",
        },
        MailFact {
            label: ctx.lang.text(Msg::MailViewFactAccount),
            value: folder_line,
            chip: &item.account_label,
        },
    ];
    mail_read_head(
        MailReadHead {
            subject: &item.subject,
            left,
            right,
            actions: buttons(state, ctx),
        },
        ctx.palette,
    )
}

/// Where the mail lies now, with "Stand 13:58" for an account that is out of reach.
fn folder_line(state: &State, ctx: ViewCtx<'_>) -> String {
    let place = state.shown.account_line.as_str();
    let line = fill(ctx.lang, Msg::MailViewReadFolder, &[("{path}", place)]);
    let stamp = state
        .shown
        .rows
        .get(state.cursor())
        .map(|row| row.stand.as_str())
        .filter(|text| !text.is_empty());
    match stamp {
        Some(text) => format!("{line} \u{b7} {text}"),
        None => line,
    }
}

/// "27.11. 14:02 · Regel Stadtwerke Nord, automatisch → Privat › Rechnungen".
fn filed_rest(filing: &MailFiling, state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let at = filing.filed_at?;
    let when = ncrs_ui_kit::format::stamp_short_of(Some(at), ctx.now, ctx.lang);
    let manner = match filing.automatic {
        Some(true) => Some(ctx.lang.text(Msg::MailViewStateAutomatic)),
        Some(false) => Some(ctx.lang.text(Msg::MailViewStateWithOk)),
        None => None,
    };
    let by = match (&filing.rule_name, manner) {
        (Some(name), Some(way)) => format!("Regel {name}, {way}"),
        (Some(name), None) => format!("Regel {name}"),
        (None, Some(way)) => way.to_owned(),
        (None, None) => String::new(),
    };
    let place = state.shown.account_line.as_str();
    Some(fill(
        ctx.lang,
        Msg::MailViewReadFiledRest,
        &[("{when}", &when), ("{by}", &by), ("{place}", place)],
    ))
}

fn band<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let filing = state.body()?.filing.as_ref()?;
    let detail = state.shown.recognized_line.as_str();
    if filing.waiting {
        return Some(mail_state_band(
            MailStateBand {
                state: HermesFileState::Inquiry,
                word: state_label(HermesFileState::Inquiry, ctx.lang),
                rest: ctx.lang.text(Msg::MailViewReadWaitingRest),
                detail,
                link: Some(activity_link(ctx)),
                action: Some(kit::button(
                    ctx.lang.text(Msg::MailViewReadSuggestRule),
                    Some(Message::SuggestRule),
                    Tone::Secondary,
                    ctx.palette,
                )),
            },
            ctx.palette,
        ));
    }
    let rest = filed_rest(filing, state, ctx)?;
    Some(mail_state_band(
        MailStateBand {
            state: HermesFileState::Filed,
            word: state_label(HermesFileState::Filed, ctx.lang),
            rest: &rest,
            detail,
            link: Some(activity_link(ctx)),
            action: None,
        },
        ctx.palette,
    ))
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
        iced::widget::Row::new(),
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
    let mut after: Vec<Element<'a, Message>> = Vec::new();
    match (item.filed_state, &item.filed_as) {
        (Some(HermesFileState::Filed), Some(path)) => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let folder = path
                .parent()
                .map(|folder| home_relative(folder, ctx.home))
                .unwrap_or_default();
            after.push(state_glyph(HermesFileState::Filed, palette, 0.0));
            after.push(state_word(HermesFileState::Filed, "", ctx));
            after.push(kit::paragraph(format!("\u{2192} {name}"), palette));
            after.push(kit::dim(
                fill(
                    ctx.lang,
                    Msg::MailViewReadAttachmentIn,
                    &[("{folder}", &folder)],
                ),
                palette,
            ));
            after.push(kit::text_link(
                ctx.lang.text(Msg::MailViewShowFile),
                Message::ShowFile(path.clone()),
                palette,
            ));
        }
        (Some(state @ HermesFileState::Inquiry), _) => {
            after.push(state_glyph(state, palette, 0.0));
            after.push(state_word(
                state,
                ctx.lang.text(Msg::MailViewReadWaitingRest),
                ctx,
            ));
        }
        _ => {}
    }
    let mut block = Column::new().push(mail_attachment_line(MailAttachmentLine {
        file_width: ATTACHMENT_FILE_WIDTH,
        file: listed,
        after,
    }));
    if item.problem == Some(AttachmentProblem::Encrypted) {
        block = block.push(
            container(
                row![
                    kit::icon(Icon::TriangleAlert, palette.error),
                    kit::error_line(
                        fill(
                            ctx.lang,
                            Msg::MailViewAttachmentEncrypted,
                            &[("{name}", &item.file_name)],
                        ),
                        palette,
                    ),
                ]
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
            )
            .padding([spacing::M, spacing::XL])
            .width(Length::Fill),
        );
    }
    block.into()
}

/// The state word in its colour, with what follows it in the same colour.
fn state_word<'a>(state: HermesFileState, note: &str, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    text(format!("{}{note}", state_label(state, ctx.lang)))
        .size(font_size::BODY)
        .font(APP_FONT_BOLD)
        .color(theme::hermes_state_color(ctx.palette, state))
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}

fn gone<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    state.current()?.gone_since?;
    let palette = ctx.palette;
    let mut line = row![
        kit::warning_line(state.shown.gone_title.as_str(), palette),
        kit::dim(ctx.lang.text(Msg::MailViewGoneBody), palette),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if !state.stored_shown {
        line = line.push(kit::text_link(
            ctx.lang.text(Msg::MailViewReadStored),
            Message::ReadStored,
            palette,
        ));
    }
    Some(
        container(line)
            .padding([spacing::M, spacing::XL])
            .width(Length::Fill)
            .into(),
    )
}

pub fn page<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(item) = state.current() else {
        return container(kit::dim(ctx.lang.text(Msg::MailViewPreviewEmpty), palette))
            .padding(spacing::L)
            .into();
    };
    let folder = folder_line(state, ctx);
    let sent = state
        .body()
        .and_then(|loaded| loaded.sent_at)
        .or(item.sent_at);
    let date = stamp_with_weekday(sent, ctx.lang);
    let mut page = Column::new().push(head(state, ctx, &date, &folder));
    page = page.push(theme::horizontal_rule(palette.border_inactive));
    if let Some(band) = band(state, ctx) {
        page = page.push(band);
    }
    if let Some(gone) = gone(state, ctx) {
        page = page.push(gone);
    }
    let body_of = state.body();
    if let Some(loaded) = body_of.filter(|loaded| !loaded.attachments.is_empty()) {
        let total: u64 = loaded.attachments.iter().map(|listed| listed.size).sum();
        let detail = fill(
            ctx.lang,
            Msg::MailViewReadAttachmentsDetail,
            &[
                ("{count}", &loaded.attachments.len().to_string()),
                ("{size}", &size_compact(total, ctx.lang)),
            ],
        );
        page = page.push(mail_section_bar(
            ctx.lang.text(Msg::MailViewReadAttachments),
            &detail,
            None::<Element<'a, Message>>,
            palette,
        ));
        for listed in &loaded.attachments {
            page = page.push(attachment(listed, ctx));
        }
    }
    let text_hidden = item.gone_since.is_some() && !state.stored_shown;
    page = page.push(body::text(state, ctx, text_hidden));
    if let Some(loaded) = body_of.filter(|loaded| !loaded.earlier.is_empty()) {
        page = page.push(body::earlier(state, loaded, ctx));
    }
    page_scroll_padded(
        crate::update::READ_ID,
        page.padding(Padding::ZERO).into(),
        Padding::ZERO,
    )
}

fn activity_link<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    kit::text_link(
        ctx.lang.text(Msg::MailViewStatusActivity),
        Message::ShowActivity,
        ctx.palette,
    )
}
