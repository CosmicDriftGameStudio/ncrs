//! The band over the whole page: the CPU over time, its cores, graphics and
//! the temperature.

use iced::alignment::Vertical;
use iced::widget::{column, container, row, tooltip, Space};
use iced::{Color, Element, Length, Size};

use ncrs_i18n::Msg;
use ncrs_ui_kit::core_bars::core_bars;
use ncrs_ui_kit::history_graph::{history_graph, HistoryGraph, Scale};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::page_text::{
    bold_line, figure_line, page_band, page_heading, page_line, FigurePart,
};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{font_size, spacing};

use super::Page;
use crate::ctx::ViewCtx;
use crate::head_data::{cores_width, Graph};
use crate::message::MonitorMessage;
use crate::page::SortKey;
use crate::state::State;

/// A click this far right means the present.
const NOW_FROM: f32 = 0.995;
/// A lower band has no room for the strip of what waits under the graph.
const WAITING_FROM: f32 = 210.0;
const STRIP_HEIGHT: f32 = 40.0;

/// What a graph draws besides its values.
#[derive(Debug, Clone, Copy)]
pub struct Parts {
    /// The strip under the plot.
    pub below: bool,
    pub axis: bool,
}

/// One of the page's graphs; a click on it looks back to that moment.
pub fn graph<'a>(
    data: &'a Graph,
    background: Color,
    sort: Option<SortKey>,
    parts: Parts,
    palette: &Palette,
) -> Element<'a, MonitorMessage> {
    let window = data.window;
    let on_pick = window.map(|shown| {
        Box::new(move |share: f32| {
            if share > NOW_FROM {
                return MonitorMessage::LookNow;
            }
            let span = shown.to.saturating_sub(shown.from);
            let at = shown
                .from
                .saturating_add((f64::from(share.max(0.0)) * span as f64) as u64);
            MonitorMessage::LookAt { at, sort }
        }) as Box<dyn Fn(f32) -> MonitorMessage + 'a>
    });
    let on_hover = (!data.hover.is_empty()).then(|| {
        Box::new(move |share: f32| {
            let column = (share.max(0.0) * data.hover.len() as f32) as usize;
            data.hover
                .get(column.min(data.hover.len().saturating_sub(1)))
                .cloned()
                .unwrap_or_default()
        }) as Box<dyn Fn(f32) -> String + 'a>
    });
    history_graph(
        HistoryGraph {
            up: data.up.clone(),
            down: data.down.clone(),
            below: data.below.clone().filter(|_| parts.below),
            scale: data.scale.clone(),
            background,
            busy: data.busy.clone(),
            names: data.names.clone(),
            gaps: data.gaps.clone(),
            ticks: if parts.axis {
                data.ticks.clone()
            } else {
                Vec::new()
            },
            cursor: data.cursor.clone(),
            hidden: data.hidden.clone(),
            // Nobody walks while the page looks back.
            walk: data.walk.filter(|_| data.cursor.is_none()),
            on_pick,
            on_hover,
        },
        palette,
    )
}

fn heading<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Page<'a> {
    let (head, palette) = (&state.head, ctx.palette);
    let dim = |text: &str| page_line(text, font_size::BODY, palette.dim_text);
    let mut facts = dim(&head.cpu_facts);
    if !head.host_tip.is_empty() {
        facts = kit::tooltip(
            facts,
            head.host_tip.as_str(),
            tooltip::Position::Bottom,
            palette,
        );
    }
    let line = row![
        page_heading(ctx.lang.text(Msg::MonitorMeterCpu), palette),
        bold_line(head.cpu_value.as_str(), font_size::FIGURE, palette.text),
        facts,
    ]
    .spacing(spacing::L)
    .align_y(Vertical::Center);
    let reading = head.load.as_ref();
    let parts = match reading {
        Some(load) => {
            let heat = load
                .queued
                .map(|(heat, waiting)| heat.color(waiting, palette));
            vec![
                FigurePart {
                    text: load.waiting.clone(),
                    brief: load.waiting_brief.clone(),
                    color: heat,
                },
                FigurePart {
                    text: format!(" \u{b7} {}", load.full),
                    brief: None,
                    color: None,
                },
            ]
        }
        None => Vec::new(),
    };
    let headed = line.push(figure_line(
        head.cpu_peak.clone(),
        parts,
        reading.and_then(|load| load.means.clone()),
        font_size::BODY,
        palette,
    ));
    container(headed).width(Length::Fill).clip(true).into()
}

