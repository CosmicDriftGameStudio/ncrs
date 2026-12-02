//! The Hermes pane at the right of every Platz screen: the question, what Hermes found or did,
//! and the field to ask more. It replaces a detail pane: a row's details open with Enter.

use iced::widget::{column, row, Space};
use iced::{alignment, Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::{Group, Skip};
use ncrs_ui_kit::format::{clock_minutes, size_compact_gb};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::space_hermes_pane::{space_hermes_pane, space_pane_text, SpaceHermesPane};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::{DecideTarget, Message};
use crate::shortcuts::Shortcut;
use crate::state::{ResultState, State};
use crate::texts::{fill_size, percent_of, row_name, skip_text};

/// How many of the folders left to decide the card lists.
const LISTED_ROWS: usize = 3;

fn measured_paragraph<'a>(state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let text = fill_template(
        ctx.lang.text(Msg::SpacePaneMeasured),
        &[
            (
                "{safe}",
                &size_compact_gb(state.group_bytes(Group::Safe), ctx.lang),
            ),
            (
                "{decide}",
                &size_compact_gb(state.group_bytes(Group::Decide), ctx.lang),
            ),
        ],
    );
    space_pane_text(&text, ctx.palette)
}

fn measuring_paragraph<'a>(bytes: u64, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    space_pane_text(
        &fill_size(Msg::SpacePaneMeasuring, bytes, ctx.lang),
        ctx.palette,
    )
}

fn result_paragraphs<'a>(
    state: &State,
    done: &ResultState,
    ctx: ViewCtx<'a>,
) -> Vec<Element<'a, Message>> {
    let palette = ctx.palette;
    let volume = state.volume_now();
    let free_now = volume
        .map(|now| now.available)
        .or(done.free_after)
        .unwrap_or(0);
    let total = volume.map_or(0, |now| now.total);
    let mut paragraphs = vec![space_pane_text(
        &fill_template(
            ctx.lang.text(Msg::SpacePaneResultFreed),
            &[
                ("{freed}", &size_compact_gb(done.freed(), ctx.lang)),
                ("{free}", &size_compact_gb(free_now, ctx.lang)),
                (
                    "{percent}",
                    &percent_of(total.saturating_sub(free_now), total).to_string(),
                ),
            ],
        ),
        palette,
    )];
    for logged in done
        .log
        .rows
        .iter()
        .filter(|logged| logged.outcome.is_err())
    {
        if let Err(skip) = &logged.outcome {
            let name = logged.path.file_name().map_or_else(
                || logged.path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let words = match skip {
                Skip::ToolRunning(holder) => fill_template(
                    ctx.lang.text(Msg::SpacePaneSkippedTool),
                    &[("{name}", &name), ("{tool}", &holder.name)],
                ),
                _ => fill_template(
                    ctx.lang.text(Msg::SpacePaneSkipped),
                    &[("{name}", &name), ("{why}", &skip_text(skip, ctx.lang))],
                ),
            };
            paragraphs.push(space_pane_text(&words, palette));
        }
    }
    paragraphs
}

/// What is left for the user to decide: one line each with its size, and a button for the first.
fn untouched<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let palette = ctx.palette;
    let rows: Vec<_> = state
        .group_rows(Group::Decide)
        .filter(|decide| decide.can_trash())
        .collect();
    if rows.is_empty() {
        return Vec::new();
    }
    let mut parts: Vec<Element<'a, Message>> = vec![space_pane_text(
        ctx.lang.text(Msg::SpacePaneUntouched),
        palette,
    )];
    let lines = column(rows.iter().take(LISTED_ROWS).map(|decide| {
        row![
            page_line(row_name(decide, ctx.lang), font_size::SMALL, palette.text),
            Space::new().width(Length::Fill),
            page_line(
                size_compact_gb(decide.bytes, ctx.lang),
                font_size::SMALL,
                theme::space::decide()
            ),
        ]
        .align_y(alignment::Vertical::Center)
        .into()
    }))
    .spacing(spacing::XS);
    parts.push(lines.into());
    for target in state.offered_targets() {
        let shortcut = match target {
            DecideTarget::Downloads => Shortcut::ShowDownloads,
            DecideTarget::SessionLogs => Shortcut::ShowSessionLogs,
        };
        parts.push(kit::key_button(
            ctx.lang.text(shortcut.command_label()),
            &ctx.keys.label(shortcut),
            Some(shortcut.message()),
            Tone::Secondary,
            palette,
        ));
    }
    parts
}

/// The purple name over Hermes' answer, as on the boards.
fn hermes_label<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    iced::widget::text(ctx.lang.text(Msg::SpacePaneTitle).to_uppercase())
        .size(font_size::SMALL)
        .font(ncrs_ui_kit::APP_FONT_BOLD)
        .color(theme::git::purple(ctx.palette))
        .into()
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let time = state
        .scan()
        .map(|scan| clock_minutes(Some(scan.measured_at)))
        .unwrap_or_default();
    let running = state
        .measuring()
        .filter(|_| state.result().is_none())
        .map(|counting| counting.bytes);
    let stamp = if let Some(bytes) = running {
        fill_size(Msg::SpaceMeasuring, bytes, ctx.lang)
    } else {
        let stamp_message = if state.result().is_some() {
            Msg::SpacePaneStampResult
        } else {
            Msg::SpacePaneStamp
        };
        fill_template(ctx.lang.text(stamp_message), &[("{time}", &time)])
    };
    let mut answer: Vec<Element<'a, Message>> = vec![hermes_label(ctx)];
    match state.result() {
        Some(done) => answer.extend(result_paragraphs(state, done, ctx)),
        None => answer.push(match running {
            Some(bytes) => measuring_paragraph(bytes, ctx),
            None => measured_paragraph(state, ctx),
        }),
    }
    if state.result().is_some() {
        answer.extend(untouched(state, ctx));
    }
    space_hermes_pane(
        SpaceHermesPane {
            title: ctx.lang.text(Msg::SpacePaneTitle),
            task: ctx.lang.text(Msg::SpacePaneTask),
            question: ctx.lang.text(Msg::SpacePaneQuestion),
            stamp,
            answer,
        },
        ctx.palette,
    )
}
