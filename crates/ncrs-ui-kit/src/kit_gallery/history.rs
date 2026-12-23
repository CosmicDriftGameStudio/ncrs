//! The history graphs, the core bars and the history of a table row.

use iced::widget::{column, container, row};
use iced::{Element, Length, Size};

use super::matches_picture;
use crate::core_bars::core_bars;
use crate::history_graph::{
    columns_in, history_graph, Column, Cursor, GapLabel, HistoryGraph, PeakName, Scale, Series,
    Tick,
};
use crate::mini_history::mini_history;
use crate::palette::{Palette, ThemePreset};
use crate::pixel_words::{Glyph, HiddenWord};
use crate::theme::{self, spacing};

type Cell<'a> = Element<'a, ()>;

const WIDTH: f32 = 900.0;
const GRAPH_HEIGHT: f32 = 160.0;

fn palette() -> Palette {
    ThemePreset::Dracula.palette()
}

/// A repeating pattern between 0 and 1.
fn wave(index: usize) -> f32 {
    ((index * 37) % 17) as f32 / 16.0
}

fn columns(value: impl Fn(usize, usize) -> Option<f32>) -> Vec<Option<Column>> {
    let count = columns_in(WIDTH - 2.0 * spacing::L);
    (0..count)
        .map(|index| {
            value(index, count).map(|mean| Column {
                mean,
                peak: mean * (1.0 + 0.15 * wave(index + 3)),
            })
        })
        .collect()
}

fn scale(top: &str, middle: &str) -> Option<Scale> {
    Some(Scale {
        top: top.to_owned(),
        middle: middle.to_owned(),
        zero: "0".to_owned(),
    })
}

fn ticks(texts: &[&str]) -> Vec<Tick> {
    let mut ticks: Vec<Tick> = texts
        .iter()
        .enumerate()
        .map(|(index, text)| Tick {
            at: (index + 1) as f32 / (texts.len() + 1) as f32,
            text: (*text).to_owned(),
        })
        .collect();
    ticks.push(Tick {
        at: 1.0,
        text: "now".to_owned(),
    });
    ticks
}

fn base<'a>(up: Vec<Option<Column>>) -> HistoryGraph<'a, ()> {
    HistoryGraph {
        below: None,
        up: Series {
            columns: up,
            max: 100.0,
        },
        down: None,
        scale: scale("100 %", "50"),
        background: palette().panel,
        busy: Vec::new(),
        names: Vec::new(),
        gaps: Vec::new(),
        ticks: ticks(&["14:24", "14:26", "14:28", "14:30"]),
        cursor: None,
        hidden: None,
        walk: None,
        on_pick: None,
        on_hover: None,
    }
}

fn busy_now<'a>() -> HistoryGraph<'a, ()> {
    let up = columns(|index, count| {
        Some(if index * 5 > count * 2 {
            84.0 + 16.0 * wave(index.div_euclid(4))
        } else {
            16.0 + 10.0 * wave(index.div_euclid(12))
        })
    });
    let busy = (0..up.len())
        .map(|index| index * 5 > up.len() * 2)
        .collect();
    HistoryGraph {
        below: None,
        busy,
        names: vec![PeakName {
            from: 0.4,
            to: 1.0,
            text: "cargo build".to_owned(),
        }],
        ..base(up)
    }
}

fn shown(graph: HistoryGraph<'_, ()>) -> Cell<'_> {
    container(history_graph(graph, &palette()))
        .width(Length::Fill)
        .height(GRAPH_HEIGHT)
        .into()
}

fn page<'a>(name: &str, height: f32, content: Cell<'a>) {
    let framed = container(content).padding(spacing::L);
    matches_picture(name, Size::new(WIDTH, height), framed.into());
}

#[test]
fn the_graph_of_now_and_of_a_chosen_time_look_the_same() {
    let chosen = HistoryGraph {
        below: None,
        cursor: Some(Cursor {
            at: 0.23,
            text: "14:24:20".to_owned(),
        }),
        ..busy_now()
    };
    let hiding = HistoryGraph {
        below: None,
        hidden: Some(HiddenWord {
            short: None,
            glyphs: [Glyph::N, Glyph::C, Glyph::R, Glyph::S].to_vec(),
            scale: 3,
            at: 0.69,
            foot: 0.24,
        }),
        ..busy_now()
    };
    let content = column![shown(hiding), shown(chosen)].spacing(spacing::L);
    page("history-now", 360.0, content.into());
}

