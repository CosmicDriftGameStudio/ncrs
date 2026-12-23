//! The load of the system held against the number of cores: what waits for one.

use crate::page::Span;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::history_graph::{Below, Heat, PeakName};

use super::{busiest, column_middle, cpu_of, percent_scale, share_of, trimmed, Graph, Sheet};
use crate::history::Metric;
use crate::units::percent_or_dash;

/// From this many times the cores the page calls the computer overbooked.
const OVERBOOKED_FROM: f32 = 1.5;
/// Loads, in times the cores, between which what waits turns from orange to red.
const WARM_FROM: f32 = 2.0;
const HOT_FROM: f32 = 8.0;

/// The color of what waits, by the load it stands for: the cores are busy before anything waits.
fn heat_of(cores: u16) -> Heat {
    let offset = f32::from(cores.max(1));
    Heat {
        offset,
        from: offset * WARM_FROM,
        to: offset * HOT_FROM,
    }
}

/// The load in the head of the CPU graph.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadText {
    pub full: String,
    /// What follows `full`: how many wait, or that nobody does.
    pub waiting: String,
    /// How many wait and the colors they are read on; none while nobody does.
    pub queued: Option<(Heat, f32)>,
    /// For a graph too low for the strip of what waits.
    pub short: String,
    /// The 5 and 15 minute means; none while looking back.
    pub means: Option<String>,
}

/// How many times more is to run than the cores can, from [`OVERBOOKED_FROM`] on.
pub fn overbooked(one: f32, cores: u16) -> Option<u32> {
    let times = one / f32::from(cores.max(1));
    (times >= OVERBOOKED_FROM).then(|| times.round() as u32)
}

/// "about 56 waiting", once at least one waits.
pub fn waiting_words(waiting: f32, lang: Language) -> Option<String> {
    (waiting >= 1.0).then(|| {
        let count = waiting.round() as u32;
        let msg = if count == 1 {
            Msg::MonitorLoadWaitingOne
        } else {
            Msg::MonitorLoadWaiting
        };
        fill_template(lang.text(msg), &[("{n}", &count.to_string())])
    })
}

/// The foot of the strip of what waits: the first of the cores times 1, 1.5, 2, 3, 4, 6, 8, …
/// that holds `most`. None where nobody waited.
pub fn waiting_scale(most: f32, cores: u16) -> Option<f32> {
    (most >= 1.0).then(|| {
        let mut foot = f32::from(cores.max(1));
        loop {
            if foot >= most {
                break foot;
            }
            if foot * 1.5 >= most {
                break foot * 1.5;
            }
            foot *= 2.0;
        }
    })
}

fn load_value(value: f32, lang: Language) -> String {
    if value >= 10.0 {
        format!("{value:.0}")
    } else {
        trimmed(f64::from(value), lang)
    }
}

pub fn load_text(load: [f32; 3], cores: u16, past: bool, lang: Language) -> LoadText {
    let [one, five, fifteen] = load;
    let shown = load_value(one, lang);
    let waiting = waiting_words(one - f32::from(cores), lang);
    let short = match overbooked(one, cores) {
        Some(times) => fill_template(
            lang.text(Msg::MonitorLoadShort),
            &[("{one}", &shown), ("{n}", &times.to_string())],
        ),
        None => fill_template(lang.text(Msg::MonitorLoadAlone), &[("{one}", &shown)]),
    };
    LoadText {
        full: fill_template(
            lang.text(Msg::MonitorLoad),
            &[("{one}", &shown), ("{cores}", &cores.to_string())],
        ),
        queued: waiting
            .is_some()
            .then(|| (heat_of(cores), one - f32::from(cores))),
        waiting: waiting.unwrap_or_else(|| lang.text(Msg::MonitorLoadNone).to_owned()),
        short,
        means: (!past).then(|| {
            fill_template(
                lang.text(Msg::MonitorLoadMeans),
                &[
                    ("{five}", &load_value(five, lang)),
                    ("{fifteen}", &load_value(fifteen, lang)),
                ],
            )
        }),
    }
}

