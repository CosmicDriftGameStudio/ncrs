//! The chosen program under the list: what it is, where it runs, what it used,
//! its two curves and what can be done with it.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Length, Size};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::{home_relative, shown_name};
use ncrs_ui_kit::history_graph::{
    self, history_graph, Column, Cursor, HistoryGraph, Scale, Series, Tick,
};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::{
    bold_line, ellipsis_line, page_line, page_wrapped, parts_line, CutAt,
};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{font_size, size, spacing};

use super::list::zombies_text;
use super::Page;
use crate::ctx::ViewCtx;
use crate::history::Window;
use crate::keys::COPY_KEY;
use crate::list_data::{Detail, Endable, Life};
use crate::message::MonitorMessage;
use crate::page::{Looking, SortKey, Span};
use crate::program_history::Growth;
use crate::state::State;
use crate::wording;

/// Below this height the detail is one line.
pub const DETAIL_FULL_FROM: f32 = 100.0;
/// Below this width only the curve of the sorted value is drawn.
const BOTH_CURVES_FROM: f32 = 700.0;
const ACTIONS_WIDTH: f32 = 170.0;
/// Share of the width the text gets against the two curves.
const TEXT_PORTION: u16 = 3;
const CURVE_PORTION: u16 = 2;
/// A curve of this many columns has room for a third time on its axis.
const MIDDLE_TICK_FROM: usize = 40;

const END_KEY: &str = "K";
const FOLDER_KEY: &str = "O";

/// Columns of each detail curve in a block this wide.
pub fn curve_columns(width: f32) -> usize {
    let curves = if width < BOTH_CURVES_FROM { 1 } else { 2 };
    let portions = TEXT_PORTION + curves * CURVE_PORTION;
    let free = width - ACTIONS_WIDTH - f32::from(curves + 1) * spacing::L;
    history_graph::columns_in(free * f32::from(CURVE_PORTION) / f32::from(portions))
}

pub fn detail_block<'a>(state: &'a State, ctx: ViewCtx<'a>, room: Size) -> Page<'a> {
    let Some(detail) = &state.list.detail else {
        return Space::new().width(Length::Fill).into();
    };
    if room.height < DETAIL_FULL_FROM {
        return one_line(detail, ctx);
    }
    let ViewCtx { lang, palette, .. } = ctx;
    let looking = &state.looking;
    let mut content = row![
        container(facts(detail, looking, state.list.now, lang, palette))
            .width(Length::FillPortion(TEXT_PORTION))
            .clip(true)
    ]
    .spacing(spacing::L)
    .height(Length::Fill);
    let both = room.width >= BOTH_CURVES_FROM;
    let memory_sort = matches!(
        looking.sort,
        SortKey::Memory | SortKey::Growth | SortKey::Age
    );
    if both || !memory_sort {
        content = content.push(cpu_curve(detail, state, lang, palette));
    }
    if both || memory_sort {
        content = content.push(memory_curve(detail, state, lang, palette));
    }
    content.push(actions(detail, lang, palette)).into()
}

