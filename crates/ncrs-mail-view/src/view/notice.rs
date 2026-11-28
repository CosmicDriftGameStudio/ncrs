//! The boxes over the mail list: an account in trouble, a folder that is read for the first time.

use iced::widget::{column, container, row};
use iced::{Element, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::day_in;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::bold_line;
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{fill, folder_label, reads_everything, since_phrase, trouble_title};

pub fn trouble<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let palette = ctx.palette;
    let (_, account_state) = state.trouble()?;
    let content = column![
        kit::error_line(trouble_title(&account_state, ctx.lang), palette),
        kit::dim(ctx.lang.text(Msg::MailViewTroubleNote), palette),
        row![
            kit::button(
                ctx.lang.text(Msg::MailViewOpenAccounts),
                Some(Message::OpenAccounts),
                Tone::Primary,
                palette,
            ),
            kit::button(
                ctx.lang.text(Msg::MailViewRetry),
                Some(Message::Retry),
                Tone::Secondary,
                palette,
            ),
        ]
        .spacing(spacing::M),
    ]
    .spacing(spacing::M);
    Some(framed(content.into(), palette.error))
}

pub fn syncing<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let palette = ctx.palette;
    let progress = state.sync()?;
    let since = since_phrase(ctx.since, ctx.lang);
    let older = if reads_everything(ctx.since) {
        ctx.lang.text(Msg::MailViewSyncOlderAll).to_owned()
    } else {
        fill(
            ctx.lang,
            Msg::MailViewSyncOlder,
            &[("{since}", &day_in(Some(ctx.since), ctx.lang))],
        )
    };
    let fraction = if progress.of == 0 {
        0.0
    } else {
        progress.done as f32 / progress.of as f32
    };
    let content = column![
        bold_line(
            fill(
                ctx.lang,
                Msg::MailViewSyncTitle,
                &[
                    (
                        "{folder}",
                        folder_label(state.mailboxes(), &progress.account, &progress.folder),
                    ),
                    ("{since}", &since),
                ],
            ),
            font_size::BODY,
            palette.text,
        ),
        kit::progress_bar(fraction, palette),
        kit::dim(
            fill(
                ctx.lang,
                Msg::MailViewSyncCounts,
                &[
                    ("{done}", &progress.done.to_string()),
                    ("{of}", &progress.of.to_string()),
                ],
            ),
            palette,
        ),
        kit::dim(older, palette),
    ]
    .spacing(spacing::M);
    Some(framed(content.into(), palette.border_inactive))
}

fn framed<'a>(content: Element<'a, Message>, outline: iced::Color) -> Element<'a, Message> {
    container(
        container(content)
            .padding(spacing::L)
            .width(Length::Fill)
            .style(theme::outlined_in(outline)),
    )
    .padding([0.0, spacing::L])
    .width(Length::Fill)
    .into()
}

/// Shown in place of the list and of the form while the index does not exist.
pub fn no_index<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    if !state.no_index {
        return None;
    }
    let palette = ctx.palette;
    let content = column![
        bold_line(
            ctx.lang.text(Msg::MailViewNoIndexTitle),
            font_size::BODY,
            palette.text,
        ),
        kit::dim(ctx.lang.text(Msg::MailViewNoIndexDetail), palette),
        kit::button(
            ctx.lang.text(Msg::MailViewNoIndexStart),
            Some(Message::StartHermes),
            Tone::Primary,
            palette,
        ),
    ]
    .spacing(spacing::M);
    Some(framed(content.into(), palette.border_inactive))
}
