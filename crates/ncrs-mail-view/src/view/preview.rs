//! One mail: its head with the attachments, the boxes for what went wrong, and the text. The
//! same page is the preview in the other panel and the mail read big.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::widget::{column, container, row, text, Column, Row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_core::{Column as FileColumn, DateFormat, EntryDetails, FileEntry, Selection, SizeFormat};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{file_row, state_glyph, RowClick, RowExtras, SizeProgress};
use ncrs_ui_kit::format::size_compact;
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::hermes_state_line::{hermes_state_line, HermesStateLine, StateWord};
use ncrs_ui_kit::kit::{self, Icon, Tone};
use ncrs_ui_kit::mail_kit::{
    mail_header, mail_images_pill, mail_list_head, mail_state_box, MailFact, MailHeader,
    MailListHead, MailStateBox,
};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::{page_paragraph, page_source};
use ncrs_ui_kit::theme::{self, font_size, size, spacing};
use ncrs_ui_kit::{APP_FONT, APP_FONT_BOLD};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::source::{AttachmentItem, AttachmentProblem, MailBody};
use crate::state::{Pane, State};
use crate::texts::fill;

use crate::update::PREVIEW_ID;

/// No date and no Hermes column: the size follows the name, and the state follows the size.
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

fn attachment<'a>(
    item: &'a AttachmentItem,
    target: &'a str,
    on_cursor: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let open = item.filed_as.clone().map(Message::ShowFile);
    let listed = file_row(
        &entry_of(item),
        Selection {
            cursor: on_cursor,
            ..Selection::default()
        },
        true,
        palette,
        move |click| match (click, open.clone()) {
            (RowClick::Open, Some(message)) => message,
            _ => Message::Noop,
        },
        Row::new(),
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
    let state_icon: Element<'a, Message> = item.filed_state.map_or_else(
        || Space::new().width(size::ICON).into(),
        |state| state_glyph(state, palette, 0.0),
    );
    let mut block = Column::new().push(
        row![
            container(listed).width(Length::Fill),
            kit::dim(size_compact(item.size, ctx.lang), palette),
            state_icon,
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
    );
    let word = state_label(HermesFileState::Filed, ctx.lang);
    let has_target = !target.is_empty() || item.filed_as.is_some();
    let target_words: Element<'a, Message> = if let Some(rest) = target.strip_prefix(word) {
        hermes_state_line(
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
        )
    } else if target.is_empty() {
        Space::new().into()
    } else {
        kit::dim(target, palette)
    };
    let mut target_line = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .push(container(target_words).width(Length::Fill).clip(true));
    if let Some(path) = &item.filed_as {
        target_line = target_line.push(kit::text_link(
            ctx.lang.text(Msg::MailViewShowFile),
            Message::ShowFile(path.clone()),
            palette,
        ));
    }
    if has_target {
        block =
            block.push(container(target_line).padding(
                Padding::from([spacing::XS, spacing::M]).left(size::ICON + 2.0 * spacing::M),
            ));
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
    row![button(Shortcut::Reply), button(Shortcut::ReplyAll),]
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

/// What Hermes did with the mail: when and how it was filed, by which rule, where the mail went
/// and what it recognised.
fn state_box<'a>(state: &'a State, has_rule: bool, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let rest = format!(" {}", state.shown.state_line);
    mail_state_box(
        MailStateBox {
            state: HermesFileState::Filed,
            word: state_label(HermesFileState::Filed, ctx.lang),
            rest: &rest,
            link: has_rule.then(|| {
                kit::text_link(
                    ctx.lang.text(Msg::MailViewShowRule),
                    Message::ShowRule,
                    palette,
                )
            }),
            moved: state.shown.moved_line.as_str(),
            recognized: state.shown.recognized_line.as_str(),
            rule_when: state.shown.rule_when.as_str(),
        },
        palette,
    )
}

/// The icon and the state word of a mail that waits for the user, then what is missing.
fn waiting_headline<'a>(rest: &str, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let title = ctx.lang.text(Msg::MailViewWaitingTitle);
    let word = if rest.is_empty() {
        title.to_owned()
    } else {
        format!("{title}:")
    };
    let line = |content: String, ink: iced::Color, font: iced::Font| -> Element<'a, Message> {
        text(content)
            .size(font_size::BODY)
            .font(font)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .into()
    };
    let mut headline = row![
        state_glyph(HermesFileState::Inquiry, palette, 0.0),
        line(
            word,
            theme::hermes_state_color(palette, HermesFileState::Inquiry),
            APP_FONT_BOLD,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if !rest.is_empty() {
        headline = headline.push(line(rest.to_owned(), palette.text, APP_FONT));
    }
    headline.into()
}

/// The waiting box while the account cannot be reached: no way out to offer, only what is still there.
fn waiting_box_offline<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let attachments = match state.body() {
        Some(loaded) if !loaded.attachments.is_empty() => state.shown.attachments_title.clone(),
        _ => ctx
            .lang
            .text(Msg::MailViewWaitingOfflineNoAttachments)
            .to_owned(),
    };
    let note = crate::texts::fill(
        ctx.lang,
        Msg::MailViewWaitingOffline,
        &[("{attachments}", &attachments)],
    );
    container(
        column![
            waiting_headline(ctx.lang.text(Msg::MailViewReadWaitingRest), ctx),
            kit::dim(note, palette),
        ]
        .spacing(spacing::XS),
    )
    .padding(spacing::M)
    .width(Length::Fill)
    .style(theme::outlined_in(palette.dim_text))
    .into()
}