/// `tip` explains the figure above the graph; the graph has its own text under the pointer.
fn strip<'a>(title: Msg, data: &'a (String, Graph), tip: &'a str, ctx: ViewCtx<'a>) -> Page<'a> {
    let (value, plot) = data;
    let palette = ctx.palette;
    let mut label: Page<'a> = row![
        page_line(ctx.lang.text(title), font_size::BODY, palette.dim_text),
        bold_line(value.as_str(), font_size::BODY, palette.text),
    ]
    .spacing(spacing::XS)
    .into();
    if !tip.is_empty() {
        label = kit::tooltip(label, tip, tooltip::Position::Bottom, palette);
    }
    column![
        label,
        container(graph(
            plot,
            palette.status_bar,
            None,
            Parts {
                below: false,
                axis: true
            },
            palette
        ))
        .height(STRIP_HEIGHT),
    ]
    .spacing(spacing::XS)
    .width(Length::FillPortion(1))
    .into()
}

fn cores<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Page<'a> {
    let (head, lang, palette) = (&state.head, ctx.lang, ctx.palette);
    let title = row![
        page_heading(lang.text(Msg::MonitorCores), palette),
        Space::new().width(Length::Fill),
        page_line(head.cores_time.as_str(), font_size::BODY, palette.dim_text),
        // As tall as the line of the CPU head, so both headings stand on one line.
        bold_line("", font_size::FIGURE, palette.text),
    ]
    .align_y(Vertical::Center);
    let scale = Scale {
        top: "100 %".to_owned(),
        middle: String::new(),
        zero: "0".to_owned(),
    };
    let mut block = column![
        title,
        container(core_bars(
            &head.cores,
            &head.core_names,
            scale,
            head.cores_busy,
            palette.status_bar,
            palette,
        ))
        .height(Length::Fill),
    ]
    .spacing(spacing::M);
    let mut strips = row![].spacing(spacing::SECTION_GAP);
    if let Some(graphics) = &head.graphics {
        strips = strips.push(strip(Msg::MonitorGraphics, graphics, "", ctx));
    }
    if let Some(hottest) = &head.hottest {
        strips = strips.push(strip(Msg::MonitorHottest, hottest, &head.sensors_tip, ctx));
    }
    if head.graphics.is_some() || head.hottest.is_some() {
        block = block.push(strips);
    }
    block.into()
}

pub fn cpu_band<'a>(state: &'a State, ctx: ViewCtx<'a>, room: Size) -> Page<'a> {
    let palette = ctx.palette;
    let cores_room = cores_width(room.width);
    let tall = room.height >= WAITING_FROM;
    let main = column![
        heading(state, ctx),
        container(graph(
            &state.head.cpu,
            palette.status_bar,
            Some(SortKey::Cpu),
            Parts {
                below: tall,
                axis: true
            },
            palette
        ))
        .height(Length::Fill),
    ]
    .spacing(spacing::M)
    .width(Length::Fill);
    let mut band = row![main].spacing(spacing::SECTION_GAP);
    if let Some(width) = cores_room {
        band = band.push(container(cores(state, ctx)).width(width));
    }
    page_band(band, 0.0, palette)
        .padding([0.0, spacing::PAGE_INSET])
        .width(Length::Fill)
        .height(room.height)
        .into()
}