fn one_line<'a>(detail: &'a Detail, ctx: ViewCtx<'a>) -> Page<'a> {
    let ViewCtx { lang, palette, .. } = ctx;
    let mut line = row![
        bold_line(shown_name(&detail.name), font_size::ROW, palette.text),
        ellipsis_line(
            shown_name(&detail.command),
            font_size::BODY,
            ncrs_ui_kit::APP_FONT,
            palette.dim_text,
            CutAt::End,
        ),
        kit::key_button(
            lang.text(Msg::MonitorDetailMore),
            kit::ENTER_KEY,
            Some(MonitorMessage::ToggleDetail),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if let Endable::Yes(_) = detail.end {
        line = line.push(end_button(lang, palette));
    }
    line.into()
}

fn end_button<'a>(lang: Language, palette: &Palette) -> Page<'a> {
    kit::key_button(
        lang.text(Msg::MonitorEndProgram),
        END_KEY,
        Some(MonitorMessage::AskEnd),
        Tone::Secondary,
        palette,
    )
}

fn actions<'a>(detail: &Detail, lang: Language, palette: &Palette) -> Page<'a> {
    let button = |msg: Msg, key: &str, message: MonitorMessage| {
        kit::key_button(lang.text(msg), key, Some(message), Tone::Secondary, palette)
    };
    let mut buttons = column![].spacing(spacing::XS);
    if let Endable::Yes(_) = detail.end {
        buttons = buttons.push(end_button(lang, palette));
    }
    if detail.folder.is_some() {
        buttons = buttons.push(button(
            Msg::MonitorToFolder,
            FOLDER_KEY,
            MonitorMessage::GoToSelectedFolder,
        ));
    }
    if !detail.command.is_empty() {
        buttons = buttons.push(button(
            Msg::MonitorCopyCommand,
            COPY_KEY,
            MonitorMessage::CopySelectedCommand,
        ));
    }
    container(buttons).width(ACTIONS_WIDTH).into()
}

/// `running since 14:25 · 14 processes · user anna`.
fn about(detail: &Detail, now: u64, lang: Language) -> Vec<String> {
    let life = match detail.life {
        // Unknown, as for some processes of the system.
        Life::Running { since: 0 } | Life::Runs { since: 0, .. } => String::new(),
        Life::Running { since } => fill_template(
            lang.text(Msg::MonitorDetailSince),
            &[("{since}", &wording::since(since, now, lang))],
        ),
        Life::Runs { count, since } => fill_template(
            lang.text(Msg::MonitorDetailRuns),
            &[
                ("{count}", &count.to_string()),
                ("{since}", &wording::since(since, now, lang)),
            ],
        ),
        Life::Ended => lang.text(Msg::MonitorDetailEnded).to_owned(),
        Life::System => lang.text(Msg::MonitorDetailSystem).to_owned(),
    };
    let processes = if detail.processes > 1 {
        fill_template(
            lang.text(Msg::MonitorDetailProcesses),
            &[("{count}", &detail.processes.to_string())],
        )
    } else {
        fill_template(
            lang.text(Msg::MonitorDetailPid),
            &[("{pid}", &detail.pid.to_string())],
        )
    };
    let mut parts = vec![life, processes];
    parts.retain(|part| !part.is_empty());
    if let Some(user) = &detail.user {
        parts.push(fill_template(
            lang.text(Msg::MonitorDetailUser),
            &[("{user}", &shown_name(user))],
        ));
    }
    parts
}

/// The folder and what started it, or why it cannot be ended.
fn place(detail: &Detail, lang: Language) -> String {
    let mut parts = Vec::new();
    if let Some(folder) = &detail.folder {
        let home = std::env::home_dir().unwrap_or_default();
        parts.push(fill_template(
            lang.text(Msg::MonitorDetailFolder),
            &[("{folder}", &shown_name(&home_relative(folder, &home)))],
        ));
    }
    if detail.life == Life::System {
        parts.push(lang.text(Msg::MonitorDetailLocked).to_owned());
    } else if let Some((parent, app)) = &detail.parent {
        let by = match app {
            Some(within) => fill_template(
                lang.text(Msg::MonitorStartedByIn),
                &[
                    ("{parent}", &shown_name(parent)),
                    ("{app}", &shown_name(within)),
                ],
            ),
            None => shown_name(parent),
        };
        parts.push(fill_template(
            lang.text(Msg::MonitorDetailStartedBy),
            &[("{parent}", &by)],
        ));
    }
    parts.join(" · ")
}

/// `Last hour: 15.9 % CPU on average, 15 GB read, 45 GB written`.
fn sums(detail: &Detail, looking: &Looking, lang: Language) -> String {
    let when = match (looking.at, looking.span) {
        (None, Span::TenMinutes) => lang.text(Msg::MonitorWhenTenMinutes).to_owned(),
        (None, Span::Hour) => lang.text(Msg::MonitorWhenHour).to_owned(),
        (None, Span::Day) => lang.text(Msg::MonitorWhenDay).to_owned(),
        (Some(_), Span::Hour) => lang.text(Msg::MonitorWhenBeforeHour).to_owned(),
        (Some(_), span) => fill_template(
            lang.text(Msg::MonitorWhenBefore),
            &[("{span}", lang.text(span.title()))],
        ),
    };
    let amount = |bytes: u64| {
        let text = wording::bytes(bytes, lang);
        if text == "0" {
            lang.text(Msg::MonitorDetailNothing).to_owned()
        } else {
            // A number and its unit stay on one line.
            text.replace(' ', "\u{a0}")
        }
    };
    // The sentence brings its own percent sign.
    let cpu = wording::percent(detail.cpu_mean, lang);
    fill_template(
        lang.text(Msg::MonitorDetailSum),
        &[
            ("{when}", &when),
            ("{cpu}", cpu.trim_end_matches(" %")),
            ("{read}", &amount(detail.read)),
            ("{written}", &amount(detail.written)),
        ],
    )
}

fn facts<'a>(
    detail: &Detail,
    looking: &Looking,
    now: u64,
    lang: Language,
    palette: &Palette,
) -> Page<'a> {
    let line = |text: String, color| {
        ellipsis_line(
            text,
            font_size::BODY,
            ncrs_ui_kit::APP_FONT,
            color,
            CutAt::End,
        )
    };
    let mut lines = column![
        row![
            bold_line(shown_name(&detail.name), font_size::TITLE, palette.text),
            parts_line(about(detail, now, lang), font_size::BODY, palette.dim_text),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
        line(shown_name(&detail.command), palette.text),
        line(place(detail, lang), palette.dim_text),
    ]
    .spacing(spacing::XS);
    if let Some(left) = zombies(detail, lang) {
        lines = lines.push(page_wrapped(left, font_size::BODY, palette.text));
    }
    // The head of the memory curve has no room for a time.
    if let (Growth::By(by), Some(at)) = (detail.growth, detail.growth_since) {
        let grown = fill_template(
            lang.text(Msg::MonitorGrowthSince),
            &[
                ("{growth}", &wording::growth(by, lang)),
                ("{time}", &wording::moment(at, now, false, lang)),
            ],
        );
        lines = lines.push(page_wrapped(grown, font_size::BODY, palette.text));
    }
    lines
        .push(page_wrapped(
            sums(detail, looking, lang),
            font_size::BODY,
            palette.text,
        ))
        .into()
}

/// What the program has left behind; a part of the system is not one to restart.
fn zombies(detail: &Detail, lang: Language) -> Option<String> {
    let left = zombies_text(detail.zombies_left?, lang);
    Some(if detail.life == Life::System {
        format!("{left}.")
    } else {
        format!("{left}, {}", lang.text(Msg::MonitorZombiesRestart))
    })
}

/// From when the curve runs to now, with the middle where there is room for it.
fn time_axis(window: Window, columns: usize, lang: Language) -> Vec<Tick> {
    let tick = |at: f32, text: String| Tick { at, text };
    let mut ticks = vec![tick(0.0, wording::clock(window.from, false))];
    if columns >= MIDDLE_TICK_FROM {
        let middle = window.from.midpoint(window.to);
        ticks.push(tick(0.5, wording::clock(middle, false)));
    }
    ticks.push(tick(1.0, lang.text(Msg::MonitorNow).to_owned()));
    ticks
}

fn curve<'a>(
    head: Page<'a>,
    columns: &[Option<Column>],
    max: f32,
    top: String,
    state: &State,
    lang: Language,
    palette: &Palette,
) -> Page<'a> {
    let looking = &state.looking;
    let window = looking.window(state.list.now);
    let cursor = looking.at.map(|at| Cursor {
        at: at.saturating_sub(window.from) as f32
            / window.to.saturating_sub(window.from).max(1) as f32,
        text: wording::clock(at, looking.span != Span::Day),
    });
    let graph = history_graph(
        HistoryGraph {
            below: None,
            up: Series {
                columns: columns.to_vec(),
                max,
            },
            down: None,
            scale: Some(Scale {
                top,
                middle: String::new(),
                zero: "0".to_owned(),
            }),
            background: palette.background,
            busy: Vec::new(),
            names: Vec::new(),
            gaps: Vec::new(),
            ticks: time_axis(window, columns.len(), lang),
            cursor,
            hidden: None,
            walk: None,
            on_pick: None,
            on_hover: None,
        },
        palette,
    );
    column![container(head).height(size::ROW), graph]
        .width(Length::FillPortion(CURVE_PORTION))
        .height(Length::Fill)
        .into()
}

