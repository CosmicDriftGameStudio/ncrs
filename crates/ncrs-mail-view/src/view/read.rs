//! One mail read big (F3): the head with its buttons, the band that says what Hermes did, the
//! attachments as file rows, the text and the sender's earlier mails.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::widget::{button, column, container, rich_text, row, span, text, Column};
use iced::{alignment, Element, Length, Padding};
use ncrs_core::{Column as FileColumn, DateFormat, EntryDetails, FileEntry, Selection, SizeFormat};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{
    file_row, state_glyph, state_glyph_inked, RowClick, RowExtras, SizeProgress,
};
use ncrs_ui_kit::format::{home_relative, size_compact, stamp_dated_of, stamp_with_weekday};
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

const ATTACHMENT_FILE_WIDTH: f32 = 470.0;

/// No date and no Hermes column: the size follows the name, and the state follows the row.
const ATTACHMENT_COLUMNS: [FileColumn; 2] = [FileColumn::Icon, FileColumn::Name];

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
        alert: "",
    }];
    if let Some(loaded) = body {
        left.push(MailFact {
            label: ctx.lang.text(Msg::MailViewFactTo),
            value: &loaded.to,
            chip: "",
            alert: "",
        });
    }
    let right = vec![
        MailFact {
            label: ctx.lang.text(Msg::MailViewFactDate),
            value: date,
            chip: "",
            alert: "",
        },
        MailFact {
            label: ctx.lang.text(Msg::MailViewFactAccount),
            value: folder_line,
            chip: &item.account_label,
            alert: "",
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
    let when = stamp_dated_of(Some(at), ctx.now, ctx.lang);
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
        let word = format!("{}:", state_label(HermesFileState::Inquiry, ctx.lang));
        return Some(mail_state_band(
            MailStateBand {
                state: HermesFileState::Inquiry,
                word: &word,
                rest: ctx.lang.text(Msg::MailViewReadWaitingRest),
                detail,
                link: Some(activity_link(ctx)),
                action: Some(kit::tooltip(
                    kit::button(
                        ctx.lang.text(Msg::MailViewReadSuggestRule),
                        Some(Message::SuggestRule),
                        Tone::Secondary,
                        ctx.palette,
                    ),
                    ctx.lang.text(Msg::MailViewSuggestRuleHint),
                    iced::widget::tooltip::Position::Bottom,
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

fn attachment<'a>(
    item: &'a AttachmentItem,
    under_cursor: bool,
    mail_waits: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let open = item.filed_as.clone().map(Message::ShowFile);
    let cursor_ink = under_cursor.then_some(palette.cursor_text);
    let dim_ink = cursor_ink.unwrap_or(palette.dim_text);
    let plain_ink = cursor_ink.unwrap_or(palette.text);
    let link_ink = cursor_ink.unwrap_or(palette.accent);
    let body_text = |content: String, ink: iced::Color| -> Element<'a, Message> {
        text(content)
            .size(font_size::BODY)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .into()
    };
    let listed = file_row(
        &entry_of(item),
        Selection {
            cursor: under_cursor,
            ..Selection::default()
        },
        true,
        palette,
        move |click| match (click, open.clone()) {
            (RowClick::Open, Some(message)) => message,
            _ => Message::Noop,
        },
        iced::widget::Row::new(),
        RowExtras {
            columns: ColumnLayout {
                columns: &ATTACHMENT_COLUMNS,
                widths: &[],
                dragged: None,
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
            after.push(state_glyph_inked(
                HermesFileState::Filed,
                palette,
                0.0,
                cursor_ink,
            ));
            after.push(state_word(HermesFileState::Filed, "", ctx, cursor_ink));
            after.push(body_text(format!("\u{2192} {name}"), plain_ink));
            after.push(body_text(
                fill(
                    ctx.lang,
                    Msg::MailViewReadAttachmentIn,
                    &[("{folder}", &folder)],
                ),
                dim_ink,
            ));
            after.push(body_text("\u{b7}".to_owned(), dim_ink));
            let link_label: Element<'a, Message> =
                rich_text([
                    span::<(), _>(ctx.lang.text(Msg::MailViewShowFile).to_owned())
                        .color(link_ink)
                        .underline(true),
                ])
                .size(font_size::BODY)
                .wrapping(iced::widget::text::Wrapping::None)
                .into();
            after.push(
                button(link_label)
                    .padding(0)
                    .on_press(Message::ShowFile(path.clone()))
                    .style(theme::named_link_button(palette))
                    .into(),
            );
        }
        (Some(state @ HermesFileState::Inquiry), _) => {
            after.push(state_glyph(state, palette, 0.0));
            // The head already says it for the mail; only an attachment that differs says more.
            if !mail_waits {
                after.push(body_text(state_label(state, ctx.lang).to_owned(), dim_ink));
            }
        }
        _ => {}
    }
    let mut block = Column::new().push(mail_attachment_line(MailAttachmentLine {
        file_width: ATTACHMENT_FILE_WIDTH,
        file: listed,
        size: size_compact(item.size, ctx.lang),
        dim_ink,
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
    if under_cursor {
        let cursor = palette.cursor;
        return container(block)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(cursor)),
                ..container::Style::default()
            })
            .into();
    }
    block.into()
}

/// The state word in its colour, with what follows it in the same colour.
fn state_word<'a>(
    state: HermesFileState,
    note: &str,
    ctx: ViewCtx<'a>,
    on_cursor: Option<iced::Color>,
) -> Element<'a, Message> {
    let label = state_label(state, ctx.lang);
    let shown = if note.is_empty() {
        label.to_owned()
    } else {
        format!("{label}: {note}")
    };
    text(shown)
        .size(font_size::BODY)
        .font(APP_FONT_BOLD)
        .color(on_cursor.unwrap_or_else(|| theme::hermes_state_color(ctx.palette, state)))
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
        for (index, listed) in loaded.attachments.iter().enumerate() {
            let mail_waits = loaded.filing.as_ref().is_some_and(|filing| filing.waiting);
            page = page.push(attachment(listed, index == 0, mail_waits, ctx));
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
