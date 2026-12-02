//! The banner over the list after a run: what it freed, what it deleted and skipped, how
//! long it took, and the way on.

use iced::widget::{row, Space};
use iced::{alignment, Element, Length};
use ncrs_i18n::Msg;
use ncrs_space::Group;
use ncrs_ui_kit::banded_head::banded_head;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::{page_heading, page_line};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::confirm::ConfirmKind;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::state::{ResultState, State};
use crate::texts::{fill_count, fill_size, took_text};

fn title(done: &ResultState, ctx: ViewCtx<'_>) -> &'static str {
    ctx.lang.text(match done.kind {
        ConfirmKind::Safe => Msg::SpaceResultTitleSafe,
        ConfirmKind::Worktrees => Msg::SpaceResultTitleWorktrees,
        ConfirmKind::One => Msg::SpaceResultTitleOne,
    })
}

/// The strip over the list while a measure runs: how much it has counted so far.
pub fn measuring_banner<'a>(bytes: u64, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    banded_head(
        page_line(
            fill_size(Msg::SpaceMeasuring, bytes, ctx.lang),
            font_size::BODY,
            ctx.palette.dim_text,
        ),
        ctx.palette,
    )
}

pub fn banner<'a>(
    state: &'a State,
    done: &'a ResultState,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let figure = |text: String, ink| page_line(text, font_size::BODY, ink);
    let skipped = done.skipped();
    let mut line = row![
        page_heading(title(done, ctx), palette),
        figure(
            fill_size(Msg::SpaceResultFreed, done.freed(), ctx.lang),
            palette.success
        ),
        figure(
            fill_count(Msg::SpaceResultDeleted, done.deleted(), ctx.lang),
            palette.text
        ),
        figure(
            fill_count(Msg::SpaceResultSkipped, skipped, ctx.lang),
            if skipped > 0 {
                theme::space::decide()
            } else {
                palette.dim_text
            },
        ),
        page_line(
            took_text(
                done.log
                    .finished
                    .duration_since(done.log.started)
                    .unwrap_or_default(),
                ctx.lang,
            ),
            font_size::BODY,
            palette.dim_text,
        ),
    ]
    .spacing(spacing::XXL)
    .align_y(alignment::Vertical::Center);
    line = line.push(Space::new().width(Length::Fill));
    let idle = !state.is_measuring() && state.running().is_none();
    if skipped > 0 {
        line = line.push(kit::key_button(
            ctx.lang.text(Msg::SpaceRetrySkipped),
            &ctx.keys.label(Shortcut::Retry),
            idle.then_some(Message::Retry),
            Tone::Secondary,
            palette,
        ));
    }
    if !ctx.store_build && state.open_ticked_count(Group::Worktrees) > 0 {
        line = line.push(kit::key_button(
            &fill_size(
                Msg::SpaceRemoveWorktreesAlso,
                state.open_ticked_bytes(Group::Worktrees),
                ctx.lang,
            ),
            &ctx.keys.label(Shortcut::RemoveWorktrees),
            idle.then_some(Message::RemoveWorktrees),
            Tone::Primary,
            palette,
        ));
    }
    line = line.push(kit::key_button(
        ctx.lang.text(Msg::SpaceCloseResult),
        ctx.lang.text(Msg::SpaceKeyNameEscape),
        Some(Message::CloseResult),
        Tone::Secondary,
        palette,
    ));
    banded_head(line, palette)
}