fn waiting_box<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    if state.trouble_of_current_mail().is_some() {
        return waiting_box_offline(state, ctx);
    }
    let content = column![
        waiting_headline("", ctx),
        kit::dim(ctx.lang.text(Msg::MailViewWaitingBody), palette),
        row![
            kit::button(
                ctx.lang.text(Msg::MailViewFileMail),
                Some(Message::File),
                Tone::Primary,
                palette,
            ),
            kit::tooltip(
                kit::button(
                    ctx.lang.text(Msg::MailViewSuggestRule),
                    Some(Message::SuggestRule),
                    Tone::Secondary,
                    palette,
                ),
                ctx.lang.text(Msg::MailViewSuggestRuleHint),
                iced::widget::tooltip::Position::Bottom,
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
    let (way_out_label, way_out) = if words.needs_account {
        (Msg::MailViewComposeOpenAccounts, Message::OpenAccounts)
    } else {
        (Msg::MailViewComposeSendAgain, Message::OutboxResend)
    };
    let strip_offers_accounts = words.needs_account && !words.account_ready;
    let mut head_parts = row![
        kit::icon(Icon::TriangleAlert, palette.error),
        container(kit::error_line(words.headline, palette)).width(Length::Fill),
    ];
    if !strip_offers_accounts {
        head_parts = head_parts.push(kit::small_button(
            ctx.lang.text(way_out_label),
            Some(way_out),
            Tone::Secondary,
            palette,
        ));
    }
    let head = head_parts
        .push(kit::small_button(
            ctx.lang.text(Msg::MailViewOutboxOpenDraft),
            Some(Message::OutboxOpenDraft),
            Tone::Secondary,
            palette,
        ))
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    let links = kit::dim(words.reply_line, palette);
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

/// The one-line pill over the text of the preview.
fn images_line<'a>(body: &MailBody, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let always = crate::texts::fill(
        ctx.lang,
        Msg::MailViewImagesAlways,
        &[("{sender}", &super::body::sender_name(&body.from))],
    );
    let blocked = crate::texts::fill(
        ctx.lang,
        Msg::MailViewReadImagesBlocked,
        &[("{count}", &body.remote_images.to_string())],
    );
    mail_images_pill(
        &blocked,
        (
            ctx.lang.text(Msg::MailViewImagesOnce),
            Message::LoadImagesOnce,
        ),
        (&always, Message::LoadImagesAlways),
        ctx.palette,
    )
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
        alert: "",
    }];
    if let Some(loaded) = body {
        facts.push(MailFact {
            label: ctx.lang.text(Msg::MailViewFactTo),
            value: &loaded.to,
            chip: "",
            alert: "",
        });
    }
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactDate),
        value: &state.shown.date,
        chip: "",
        alert: "",
    });
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactAccount),
        value: if state.shown.account_trouble.is_empty() {
            &state.shown.account_line
        } else {
            &state.shown.account_trouble
        },
        chip: if big { "" } else { &item.account_label },
        alert: &state.shown.account_alert,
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
                attachment(
                    listed,
                    target,
                    state.focus() == Pane::Preview && place == state.attachment_cursor(),
                    ctx,
                )
            })
            .collect()
    });
    let mut page = Column::new();
    if !big {
        page = page.push(mail_list_head(
            MailListHead {
                title: &item.subject,
                counts: &state.shown.head_place,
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
                state: body
                    .and_then(|loaded| loaded.filing.as_ref())
                    .filter(|filing| filing.filed_at.is_some())
                    .map(|filing| state_box(state, filing.rule.is_some(), ctx)),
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
        if filing.waiting {
            text_block = text_block.push(waiting_box(state, ctx));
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
            if !big && images_blocked(state, loaded) {
                text_block = text_block.push(images_line(loaded, ctx));
            }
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
            text_block =
                text_block.push(kit::dim(ctx.lang.text(Msg::MailViewLoadingMail), palette));
        }
    }
    page = page.push(text_block);
    let id = if big {
        crate::update::READ_ID
    } else {
        PREVIEW_ID
    };
    let scrolled = page_scroll_padded(id, page.into(), Padding::ZERO);
    if big {
        return scrolled;
    }
    column![
        container(scrolled).height(Length::Fill),
        container(kit::dim(ctx.lang.text(Msg::MailViewPreviewHint), palette))
            .padding(Padding::from([spacing::M, spacing::L])),
    ]
    .into()
}
