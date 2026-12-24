//! The log panel under the list of a result: this run, row by row, in the order it wrote them.

use std::time::SystemTime;

use iced::widget::{column, container, mouse_area, row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::{CatalogId, Skip};
use ncrs_ui_kit::format::{clock_seconds, shown_path, size_compact_gb};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::theme::{self, font_size, size, spacing};

use super::bar_between;
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::panes::{size_of, Split};
use crate::rows::RowKind;
use crate::state::{ResultState, State};
use crate::texts::skip_text;

const LOG_LIST_ID: &str = "space-log-list";

struct Line {
    when: Option<SystemTime>,
    path: std::path::PathBuf,
    size: u64,
    outcome: Result<u64, Skip>,
    last_used: Option<SystemTime>,
    use_checked: bool,
}

/// The rows of the run: from the log file when it could be read, else as the run reported them.
fn lines_of(done: &ResultState) -> Vec<Line> {
    match &done.log_run {
        Some(run) if !run.rows.is_empty() => run
            .rows
            .iter()
            .map(|logged| Line {
                when: Some(logged.when),
                path: logged.path.clone(),
                size: logged.size,
                outcome: logged.outcome.clone(),
                last_used: logged.last_used,
                use_checked: logged.use_checked,
            })
            .collect(),
        _ => done
            .log
            .rows
            .iter()
            .map(|logged| Line {
                when: Some(logged.at),
                path: logged.path.clone(),
                size: logged.size,
                outcome: logged.outcome.clone(),
                last_used: logged.last_used,
                use_checked: logged.use_checked,
            })
            .collect(),
    }
}

/// What the check of this folder found, in the past tense: a build folder had no build running,
/// a tool's folder had none of that tool running. `None` when the check has no short wording.
fn check_words(state: &State, line: &Line, ctx: ViewCtx<'_>) -> Option<String> {
    let RowKind::Catalog(id) = &state.row_by_path(&line.path)?.kind else {
        return None;
    };
    match id {
        CatalogId::CargoTarget
        | CatalogId::CargoTargetHome
        | CatalogId::CargoRegistryCache
        | CatalogId::DerivedData => Some(ctx.lang.text(Msg::SpaceLogCheckNoBuild).to_owned()),
        CatalogId::UnavailableSimulators => {
            Some(ctx.lang.text(Msg::SpaceLogCheckNoSimulator).to_owned())
        }
        _ => id.tools().first().map(|tool| {
            fill_template(ctx.lang.text(Msg::SpaceLogCheckNoTool), &[("{tool}", tool)])
        }),
    }
}

fn result_words(state: &State, line: &Line, ctx: ViewCtx<'_>) -> String {
    match &line.outcome {
        Err(skip) => skip_text(skip, ctx.lang),
        Ok(_)
            if state
                .result()
                .is_some_and(|done| done.log.branch_kept.contains(&line.path)) =>
        {
            ctx.lang.text(Msg::SpaceLogDeletedBranchKept).to_owned()
        }
        Ok(_) if line.use_checked && line.last_used.is_some() => {
            let date = ncrs_ui_kit::format::day_in(line.last_used, ctx.lang);
            match check_words(state, line, ctx) {
                Some(check) => fill_template(
                    ctx.lang.text(Msg::SpaceLogDeletedChecked),
                    &[("{check}", &check), ("{date}", &date)],
                ),
                None => fill_template(
                    ctx.lang.text(Msg::SpaceLogDeletedUsed),
                    &[("{date}", &date)],
                ),
            }
        }
        Ok(_) => ctx.lang.text(Msg::SpaceLogDeleted).to_owned(),
    }
}

fn line_view<'a>(state: &State, line: &Line, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let ink = match &line.outcome {
        Ok(_) => palette.success,
        Err(Skip::Failed(_)) => palette.error,
        Err(_) => theme::space::decide(),
    };
    row![
        container(page_line(
            clock_seconds(line.when),
            font_size::SMALL,
            palette.dim_text
        ))
        .width(size::LOG_TIME_WIDTH),
        container(page_line(
            shown_path(&line.path, ctx.home),
            font_size::BODY,
            palette.text
        ))
        .width(Length::FillPortion(3)),
        container(page_line(
            size_compact_gb(line.size, ctx.lang),
            font_size::SMALL,
            palette.dim_text
        ))
        .width(size::LOG_TIME_WIDTH)
        .align_x(alignment::Horizontal::Right),
        container(page_line(
            result_words(state, line, ctx),
            font_size::BODY,
            ink
        ))
        .width(Length::FillPortion(4)),
    ]
    .spacing(spacing::XL)
    .into()
}

pub fn panel<'a>(
    state: &'a State,
    done: &'a ResultState,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lines = lines_of(done);
    let span = done.log_run.as_ref().map_or_else(String::new, |run| {
        fill_template(
            ctx.lang.text(Msg::SpaceLogSpan),
            &[
                ("{from}", &clock_seconds(Some(run.started))),
                ("{to}", &clock_seconds(Some(run.finished))),
            ],
        )
    });
    let mut body = column(lines.iter().map(|line| line_view(state, line, ctx)))
        .spacing(spacing::XS)
        .width(Length::Fill);
    let closing_free = done.free_after.map(|free| {
        fill_template(
            ctx.lang.text(Msg::SpaceLogDoneFreed),
            &[
                ("{freed}", &size_compact_gb(done.freed(), ctx.lang)),
                ("{free}", &size_compact_gb(free, ctx.lang)),
            ],
        )
    });
    if let Some(words) = closing_free {
        body = body.push(
            row![
                container(page_line(
                    clock_seconds(Some(done.log.finished)),
                    font_size::SMALL,
                    palette.dim_text
                ))
                .width(size::LOG_TIME_WIDTH),
                page_line(
                    ctx.lang.text(Msg::SpaceLogDone),
                    font_size::BODY,
                    palette.text
                ),
                page_line(words, font_size::BODY, palette.success),
            ]
            .spacing(spacing::XL),
        );
    }
    let arrow = if state.log_folded {
        "\u{25b8}"
    } else {
        "\u{25be}"
    };
    let title = mouse_area(
        container(
            row![
                page_line(arrow, font_size::SMALL, palette.text),
                page_line(
                    ctx.lang.text(Msg::SpaceLogTitle).to_uppercase(),
                    font_size::SMALL,
                    palette.text
                ),
                Space::new().width(Length::Fill),
                page_line(span, font_size::SMALL, palette.dim_text),
            ]
            .spacing(spacing::L),
        )
        .padding([spacing::XS, spacing::PAGE_INSET])
        .height(crate::panes::LOG_TITLE),
    )
    .on_press(Message::Ui(Ui::LogToggled));
    let mut panel = column![];
    if !state.log_folded {
        panel = panel.push(bar_between(Split::Log, state, ctx));
    }
    panel = panel.push(title);
    if !state.log_folded {
        panel = panel.push(
            container(page_scroll_padded(
                LOG_LIST_ID,
                body.into(),
                Padding::from([0.0, spacing::PAGE_INSET]),
            ))
            .height(size_of(state, ctx.window, ctx.panes, Split::Log)),
        );
    }
    panel.into()
}