impl Sheet<'_> {
    pub(in crate::head_data) fn cpu_graph(&self, width: f32) -> Graph {
        let frame = self.frame(width);
        let up = self.series(&frame, Metric::Cpu, 100.0);
        let programs = &self.recording.programs;
        let waiting = self
            .cores
            .map(|cores| (cores, self.series(&frame, Metric::Waiting(cores), 0.0)));
        let mut graph = self.graph(&frame, up.clone(), |column, at| {
            // The column is as high as its peak; over a long span the mean says more.
            let peak = percent_or_dash(Some(Self::column_peak(&up, column)));
            let value = if self.looking.span == Span::TenMinutes {
                peak
            } else {
                fill_template(
                    self.lang.text(Msg::MonitorCpuMeanAndPeak),
                    &[
                        ("{mean}", &percent_or_dash(Some(Self::mean(&up, column)))),
                        ("{peak}", &peak),
                    ],
                )
            };
            let mut text = match busiest(&programs.at(at), cpu_of) {
                Some((facts, _)) => format!("CPU {value}, {}", facts.name),
                None => format!("CPU {value}"),
            };
            let queued = waiting
                .as_ref()
                .and_then(|(_, series)| waiting_words(Self::mean(series, column), self.lang));
            if let Some(words) = queued {
                text = format!("{text}, {words}");
            }
            text
        });
        graph.below = waiting.and_then(|(cores, mut series)| {
            let most = series
                .columns
                .iter()
                .flatten()
                .map(|column| column.peak)
                .fold(0.0, f32::max);
            let foot = waiting_scale(most, cores)?;
            series.max = foot;
            Some(Below {
                series,
                title: self.lang.text(Msg::MonitorWaiting).to_owned(),
                top: format!("{foot:.0}"),
                heat: Some(heat_of(cores)),
            })
        });
        graph.scale = Some(percent_scale());
        graph.ticks = self.ticks(frame.window, frame.width);
        graph.busy = (0..frame.count)
            .map(|column| {
                // The window ends past the present so that it moves by whole columns.
                let at = column_middle(frame.window, frame.count, column).min(self.now);
                self.busy
                    .iter()
                    .any(|span| (span.from..=span.to).contains(&at))
            })
            .collect();
        graph.names = self
            .busy
            .iter()
            .filter(|span| span.to > frame.window.from)
            .filter_map(|span| {
                let middle = span.from.saturating_add(span.to).div_euclid(2);
                let (facts, _) = busiest(&programs.at(middle), cpu_of)?;
                Some(PeakName {
                    from: share_of(frame.window, span.from),
                    to: share_of(frame.window, span.to),
                    text: facts.name.clone(),
                })
            })
            .collect();
        graph
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: Language = Language::German;

    #[test]
    fn the_load_is_worded_against_the_cores() {
        let busy = load_text([68.0, 59.0, 29.0], 12, false, DE);
        assert_eq!(busy.full, "Last 68 bei 12 Kernen, ");
        assert_eq!(
            (
                busy.waiting.as_str(),
                busy.queued.map(|(_, waiting)| waiting)
            ),
            ("etwa 56 warten", Some(56.0))
        );
        assert_eq!(busy.short, "Last 68, 6-fach");
        assert_eq!(
            busy.means.as_deref(),
            Some("Mittel 5 min 59 \u{b7} 15 min 29")
        );
        let calm = load_text([8.4, 7.0, 6.0], 12, true, DE);
        assert_eq!(
            (calm.waiting.as_str(), calm.queued),
            ("niemand wartet", None)
        );
        assert_eq!(calm.short, "Last 8,4");
        assert_eq!(calm.means, None);
        assert_eq!(waiting_words(1.2, DE).as_deref(), Some("etwa 1 wartet"));
        assert_eq!(waiting_words(0.9, DE), None);
    }

    #[test]
    fn overbooked_starts_at_one_and_a_half_times_the_cores() {
        assert_eq!(overbooked(17.9, 12), None);
        assert_eq!(overbooked(18.0, 12), Some(2));
        assert_eq!(overbooked(68.0, 12), Some(6));
    }

    #[test]
    fn the_strip_ends_at_the_cores_doubled() {
        assert_eq!(waiting_scale(0.9, 12), None);
        assert_eq!(waiting_scale(1.0, 12), Some(12.0));
        for (most, foot) in [(13.0, 18.0), (19.0, 24.0), (25.0, 36.0), (37.0, 48.0)] {
            assert_eq!(waiting_scale(most, 12), Some(foot));
        }
        assert_eq!(waiting_scale(56.0, 12), Some(72.0));
        assert_eq!(waiting_scale(73.0, 12), Some(96.0));
    }
}
