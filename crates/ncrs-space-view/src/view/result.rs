//! The banner over the list after a run: what it freed, what it deleted and skipped, how
//! long it took, and the way on.

use iced::widget::{container, row, Space};
use iced::{alignment, Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::Group;
use ncrs_ui_kit::banded_head::banded_head;
use ncrs_ui_kit::format::{ellipsize_middle, shown_path, size_compact_gb};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::{page_heading, page_line};
use ncrs_ui_kit::summary_head::{summary_head, SummaryHead, SummaryProgress};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::confirm::ConfirmKind;
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::shortcuts::Shortcut;
use crate::state::{ResultState, Running, State};
use crate::texts::{fill_count, fill_size, measure_step_text, time_left, took_text};

fn title(done: &ResultState, ctx: ViewCtx<'_>) -> &'static str {
    ctx.lang.text(match done.kind {
        ConfirmKind::Safe if done.all_safe_gone => Msg::SpaceResultTitleSafe,
        ConfirmKind::Worktrees => Msg::SpaceResultTitleWorktrees,
        ConfirmKind::Safe | ConfirmKind::One => Msg::SpaceResultTitleOne,
    })
}

/// The width of the folder that is measured now, in the line under the bar.
const CURRENT_FOLDER_CHARS: usize = 60;

/// What the list says before any delete: how much the ticked rows free, what is measured, and,
/// while the measure runs, how far it is and on which folder. One button deletes what is ticked.
pub fn summary<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let idle = state.running().is_none();
    let measured: u64 = state
        .rows()
        .iter()
        .fold(0, |sum: u64, row| sum.saturating_add(row.bytes));
    let (status, progress) = match (state.failure(), state.measuring(), state.scan()) {
        (Some(failure), _, _) => (failure.to_owned(), None),
        (None, Some(measuring), _) => {
            let counted = &measuring.progress;
            let left = time_left(measuring.started, ctx.now, counted.done, counted.total);
            let current = counted.current.as_ref().map(|current| {
                ellipsize_middle(&shown_path(current, ctx.home), CURRENT_FOLDER_CHARS)
            });
            let detail = if counted.total == 0 {
                String::new()
            } else {
                measure_step_text(
                    counted.done,
                    counted.total,
                    left,
                    current.as_deref(),
                    ctx.lang,
                )
            };
            (
                fill_size(Msg::SpaceSummaryMeasuring, counted.bytes, ctx.lang),
                Some(SummaryProgress {
                    fraction: counted.done as f32 / counted.total.max(1) as f32,
                    detail,
                }),
            )
        }
        (None, None, Some(scan)) => (
            fill_template(
                ctx.lang.text(Msg::SpaceSummaryMeasured),
                &[
                    ("{size}", &size_compact_gb(measured, ctx.lang)),
                    ("{took}", &took_text(scan.took, ctx.lang)),
                ],
            ),
            None,
        ),
        (None, None, None) => (String::new(), None),
    };
    summary_head(
        SummaryHead {
            figure: fill_size(Msg::SpaceSummaryFigure, state.chosen_bytes(), ctx.lang),
            figure_ink: palette.success,
            status,
            progress,
            action: kit::key_button(
                ctx.lang.text(Msg::SpaceDeleteChosen),
                &ctx.keys.label(Shortcut::DeleteSafe),
                (idle && state.chosen_count() > 0).then_some(Message::Ui(Ui::DeleteSafe)),
                Tone::Primary,
                palette,
            ),
        },
        palette,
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
    let idle = state.running().is_none();
    if skipped > 0 {
        line = line.push(kit::key_button(
            ctx.lang.text(Msg::SpaceRetrySkipped),
            &ctx.keys.label(Shortcut::Retry),
            idle.then_some(Message::Ui(Ui::Retry)),
            Tone::Secondary,
            palette,
        ));
    }
    let others = state
        .chosen_count()
        .saturating_sub(state.ticked_count(Group::Worktrees));
    if others > 0 {
        let bytes = state
            .chosen_bytes()
            .saturating_sub(state.ticked_bytes(Group::Worktrees));
        line = line.push(kit::key_button(
            &fill_size(Msg::SpaceConfirmButton, bytes, ctx.lang),
            &ctx.keys.label(Shortcut::DeleteSafe),
            idle.then_some(Message::Ui(Ui::DeleteSafe)),
            Tone::Primary,
            palette,
        ));
    }
    if !ctx.store_build && state.ticked_count(Group::Worktrees) > 0 {
        line = line.push(kit::key_button(
            &fill_size(
                Msg::SpaceRemoveWorktreesAlso,
                state.ticked_bytes(Group::Worktrees),
                ctx.lang,
            ),
            &ctx.keys.label(Shortcut::RemoveWorktrees),
            idle.then_some(Message::Ui(Ui::RemoveWorktrees)),
            Tone::Primary,
            palette,
        ));
    }
    line = line.push(kit::key_button(
        ctx.lang.text(Msg::SpaceCloseResult),
        ctx.lang.text(Msg::SpaceKeyNameEscape),
        Some(Message::Ui(Ui::CloseResult)),
        Tone::Secondary,
        palette,
    ));
    // banded_head insets by a pane's margin; the banner starts on the page edge.
    banded_head(
        container(line).padding([0.0, spacing::PAGE_INSET - spacing::XL]),
        palette,
    )
}

/// The banner while the delete runs: what it has freed so far and how many folders are done.
/// The list under it shows what became of each folder, live.
pub fn running_banner<'a>(running: &'a Running, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let figure = |text: String, ink| page_line(text, font_size::BODY, ink);
    let line = row![
        page_heading(ctx.lang.text(Msg::SpaceRunTitle), palette),
        figure(
            fill_size(Msg::SpaceRunFreed, running.freed(), ctx.lang),
            palette.success
        ),
        figure(
            fill_template(
                ctx.lang.text(Msg::SpaceRunCount),
                &[
                    ("{done}", &running.done.to_string()),
                    ("{total}", &running.total.to_string()),
                ],
            ),
            palette.text
        ),
        Space::new().width(Length::Fill),
        kit::key_button(
            ctx.lang.text(Msg::SpaceRunStop),
            ctx.lang.text(Msg::SpaceKeyNameEscape),
            Some(Message::Ui(Ui::StopRun)),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::XXL)
    .align_y(alignment::Vertical::Center);
    // banded_head insets by a pane's margin; the banner starts on the page edge.
    banded_head(
        container(line).padding([0.0, spacing::PAGE_INSET - spacing::XL]),
        palette,
    )
}
