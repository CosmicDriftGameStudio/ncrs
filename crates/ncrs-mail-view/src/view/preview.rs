//! One mail: its head with the attachments, the boxes for what went wrong, and the text. The
//! same page is the preview in the other panel and the mail read big.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::widget::{column, container, row, Column, Row};
use iced::{alignment, Element, Length, Padding};
use ncrs_core::tags::ShownTags;
use ncrs_core::{EntryDetails, FileEntry, Selection};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{
    file_row, HermesCell, HermesContent, RowClick, RowExtras, SizeProgress,
};
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::hermes_state_line::{hermes_state_line, HermesStateLine, StateWord};
use ncrs_ui_kit::kit::{self, Icon, Tone};
use ncrs_ui_kit::mail_kit::{mail_header, mail_list_head, MailFact, MailHeader, MailListHead};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::{page_paragraph, page_source};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::source::{AttachmentItem, AttachmentProblem, MailBody};
use crate::state::{Pane, State};
use crate::texts::fill;

use crate::update::PREVIEW_ID;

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

fn attachment<'a>(
    item: &'a AttachmentItem,
    target: &'a str,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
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
            hermes: item.filed_state.map(|state| {
                HermesCell::new(
                    HermesContent::File(state),
                    None,
                    ctx.lang,
                    palette,
                    0.0,
                    ShownTags::default(),
                    ctx.window.width / 2.0,
                )
            }),
            compare: CompareCell::default(),
            hit_scope: None,
            third_line: None,
            has_note: false,
            git: GitCell::default(),
            size_progress: SizeProgress::default(),
        },
    );
    let mut block = Column::new().push(listed);
    let word = state_label(HermesFileState::Filed, ctx.lang);
    let mut target_line = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    let has_target = !target.is_empty() || item.filed_as.is_some();
    if let Some(rest) = target.strip_prefix(word) {
        target_line = target_line.push(hermes_state_line(
            HermesStateLine {
                word: StateWord::File(HermesFileState::Filed),
                note: rest,
                detail: "",
                with_icon: false,
                word_ink: None,
                detail_ink: palette.dim_text,
                font: font_size::SMALL,
                lang: ctx.lang,
            },
            palette,
        ));
    } else if !target.is_empty() {
        target_line = target_line.push(kit::dim(target, palette));
    }
    if let Some(path) = &item.filed_as {
        target_line = target_line.push(kit::text_link(
            ctx.lang.text(Msg::MailViewShowFile),
            Message::ShowFile(path.clone()),
            palette,
        ));
    }
    if has_target {
        block = block.push(container(target_line).padding([spacing::XS, spacing::M]));
    }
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
            .padding(spacing::M)
            .width(Length::Fill)
            .style(theme::outlined_in(palette.error)),
        );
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

/// "Ansicht | Quelltext": the two ways to read the mail big.
fn source_toggle<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let tone = |active: bool| {
        if active {
            Tone::Primary
        } else {
            Tone::Secondary
        }
    };
    row![
        kit::small_button(
            ctx.lang.text(Msg::MailViewTabView),
            Some(Message::ShowSource(false)),
            tone(!state.show_source),
            ctx.palette,
        ),
        kit::small_button(
            ctx.lang.text(Msg::MailViewTabSource),
            Some(Message::ShowSource(true)),
            tone(state.show_source),
            ctx.palette,
        ),
    ]
    .spacing(spacing::XS)
    .into()
}

/// What Hermes did with the mail: when and how it was filed, by which rule, what it recognised.
fn filing_lines<'a>(state: &'a State, has_rule: bool, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut lines = Column::new().spacing(spacing::XS);
    if !state.shown.state_line.is_empty() {
        let mut line = Row::new()
            .spacing(spacing::M)
            .push(kit::dim(state.shown.state_line.as_str(), palette));
        if has_rule {
            line = line.push(kit::small_button(
                ctx.lang.text(Msg::MailViewShowRule),
                Some(Message::ShowRule),
                Tone::Secondary,
                palette,
            ));
        }
        lines = lines.push(line);
    }
    if !state.shown.recognized_line.is_empty() {
        lines = lines.push(kit::dim(state.shown.recognized_line.as_str(), palette));
    }
    lines.into()
}

/// A question about the mail's files waits for the user.
fn waiting_box<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let content = column![
        kit::warning_line(ctx.lang.text(Msg::MailViewWaitingTitle), palette),
        kit::dim(ctx.lang.text(Msg::MailViewWaitingBody), palette),
        row![
            kit::button(
                ctx.lang.text(Msg::MailViewFileMail),
                Some(Message::File),
                Tone::Primary,
                palette,
            ),
            kit::button(
                ctx.lang.text(Msg::MailViewSuggestRule),
                Some(Message::SuggestRule),
                Tone::Secondary,
                palette,
            ),
        ]
        .spacing(spacing::M),
    ]
    .spacing(spacing::XS);
    container(content)
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(palette.dim_text))
        .into()
}

