//! One mail in the other panel: its head with the attachments, the boxes for what went wrong,
//! and the text.

use iced::widget::{column, container, row, text, Column, Row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::Msg;
use ncrs_ui_kit::file_row::state_glyph;
use ncrs_ui_kit::format::size_compact;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::hermes_state_line::{hermes_state_line, HermesStateLine, StateWord};
use ncrs_ui_kit::kit::{self, Icon, Tone};
use ncrs_ui_kit::mail_kit::{
    mail_header, mail_list_head, mail_state_box, MailFact, MailHeader, MailListHead, MailStateBox,
};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::theme::{self, font_size, size, spacing};
use ncrs_ui_kit::{APP_FONT, APP_FONT_BOLD};

use super::mail_parts::{attachment_row, encrypted_line, images_pill, plain_fact, words};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::source::AttachmentItem;
use crate::state::{Pane, State};
use crate::texts::fill;
use crate::update::PREVIEW_ID;

fn attachment<'a>(
    item: &'a AttachmentItem,
    target: &'a str,
    on_cursor: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let state_icon: Element<'a, Message> = item.filed_state.map_or_else(
        || Space::new().width(size::ICON).into(),
        |state| state_glyph(state, palette, 0.0),
    );
    let mut block = Column::new().push(
        row![
            container(attachment_row(item, on_cursor, ctx)).width(Length::Fill),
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
    if let Some(line) = encrypted_line(item, ctx) {
        block = block.push(boxed(line, palette.error));
    }
    block.into()
}

/// A box over the text: what is wrong with the mail, or what it waits for.
fn boxed<'a>(content: impl Into<Element<'a, Message>>, ink: iced::Color) -> Element<'a, Message> {
    container(content)
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(ink))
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
    boxed(content, palette.dim_text)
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
    let note = fill(
        ctx.lang,
        Msg::MailViewWaitingOffline,
        &[("{attachments}", &attachments)],
    );
    boxed(
        column![
            waiting_headline(ctx.lang.text(Msg::MailViewReadWaitingRest), ctx),
            kit::dim(note, palette),
        ]
        .spacing(spacing::XS),
        palette.dim_text,
    )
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
    boxed(content, palette.dim_text)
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
    boxed(column![head, links].spacing(spacing::XS), palette.error)
}

pub fn page<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(item) = state.current() else {
        return container(kit::dim(ctx.lang.text(Msg::MailViewPreviewEmpty), palette))
            .padding(spacing::PANE_INSET)
            .into();
    };
    let body = state.body();
    let mut facts = vec![plain_fact(
        Msg::MailViewFactFrom,
        body.map_or(item.sender.as_str(), |loaded| loaded.from.as_str()),
        ctx,
    )];
    if let Some(loaded) = body {
        facts.push(plain_fact(Msg::MailViewFactTo, &loaded.to, ctx));
    }
    facts.push(plain_fact(Msg::MailViewFactDate, &state.shown.date, ctx));
    facts.push(MailFact {
        label: ctx.lang.text(Msg::MailViewFactAccount),
        value: if state.shown.account_trouble.is_empty() {
            &state.shown.account_line
        } else {
            &state.shown.account_trouble
        },
        chip: &item.account_label,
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
    let head = mail_list_head(
        MailListHead {
            title: &item.subject,
            counts: &state.shown.head_place,
            loading: "",
            right: ctx.lang.text(Msg::MailViewPreviewViewLabel),
            active: state.focus() == Pane::Preview,
        },
        palette,
    );
    let header = column![mail_header(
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
    )];
    let mut text_block = Column::new()
        .spacing(spacing::HEAD_GAP)
        .padding(spacing::PANE_INSET);
    let waiting = body
        .and_then(|loaded| loaded.filing.as_ref())
        .is_some_and(|filing| filing.waiting);
    if waiting {
        text_block = text_block.push(waiting_box(state, ctx));
    }
    if let Some(answer) = crate::outbox_words(state, ctx.lang) {
        text_block = text_block.push(outbox_box(answer, ctx));
    }
    if item.gone_since.is_some() {
        text_block = text_block.push(gone_box(state, ctx));
    }
    let text_hidden = item.gone_since.is_some() && !state.stored_shown;
    match body {
        Some(loaded) if !text_hidden => {
            text_block = text_block
                .push(images_pill(state, loaded, ctx))
                .push(words(loaded, ctx));
        }
        Some(_) => {}
        None => {
            text_block =
                text_block.push(kit::dim(ctx.lang.text(Msg::MailViewLoadingMail), palette));
        }
    }
    let scrolled = page_scroll_padded(
        PREVIEW_ID,
        column![head, header, text_block].into(),
        Padding::ZERO,
    );
    // Beside a list that has the keys these would contradict the ones in the bar.
    let keys = (state.focus() == Pane::Preview).then(|| {
        container(kit::dim(ctx.lang.text(Msg::MailViewPreviewHint), palette))
            .padding(Padding::from([spacing::HEAD_GAP, spacing::PANE_INSET]))
    });
    column![container(scrolled).height(Length::Fill), keys].into()
}