/// A title over a curve; on the longer spans the value behind it says that it is the current one.
fn curve_title(title: Msg, looking: &Looking, lang: Language) -> String {
    let said = lang.text(title);
    match (looking.at, looking.span) {
        (None, Span::Hour | Span::Day) => format!("{said} {}", lang.text(Msg::MonitorNow)),
        _ => said.to_owned(),
    }
}

fn cpu_curve<'a>(detail: &Detail, state: &State, lang: Language, palette: &Palette) -> Page<'a> {
    let head = row![
        page_line(
            curve_title(Msg::MonitorMeterCpu, &state.looking, lang),
            font_size::BODY,
            palette.dim_text
        ),
        bold_line(
            wording::percent(detail.cpu_now, lang),
            font_size::BODY,
            palette.text
        ),
    ]
    .spacing(spacing::M);
    curve(
        head.into(),
        &detail.cpu,
        100.0,
        "100 %".to_owned(),
        state,
        lang,
        palette,
    )
}

fn memory_curve<'a>(detail: &Detail, state: &State, lang: Language, palette: &Palette) -> Page<'a> {
    let value = detail.memory_now.map_or_else(
        || lang.text(Msg::MonitorEnded).to_owned(),
        |memory| wording::memory(memory, lang),
    );
    let growth = match detail.growth {
        Growth::By(by) => wording::growth(by, lang),
        Growth::New | Growth::Unchanged | Growth::Unknown => String::new(),
    };
    let head = row![
        page_line(
            curve_title(Msg::MonitorColumnMemory, &state.looking, lang),
            font_size::BODY,
            palette.dim_text
        ),
        bold_line(value, font_size::BODY, palette.text),
        // Gives way where the button column leaves no room for it.
        parts_line(vec![growth], font_size::BODY, palette.dim_text),
    ]
    .spacing(spacing::M);
    curve(
        head.into(),
        &detail.memory,
        detail.memory_max,
        wording::memory(detail.memory_max as u64, lang),
        state,
        lang,
        palette,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_written_sums_count_in_steps_of_1000() {
        let detail = Detail {
            name: "backup".to_owned(),
            life: Life::System,
            processes: 1,
            pid: 1,
            user: None,
            command: String::new(),
            folder: None,
            parent: None,
            end: Endable::System,
            zombies_left: None,
            cpu_now: 0.0,
            memory_now: None,
            growth: Growth::Unknown,
            growth_since: None,
            cpu_mean: 0.0,
            read: 1_000_000_000_000,
            written: 0,
            cpu: Vec::new(),
            memory: Vec::new(),
            memory_max: 0.0,
        };
        let said = sums(&detail, &Looking::default(), Language::German);
        assert!(said.contains("1,0\u{a0}TB"), "{said}");
        assert!(
            said.contains(Language::German.text(Msg::MonitorDetailNothing)),
            "{said}"
        );
    }
}