#[test]
fn a_day_with_a_gap_and_names_looks_the_same() {
    let spikes = [0.08, 0.2, 0.22, 0.7, 0.93, 0.96, 0.99];
    let up = columns(|index, count| {
        let at = index as f32 / count as f32;
        if (0.4..0.65).contains(&at) {
            None
        } else if spikes.iter().any(|spike| (at - spike).abs() < 0.008) {
            Some(92.0)
        } else {
            Some(22.0)
        }
    });
    let busy = up
        .iter()
        .map(|column| column.is_some_and(|measured| measured.mean > 85.0))
        .collect();
    let names = spikes
        .iter()
        .zip([
            "cargo build",
            "cargo build",
            "cargo build",
            "Spotlight",
            "rustc",
            "ffmpeg",
            "node",
        ])
        .map(|(spike, text)| PeakName {
            from: spike - 0.008,
            to: spike + 0.008,
            text: text.to_owned(),
        })
        .collect();
    let graph = HistoryGraph {
        below: None,
        busy,
        names,
        gaps: vec![GapLabel {
            from: 0.4,
            to: 0.65,
            text: "Sleep".to_owned(),
        }],
        ticks: ticks(&["18:00", "00:00", "06:00", "12:00"]),
        ..base(up)
    };
    page("history-day", 190.0, shown(graph));
}

#[test]
fn two_mirrored_series_and_a_bare_strip_look_the_same() {
    let received = columns(|index, count| {
        let burst = (count.div_euclid(2)..count.div_euclid(2) + 30).contains(&index);
        Some(if burst {
            40.0 + 5.0 * wave(index)
        } else {
            wave(index.div_euclid(3))
        })
    });
    let sent = columns(|index, _| Some(6.0 * wave(index.div_euclid(5))));
    let mirrored = HistoryGraph {
        below: None,
        down: Some(Series {
            columns: sent,
            max: 10.0,
        }),
        up: Series {
            columns: received,
            max: 50.0,
        },
        scale: scale("50 MB", "25"),
        ..base(Vec::new())
    };
    let strip = HistoryGraph {
        below: None,
        scale: None,
        ticks: Vec::new(),
        ..base(columns(|index, _| {
            Some(20.0 + 60.0 * wave(index.div_euclid(9)))
        }))
    };
    let content = column![
        shown(mirrored),
        container(history_graph(strip, &palette())).height(32.0),
    ]
    .spacing(spacing::L);
    page("history-mirrored", 230.0, content.into());
}

#[test]
fn twelve_and_sixty_four_cores_look_the_same() {
    let p = palette();
    let values = |count: usize, floor: f32| -> Vec<f32> {
        (0..count)
            .map(|core| floor + (100.0 - floor) * wave(core))
            .collect()
    };
    let bars = |count, floor, busy| {
        let scale = Scale {
            top: "100 %".to_owned(),
            middle: String::new(),
            zero: "0".to_owned(),
        };
        container(core_bars(
            &values(count, floor),
            &[],
            scale,
            busy,
            p.panel,
            &p,
        ))
        .width(400.0)
        .height(180.0)
    };
    let content = row![bars(12, 0.0, false), bars(64, 60.0, true)].spacing(spacing::XXL);
    page("history-cores", 210.0, content.into());
}

#[test]
fn the_history_of_a_table_row_looks_the_same() {
    let p = palette();
    let history =
        columns(|index, count| (index * 3 > count).then(|| 100.0 * wave(index.div_euclid(2))));
    let cell = |cursor: bool| {
        container(mini_history(&history, 100.0, cursor, &p))
            .width(210.0)
            .padding([spacing::XS, 0.0])
            .style(theme::git::marked_row(&p, cursor, false))
    };
    let content = column![cell(false), cell(true)];
    page("history-row", 80.0, content.into());
}
