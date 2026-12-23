//! The short text of the badge in the status bar of the main window.

use ncrs_config::system_monitor::{StatusStyle, StatusValue};
use ncrs_ui_kit::history_graph::Column;

use crate::snapshot::Snapshot;
use crate::state::State;
use crate::units::{short_rate, DASH};

/// The width of the history in the badge, in pixels.
pub const BADGE_TRAIL_WIDTH: f32 = 48.0;
/// How far back the history in the badge reaches.
pub const BADGE_SECONDS: u64 = 600;

/// One value of the badge; with a trail the text is only its name.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusPart {
    pub text: String,
    /// Percent per column, the newest at the right.
    pub trail: Option<Vec<Option<Column>>>,
}

/// Loopback carries no traffic that left the computer.
pub fn is_loopback(name: &str) -> bool {
    matches!(name, "lo" | "lo0") || name.starts_with("Loopback")
}

fn percent_text(percent: Option<f32>) -> String {
    percent.map_or_else(|| DASH.to_owned(), |value| format!("{value:.0}%"))
}

/// The trail where there is one to draw, else the number.
fn level(name: &str, percent: Option<f32>, trail: Option<&[Option<Column>]>) -> StatusPart {
    match trail.filter(|columns| columns.iter().any(Option::is_some)) {
        Some(columns) => StatusPart {
            text: name.to_owned(),
            trail: Some(columns.to_vec()),
        },
        None => plain(format!("{name} {}", percent_text(percent))),
    }
}

fn plain(text: String) -> StatusPart {
    StatusPart { text, trail: None }
}

fn network_text(snapshot: &Snapshot, bits: bool) -> String {
    let sum = |rate: fn(&crate::snapshot::NetworkRow) -> Option<u64>| {
        snapshot
            .networks
            .iter()
            .filter(|network| !is_loopback(&network.name))
            .filter_map(rate)
            .reduce(u64::saturating_add)
    };
    let part = |arrow: char, rate: Option<u64>| {
        format!(
            "{arrow}{}",
            rate.map_or_else(
                || DASH.to_owned(),
                |per_second| short_rate(per_second, bits)
            )
        )
    };
    format!(
        "{} {}",
        part('\u{2193}', sum(|network| network.received_per_second)),
        part('\u{2191}', sum(|network| network.transmitted_per_second)),
    )
}

/// `None` when no value is selected. Swap, load and network are always text.
pub fn status_parts(state: &State) -> Option<Vec<StatusPart>> {
    let settings = state.settings();
    let values = settings.badge_values();
    if values.is_empty() {
        return None;
    }
    let snapshot = state.snapshot();
    let bits = settings.network_unit == ncrs_config::system_monitor::NetworkUnit::Bits;
    let is_symbol = settings.status_style == StatusStyle::Symbol;
    let parts = values
        .into_iter()
        .map(|value| match value {
            StatusValue::Cpu => {
                let percent = snapshot
                    .and_then(|s| s.cpu.as_ref())
                    .and_then(|cpu| cpu.percent);
                level("CPU", percent, is_symbol.then_some(&state.cpu_trail))
            }
            StatusValue::Memory => {
                let percent = snapshot.and_then(|s| s.memory).map(|usage| usage.percent());
                level("MEM", percent, is_symbol.then_some(&state.memory_trail))
            }
            StatusValue::Swap => {
                let percent = snapshot.and_then(|s| s.swap).map(|usage| usage.percent());
                plain(format!("SWAP {}", percent_text(percent)))
            }
            StatusValue::Load => {
                let one = snapshot
                    .and_then(|s| s.load)
                    .map(|load| format!("{:.2}", load.one));
                plain(format!("LOAD {}", one.unwrap_or_else(|| DASH.to_owned())))
            }
            StatusValue::Network => plain(snapshot.map_or_else(
                || format!("\u{2193}{DASH} \u{2191}{DASH}"),
                |measured| network_text(measured, bits),
            )),
        })
        .collect();
    Some(parts)
}