/// The answer to this mail did not go out: it stays as a draft, and can be sent again.
fn outbox_box<'a>(words: crate::OutboxWords, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut links = Row::new()
        .spacing(spacing::M)
        .push(kit::dim(words.reply_line, palette));
    links = links.push(kit::text_link(
        ctx.lang.text(Msg::MailViewOutboxOpenDraft),
        Message::OutboxOpenDraft,
        palette,
    ));
    if words.needs_account {
        links = links.push(kit::text_link(
            ctx.lang.text(Msg::MailViewComposeOpenAccounts),
            Message::OpenAccounts,
            palette,
        ));
    }
    let head = row![
        kit::icon(Icon::TriangleAlert, palette.error),
        container(kit::error_line(words.headline, palette)).width(Length::Fill),
        kit::small_button(
            ctx.lang.text(Msg::MailViewComposeSendAgain),
            Some(Message::OutboxResend),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    container(column![head, links].spacing(spacing::XS))
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(palette.error))
        .into()
}

/// The mail would load remote images and neither "once" nor "always" was said.
fn images_blocked(state: &State, body: &MailBody) -> bool {
    let sender = crate::update::sender_address(&body.from);
    body.remote_images > 0
        && state.images_once != Some(body.id)
        && !state.images_always.contains(&sender)
}

fn images_box<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let always = crate::texts::fill(
        ctx.lang,
        Msg::MailViewImagesAlways,
        &[("{sender}", state.shown.images_sender.as_str())],
    );
    let content = column![
        kit::warning_line(ctx.lang.text(Msg::MailViewImagesBlocked), palette),
        row![
            kit::button(
                ctx.lang.text(Msg::MailViewImagesOnce),
                Some(Message::LoadImagesOnce),
                Tone::Secondary,
                palette,
            ),
            kit::button(
                &always,
                Some(Message::LoadImagesAlways),
                Tone::Secondary,
                palette
            ),
        ]
        .spacing(spacing::M),
    ]
    .spacing(spacing::XS);
    container(content)
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(palette.dim_text))
        .into()
}

/// Up to five mails the sender wrote before.
fn earlier_mails<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut block = Column::new().spacing(spacing::XS).push(kit::warning_line(
        state.shown.earlier_title.as_str(),
        palette,
    ));
    for line in &state.shown.earlier_lines {
        block = block.push(kit::dim(line.as_str(), palette));
    }
    block.into()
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
        chip: "",
    }];
    if let Some(loaded) = body {
        facts.push(MailFact {
            label: ctx.lang.text(Msg::MailViewFactTo),
            value: &loaded.to,
            chip: "",
        });
    }
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactDate),
        value: &state.shown.date,
        chip: "",
    });
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactAccount),
        value: &state.shown.account_line,
        chip: if big { "" } else { &item.account_label },
    });
    let attachments = body.map_or_else(Vec::new, |loaded| {
        loaded
            .attachments
            .iter()
            .enumerate()
            .map(|(place, listed)| {
                let target = state
                    .shown
                    .attachment_targets
                    .get(place)
                    .map_or("", String::as_str);
                attachment(listed, target, ctx)
            })
            .collect()
    });
    let mut page = Column::new();
    if !big {
        page = page.push(mail_list_head(
            MailListHead {
                title: &item.subject,
                counts: &state.shown.account_line,
                loading: "",
                right: ctx.lang.text(Msg::MailViewPreviewViewLabel),
                active: state.focus() == Pane::Preview,
            },
            palette,
        ));
    }
    page = page.push(column![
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
    ]);
    let mut text_block = Column::new().spacing(spacing::M).padding(spacing::L);
    if big {
        text_block = text_block
            .push(actions(ctx))
            .push(source_toggle(state, ctx));
    }
    if let Some(filing) = body.and_then(|loaded| loaded.filing.as_ref()) {
        let lines = filing_lines(state, filing.rule.is_some(), ctx);
        text_block = text_block.push(if big {
            lines
        } else {
            container(lines)
                .padding(spacing::M)
                .width(Length::Fill)
                .style(theme::outlined_in(palette.border_inactive))
                .into()
        });
        if filing.waiting {
            text_block = text_block.push(waiting_box(ctx));
        }
    }
    if let Some(words) = crate::outbox_words(state, ctx.lang) {
        text_block = text_block.push(outbox_box(words, ctx));
    }
    if item.gone_since.is_some() {
        text_block = text_block.push(gone_box(state, ctx));
    }
    let text_hidden = item.gone_since.is_some() && !state.stored_shown;
    match body {
        Some(loaded) if !text_hidden => {
            let words: Element<'a, Message> = if big && state.show_source {
                page_source(loaded.source_text.as_str(), palette)
            } else if loaded.text.trim().is_empty() {
                kit::dim(ctx.lang.text(Msg::MailViewNoText), palette)
            } else {
                page_paragraph(loaded.text.as_str(), font_size::BODY, palette.text)
            };
            text_block = text_block.push(words);
            if big && images_blocked(state, loaded) {
                text_block = text_block.push(images_box(state, ctx));
            }
            if big && !loaded.earlier.is_empty() {
                text_block = text_block.push(earlier_mails(state, ctx));
            }
        }
        Some(_) => {}
        None => {
            text_block = text_block.push(kit::dim(ctx.lang.text(Msg::MailViewLoading), palette));
        }
    }
    if !big {
        text_block = text_block.push(kit::dim(ctx.lang.text(Msg::MailViewPreviewHint), palette));
    }
    page = page.push(text_block);
    let id = if big {
        crate::update::READ_ID
    } else {
        PREVIEW_ID
    };
    page_scroll_padded(id, page.into(), Padding::ZERO)
}
