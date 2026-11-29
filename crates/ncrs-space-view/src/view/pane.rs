//! The Hermes pane at the right of every Platz screen: the question, what Hermes found or did,
//! and the field to ask more. It replaces a detail pane: a row's details open with Enter.

use iced::widget::{column, row, Space};
use iced::{alignment, Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::{Group, Skip};
use ncrs_ui_kit::format::{clock_minutes, size_compact};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::space_hermes_pane::{space_hermes_pane, space_pane_text, SpaceHermesPane};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::{ResultState, State};
use crate::texts::{percent_of, row_name, skip_text};

/// The decide rows Hermes offers a button for after a run.
const OFFERED_ROWS: usize = 2;
/// How many of them the card lists.
const LISTED_ROWS: usize = 3;

fn measured_paragraph<'a>(state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let text = fill_template(
        ctx.lang.text(Msg::SpacePaneMeasured),
        &[
            (
                "{safe}",
                &size_compact(state.group_bytes(Group::Safe), ctx.lang),
            ),
            (
                "{decide}",
                &size_compact(state.group_bytes(Group::Decide), ctx.lang),
            ),
        ],
    );
    space_pane_text(&text, ctx.palette)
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
                ("{freed}", &size_compact(done.freed(), ctx.lang)),
                ("{free}", &size_compact(free_now, ctx.lang)),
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
                size_compact(decide.bytes, ctx.lang),
                font_size::SMALL,
                theme::space::decide()
            ),
        ]
        .align_y(alignment::Vertical::Center)
        .into()
    }))
    .spacing(spacing::XS);
    parts.push(lines.into());
    for decide in rows.iter().take(OFFERED_ROWS) {
        let label = fill_template(
            ctx.lang.text(Msg::SpacePaneShowRow),
            &[("{name}", &row_name(decide, ctx.lang))],
        );
        parts.push(kit::button(
            &label,
            Some(Message::RowOpened(decide.path.clone())),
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
    let stamp_message = if state.result().is_some() {
        Msg::SpacePaneStampResult
    } else {
        Msg::SpacePaneStamp
    };
    let stamp = fill_template(ctx.lang.text(stamp_message), &[("{time}", &time)]);
    let mut answer: Vec<Element<'a, Message>> = vec![hermes_label(ctx)];
    match state.result() {
        Some(done) => answer.extend(result_paragraphs(state, done, ctx)),
        None => answer.push(measured_paragraph(state, ctx)),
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
            field_hint: ctx.lang.text(Msg::SpacePaneField),
            on_field: Message::AskHermes,
        },
        ctx.palette,
    )
}
