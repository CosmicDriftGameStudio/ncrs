//! Everything above and beside the list, fetched once per measurement from
//! the recording, so that drawing only lays it out.

use std::path::PathBuf;

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::shown_name;
use ncrs_ui_kit::format::with_decimal_mark;
use ncrs_ui_kit::history_graph::{
    columns_in, Below, Cursor, GapLabel, PeakName, Scale, Series, Tick, SCALE_GUTTER,
};
use ncrs_ui_kit::meter::{meter_level_from, MeterLevel};
use ncrs_ui_kit::pixel_words::{HiddenWord, Walk};
use ncrs_ui_kit::theme::spacing;

pub use load::LoadText;

use crate::history::{Metric, Sample, Window, KEPT_SECONDS};
use crate::page::{Looking, Span};
use crate::programs::{ProgramFacts, ProgramUse};
use crate::recorder::Recording;
use crate::snapshot::{DriveRow, Snapshot};
use crate::units::{percent_or_dash, uptime_text};
use crate::verdict::{
    verdict, Culprit, DriveUse, FullDrive, NowSeen, PastSeen, Verdict, VerdictInput,
};
use crate::wording;

const BUSY_DRIVE_BYTES: u64 = 500_000_000;
const BUSY_DRIVE_OVER_SECONDS: u64 = 10;
/// A load that ended this long before the last measurement still runs.
const RUNNING_SLACK_SECONDS: u64 = 5;
/// Shorter holes are the column that is still being filled.
const GAP_SECONDS: u64 = 15;
const NARROW_GRAPH: f32 = 420.0;
const TICK_ROOM: f32 = 48.0;
const NET_FLOOR: u64 = 1_000_000;
const DISK_FLOOR: u64 = 10_000_000;
const TEMPERATURE_FLOOR: f32 = 30.0;
const TEMPERATURE_TOP: f32 = 75.0;
const SENSORS_IN_TIP: usize = 12;

const WIDE_CPU_BAND: f32 = 1100.0;
const CORES_FROM: f32 = 640.0;
const CORES_WIDE: f32 = 370.0;
const CORES_NARROW: f32 = 270.0;

/// The width of the cores beside the CPU graph; none in a narrow band.
pub fn cores_width(band: f32) -> Option<f32> {
    if band >= WIDE_CPU_BAND {
        Some(CORES_WIDE)
    } else {
        (band >= CORES_FROM).then_some(CORES_NARROW)
    }
}

/// How wide the graphs are, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HeadRoom {
    pub cpu: f32,
    pub side: f32,
    pub strip: f32,
}

impl HeadRoom {
    /// From the widths of the CPU band and of the column beside the list.
    pub fn from_bands(cpu_band: f32, side_band: f32) -> Self {
        let inner = cpu_band - 2.0 * spacing::PAGE_INSET;
        let cores = cores_width(cpu_band);
        Self {
            cpu: inner - cores.map_or(0.0, |width| width + spacing::SECTION_GAP),
            side: side_band - 2.0 * spacing::PAGE_INSET,
            strip: cores.map_or(0.0, |width| (width - spacing::SECTION_GAP) / 2.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeadFacts {
    pub own_copy_rate: Option<u64>,
    pub drive_warn_from: u8,
    pub bits: bool,
    pub show_system_volumes: bool,
    pub sandboxed: bool,
    /// Hidden words and faces; a walking figure too, which the caller leaves out.
    pub playful: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Graph {
    pub window: Option<Window>,
    pub up: Series,
    pub down: Option<Series>,
    /// Only the CPU graph has one: what waits for a core.
    pub below: Option<Below>,
    pub scale: Option<Scale>,
    pub busy: Vec<bool>,
    pub names: Vec<PeakName>,
    pub gaps: Vec<GapLabel>,
    pub ticks: Vec<Tick>,
    pub cursor: Option<Cursor>,
    pub hidden: Option<HiddenWord>,
    /// Set by the caller when [`walk_due`] names a walker; it takes the place of the word.
    pub walk: Option<Walk>,
    /// One text per column.
    pub hover: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DriveLine {
    pub name: String,
    pub mount: PathBuf,
    pub fraction: f32,
    pub level: MeterLevel,
    pub percent: String,
    pub free: String,
    /// Empty while looking back: rates per drive are not recorded.
    pub transfer: String,
    /// Only the stronger direction, for a narrow column.
    pub transfer_short: String,
    pub idle: bool,
}

#[derive(Debug, Clone, Default)]
pub struct HeadData {
    pub verdict: Verdict,
    pub cpu: Graph,
    pub cpu_value: String,
    pub cpu_facts: String,
    /// Host name, system and kernel.
    pub host_tip: String,
    pub cpu_peak: Option<String>,
    pub load: Option<LoadText>,
    pub cores: Vec<f32>,
    pub split_after: Option<usize>,
    pub cores_busy: bool,
    pub core_kinds: Option<String>,
    pub graphics: Option<(String, Graph)>,
    pub hottest: Option<(String, Graph)>,
    pub sensors_tip: String,
    pub memory: Graph,
    pub memory_value: String,
    pub memory_of: String,
    pub swapped: Option<String>,
    /// Value and graph; none where the system reports no pressure.
    pub pressure: Option<(String, Graph)>,
    pub pressure_raised: bool,
    pub network: Graph,
    pub received: String,
    pub sent: String,
    pub interfaces: Option<String>,
    pub network_peak: Option<String>,
    pub disk: Graph,
    pub read: String,
    pub written: String,
    pub disk_peak: Option<String>,
    /// In the order of the recording, hidden system volumes left out.
    pub drives: Vec<DriveLine>,
}

struct Sheet<'a> {
    recording: &'a Recording,
    looking: &'a Looking,
    busy: Vec<Window>,
    cores: Option<u16>,
    now: u64,
    lang: Language,
}

/// One width's worth of columns with what all graphs of that width share.
struct Frame {
    window: Window,
    count: usize,
    width: f32,
    gaps: Vec<GapLabel>,
}

fn drive_name(drive: &DriveRow) -> String {
    if drive.name.is_empty() {
        drive.mount.display().to_string()
    } else {
        drive.name.clone()
    }
}

fn share_of(window: Window, at: u64) -> f32 {
    let span = window.to.saturating_sub(window.from).max(1);
    (at.saturating_sub(window.from) as f32 / span as f32).min(1.0)
}

fn column_middle(window: Window, count: usize, column: usize) -> u64 {
    let span = window.to.saturating_sub(window.from);
    let halves = (count as u64).saturating_mul(2).max(1);
    let middle = (column as u64).saturating_mul(2).saturating_add(1);
    window
        .from
        .saturating_add(span.saturating_mul(middle).div_euclid(halves))
}

fn busiest<'a>(
    programs: &[(&'a ProgramFacts, ProgramUse)],
    of: impl Fn(&ProgramUse) -> u64,
) -> Option<(&'a ProgramFacts, ProgramUse)> {
    programs
        .iter()
        .filter(|(_, usage)| of(usage) > 0)
        .max_by_key(|(_, usage)| of(usage))
        .copied()
}

/// Hundredths, so that small shares still differ.
fn cpu_of(usage: &ProgramUse) -> u64 {
    (usage.cpu * 100.0) as u64
}

/// The next 1, 2 or 5 times a power of ten from `peak` up, at least `floor`.
fn nice_ceiling(peak: f32, floor: u64) -> u64 {
    let wanted = (peak.ceil() as u64).max(floor);
    let mut power: u64 = 1;
    loop {
        for factor in [1, 2, 5] {
            let step = power.saturating_mul(factor);
            if step >= wanted {
                return step;
            }
        }
        power = power.saturating_mul(10);
    }
}

fn trimmed(value: f64, lang: Language) -> String {
    let text = format!("{value:.1}");
    with_decimal_mark(text.strip_suffix(".0").unwrap_or(&text).to_owned(), lang)
}

/// `top` is in bytes, or in bits with `unit` `b`.
fn rate_scale(top: u64, unit: char, lang: Language) -> Scale {
    let (divisor, prefix) = if top >= 1_000_000_000 {
        (1e9, "G")
    } else {
        (1e6, "M")
    };
    let shown = top as f64 / divisor;
    Scale {
        top: format!("{} {prefix}{unit}", trimmed(shown, lang)),
        middle: trimmed(shown / 2.0, lang),
        zero: "0".to_owned(),
    }
}

fn percent_scale() -> Scale {
    Scale {
        top: "100 %".to_owned(),
        middle: "50".to_owned(),
        zero: "0".to_owned(),
    }
}

fn highest(series: &Series) -> f32 {
    series
        .columns
        .iter()
        .flatten()
        .map(|column| column.peak)
        .fold(0.0, f32::max)
}

/// Local hour and minute, from the text the axis shows.
fn hour_and_minute(at: u64) -> Option<(u32, u32)> {
    let clock = wording::clock(at, false);
    let (hour, minute) = clock.split_once(':')?;
    Some((hour.parse().ok()?, minute.parse().ok()?))
}

impl Sheet<'_> {
    fn frame(&self, width: f32) -> Frame {
        let count = columns_in(width);
        let span = self.looking.span.seconds();
        let mut to = self.now;
        if self.looking.span != Span::TenMinutes && count > 0 {
            // A window that only moves by whole columns does not flicker.
            to = self
                .now
                .next_multiple_of(span.div_euclid(count as u64).max(1));
        }
        let window = Window {
            from: to.saturating_sub(span),
            to,
        };
        let gaps = self.gaps(window, count);
        Frame {
            window,
            count,
            width: width - SCALE_GUTTER,
            gaps,
        }
    }

    fn gaps(&self, window: Window, count: usize) -> Vec<GapLabel> {
        let history = &self.recording.history;
        let Some(oldest) = history.oldest() else {
            return Vec::new();
        };
        let columns = history.columns(Metric::Cpu, window, count);
        let span = window.to.saturating_sub(window.from);
        let edge = |column: usize| {
            let offset = span
                .saturating_mul(column as u64)
                .div_euclid((count as u64).max(1));
            window.from.saturating_add(offset)
        };
        let mut gaps = Vec::new();
        let mut start = None;
        for column in 0..=count {
            if columns.get(column).is_some_and(Option::is_none) {
                start.get_or_insert(column);
            } else if let Some(first) = start.take() {
                let (from, to) = (edge(first), edge(column));
                if to.saturating_sub(from) >= GAP_SECONDS {
                    let msg = if from < oldest {
                        Msg::MonitorNotRecorded
                    } else {
                        Msg::MonitorAsleep
                    };
                    gaps.push(GapLabel {
                        from: share_of(window, from),
                        to: share_of(window, to),
                        text: self.lang.text(msg).to_owned(),
                    });
                }
            }
        }
        gaps
    }

    fn ticks(&self, window: Window, width: f32) -> Vec<Tick> {
        // Local offsets are whole quarter hours, so these steps meet every wanted minute.
        let step: u64 = match self.looking.span {
            Span::TenMinutes => 60,
            Span::Hour => 300,
            Span::Day => 900,
        };
        let mut ticks = Vec::new();
        let mut at = window.from.next_multiple_of(step);
        while at <= window.to {
            let wanted = match self.looking.span {
                Span::TenMinutes => true,
                Span::Hour => hour_and_minute(at).is_some_and(|(_, minute)| minute % 10 == 0),
                Span::Day => {
                    hour_and_minute(at).is_some_and(|(hour, minute)| minute == 0 && hour % 3 == 0)
                }
            };
            if wanted {
                ticks.push((share_of(window, at), at));
            }
            at = at.saturating_add(step);
        }
        let every = if width < NARROW_GRAPH { 2 } else { 1 };
        let mut labelled: Vec<Tick> = ticks
            .into_iter()
            .step_by(every)
            .filter(|&(share, _)| (1.0 - share) * width >= TICK_ROOM)
            .map(|(share, time)| Tick {
                at: share,
                text: wording::clock(time, false),
            })
            .collect();
        labelled.push(Tick {
            at: 1.0,
            text: self.lang.text(Msg::MonitorNow).to_owned(),
        });
        labelled
    }

    fn series(&self, frame: &Frame, metric: Metric, max: f32) -> Series {
        Series {
            columns: self
                .recording
                .history
                .columns(metric, frame.window, frame.count),
            max,
        }
    }

    /// A graph without scale and axis; `hover` words the columns.
    fn graph(&self, frame: &Frame, up: Series, hover: impl Fn(usize, u64) -> String) -> Graph {
        let history = &self.recording.history;
        let oldest = history.oldest();
        let texts = (0..frame.count)
            .map(|column| {
                let at = column_middle(frame.window, frame.count, column).min(self.now);
                let text = if up.columns.get(column).is_some_and(Option::is_some) {
                    hover(column, at)
                } else if oldest.is_none_or(|first| at < first) {
                    self.lang.text(Msg::MonitorNotRecorded).to_owned()
                } else {
                    self.lang.text(Msg::MonitorAsleep).to_owned()
                };
                format!("{}  {text}", wording::clock(at, false))
            })
            .collect();
        let cursor = self.looking.at.map(|at| Cursor {
            at: share_of(frame.window, at),
            text: wording::clock(at, self.looking.span != Span::Day),
        });
        Graph {
            window: Some(frame.window),
            up,
            gaps: frame.gaps.clone(),
            cursor,
            hover: texts,
            ..Graph::default()
        }
    }

    /// What the pointer says about a column: the value it is as high as, over a long span
    /// after the mean of its stretch.
    fn worded(&self, series: &Series, column: usize, word: impl Fn(f32) -> String) -> String {
        let found = series
            .columns
            .get(column)
            .copied()
            .flatten()
            .unwrap_or_default();
        if self.looking.span == Span::TenMinutes {
            return word(found.peak);
        }
        fill_template(
            self.lang.text(Msg::MonitorMeanAndPeak),
            &[("{mean}", &word(found.mean)), ("{peak}", &word(found.peak))],
        )
    }

    fn column_peak(series: &Series, column: usize) -> f32 {
        let found = series.columns.get(column).copied().flatten();
        found.map_or(0.0, |one| one.peak)
    }

    fn peak(&self, metric: Metric) -> Option<(u64, f32)> {
        self.recording
            .history
            .peak(metric, self.looking.window(self.now))
    }

    fn peak_text(&self, at: u64, value: &str) -> String {
        let clock = wording::clock(at, false);
        let msg = if wording::moment(at, self.now, false, self.lang) == clock {
            Msg::MonitorPeakAt
        } else {
            Msg::MonitorPeakYesterday
        };
        fill_template(
            self.lang.text(msg),
            &[("{value}", value), ("{clock}", &clock)],
        )
    }

    fn memory_graph(&self, width: f32, total: u64) -> Graph {
        let frame = self.frame(width);
        let up = self.series(&frame, Metric::Memory, total as f32);
        let of = fill_template(
            self.lang.text(Msg::MonitorMemoryUsedOf),
            &[("{total}", &wording::bytes(total, self.lang))],
        );
        let mut graph = self.graph(&frame, up.clone(), |column, _| {
            let used = self.worded(&up, column, |value| wording::bytes(value as u64, self.lang));
            format!("{used} {of}")
        });
        let half = wording::bytes(total.div_euclid(2), self.lang);
        graph.scale = Some(Scale {
            top: wording::bytes(total, self.lang),
            middle: half
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_owned(),
            zero: "0".to_owned(),
        });
        graph.ticks = self.ticks(frame.window, frame.width);
        graph
    }

    fn pressure_graph(&self, width: f32) -> Graph {
        let frame = self.frame(width);
        let up = self.series(&frame, Metric::Pressure, 100.0);
        let title = self.lang.text(Msg::MonitorPressure);
        let mut graph = self.graph(&frame, up.clone(), |column, _| {
            let value = self.worded(&up, column, |value| percent_or_dash(Some(value)));
            format!("{title} {value}")
        });
        graph.scale = Some(Scale {
            top: "100 %".to_owned(),
            middle: String::new(),
            zero: "0".to_owned(),
        });
        graph.ticks = self.ticks(frame.window, frame.width);
        graph
    }

    fn network_graph(&self, width: f32, bits: bool) -> Graph {
        let frame = self.frame(width);
        let factor: u64 = if bits { 8 } else { 1 };
        let mut up = self.series(&frame, Metric::Received, 0.0);
        let mut down = self.series(&frame, Metric::Sent, 0.0);
        let peak = highest(&up).max(highest(&down));
        let top = nice_ceiling(peak * factor as f32, NET_FLOOR);
        up.max = top as f32 / factor as f32;
        down.max = up.max;
        let rate = |value: f32| wording::rate(value as u64, bits, self.lang);
        let mut graph = self.graph(&frame, up.clone(), |column, _| {
            format!(
                "\u{2193} {}  \u{2191} {}",
                self.worded(&up, column, rate),
                self.worded(&down, column, rate)
            )
        });
        graph.down = Some(down);
        graph.scale = Some(rate_scale(top, if bits { 'b' } else { 'B' }, self.lang));
        graph.ticks = self.ticks(frame.window, frame.width);
        graph
    }

    fn disk_graph(&self, width: f32) -> Graph {
        let frame = self.frame(width);
        let mut up = self.series(&frame, Metric::Read, 0.0);
        let mut down = self.series(&frame, Metric::Written, 0.0);
        let top = nice_ceiling(highest(&up).max(highest(&down)), DISK_FLOOR);
        up.max = top as f32;
        down.max = up.max;
        let rate = |value: f32| wording::rate(value as u64, false, self.lang);
        let mut graph = self.graph(&frame, up.clone(), |column, _| {
            fill_template(
                self.lang.text(Msg::MonitorDriveBoth),
                &[
                    ("{read}", &self.worded(&up, column, rate)),
                    ("{written}", &self.worded(&down, column, rate)),
                ],
            )
        });
        graph.down = Some(down);
        graph.scale = Some(rate_scale(top, 'B', self.lang));
        graph.ticks = self.ticks(frame.window, frame.width);
        graph
    }

    /// A strip below the cores; none where nothing was ever measured.
    fn strip(
        &self,
        width: f32,
        metric: Metric,
        floor: f32,
        top: f32,
        word: impl Fn(f32) -> String,
    ) -> Option<Graph> {
        // A strip has no scale, so the gutter counts as room for columns.
        let frame = self.frame(width + SCALE_GUTTER);
        let mut up = self.series(&frame, metric, top);
        up.columns.iter().flatten().next()?;
        let raw = up.clone();
        for column in up.columns.iter_mut().flatten() {
            column.mean = (column.mean - floor).max(0.0);
            column.peak = (column.peak - floor).max(0.0);
        }
        Some(self.graph(&frame, up, |column, _| self.worded(&raw, column, &word)))
    }

    fn memory_short_at(&self, at: u64) -> bool {
        self.recording
            .history
            .at(at)
            .is_some_and(|sample| sample.pressure_raised)
    }

    /// The mean of the last seconds up to `at`, when it is high.
    fn busy_disk(&self, at: u64) -> Option<(u64, u64)> {
        let window = Window {
            from: at.saturating_sub(BUSY_DRIVE_OVER_SECONDS),
            to: at,
        };
        let mean = |metric| {
            self.recording
                .history
                .columns(metric, window, 1)
                .first()
                .copied()
                .flatten()
                .map_or(0, |column| column.mean as u64)
        };
        let (read, written) = (mean(Metric::Read), mean(Metric::Written));
        (read.saturating_add(written) > BUSY_DRIVE_BYTES).then_some((read, written))
    }

    fn cpu_culprit(&self, at: u64) -> Option<Culprit> {
        let (facts, usage) = busiest(&self.recording.programs.at(at), cpu_of)?;
        Some(Culprit {
            name: shown_name(&facts.name),
            is_system: facts.is_system,
            cpu: usage.cpu,
        })
    }

    fn drive_use(&self, at: u64, drive: String, total: (u64, u64)) -> DriveUse {
        let programs = self.recording.programs.at(at);
        let program = busiest(&programs, |usage| usage.read.saturating_add(usage.written));
        let (read, written) = program.map_or(total, |(_, usage)| (usage.read, usage.written));
        DriveUse {
            drive,
            program: program.map(|(facts, _)| shown_name(&facts.name)),
            read,
            written,
        }
    }

    fn now_seen(&self, sample: &Sample, facts: &HeadFacts, drives: &[&DriveRow]) -> NowSeen {
        let programs = self.recording.programs.at(self.now);
        let memory_short = sample.pressure_raised.then(|| {
            busiest(&programs, |usage| usage.memory)
                .map(|(holder, usage)| (shown_name(&holder.name), usage.memory))
        });
        let busy_for = self
            .busy
            .last()
            .filter(|span| span.to.saturating_add(RUNNING_SLACK_SECONDS) >= sample.at)
            .map(|span| self.now.saturating_sub(span.from));
        let rate_of = |drive: &DriveRow| {
            drive
                .read_per_second
                .unwrap_or_default()
                .saturating_add(drive.written_per_second.unwrap_or_default())
        };
        let drive_busy = self.busy_disk(self.now).and_then(|total| {
            let drive = drives.iter().max_by_key(|drive| rate_of(drive))?;
            Some(self.drive_use(self.now, drive_name(drive), total))
        });
        let full_drive = drives
            .iter()
            .filter(|drive| drive.used_percent() >= f32::from(facts.drive_warn_from))
            .max_by(|a, b| a.used_percent().total_cmp(&b.used_percent()))
            .map(|drive| FullDrive {
                name: drive_name(drive),
                free: drive.available,
            });
        NowSeen {
            overbooked: sample
                .load
                .zip(self.cores)
                .and_then(|([one, ..], cores)| load::overbooked(one, cores)),
            memory_short,
            busy_for,
            cpu: sample.cpu,
            cpu_program: self.cpu_culprit(self.now),
            drive_busy,
            own_copy_rate: facts.own_copy_rate,
            full_drive,
        }
    }

    fn past_seen(&self, at: u64) -> PastSeen {
        let history = &self.recording.history;
        let Some(sample) = history.at(at) else {
            return if history.oldest().is_none_or(|oldest| at < oldest) {
                PastSeen::NotRecorded
            } else {
                PastSeen::Asleep
            };
        };
        PastSeen::Measured {
            cpu: sample.cpu,
            busy: self
                .busy
                .iter()
                .any(|span| (span.from..=span.to).contains(&at)),
            cpu_program: self.cpu_culprit(at),
            drive_busy: self.busy_disk(at).map(|total| {
                let disk = self.lang.text(Msg::MonitorDisk).to_owned();
                self.drive_use(at, disk, total)
            }),
            memory_short: self.memory_short_at(at),
        }
    }

    fn drive_line(&self, drive: &DriveRow, facts: &HeadFacts) -> DriveLine {
        let percent = drive.used_percent();
        let read = drive.read_per_second.unwrap_or_default();
        let written = drive.written_per_second.unwrap_or_default();
        let rate = |per_second| wording::rate(per_second, false, self.lang);
        let (read_text, written_text) = (rate(read), rate(written));
        let idle = read_text == "0" && written_text == "0";
        let (transfer, transfer_short) = if self.looking.at.is_some() {
            (String::new(), String::new())
        } else if idle {
            let text = self.lang.text(Msg::MonitorDriveIdle).to_owned();
            (text.clone(), text)
        } else {
            // One unit for both is said once, so the line fits the column.
            let read_value = match (read_text.rsplit_once(' '), written_text.rsplit_once(' ')) {
                (Some((value, unit)), Some((_, other))) if unit == other => value,
                _ => read_text.as_str(),
            };
            let both = fill_template(
                self.lang.text(Msg::MonitorDriveBoth),
                &[("{read}", read_value), ("{written}", &written_text)],
            );
            let (msg, value) = if read >= written {
                (Msg::MonitorDiskReads, &read_text)
            } else {
                (Msg::MonitorDiskWrites, &written_text)
            };
            (
                both,
                fill_template(self.lang.text(msg), &[("{rate}", value)]),
            )
        };
        DriveLine {
            name: drive_name(drive),
            mount: drive.mount.clone(),
            fraction: percent / 100.0,
            level: meter_level_from(percent, f32::from(facts.drive_warn_from)),
            percent: fill_template(
                self.lang.text(Msg::MonitorSpacePercent),
                &[("{percent}", &format!("{percent:.0}"))],
            ),
            free: format!(
                "{} {}",
                wording::bytes(drive.available, self.lang),
                self.lang.text(Msg::MonitorDriveFree).to_lowercase()
            ),
            transfer,
            transfer_short,
            idle,
        }
    }

    fn fill_host(&self, data: &mut HeadData, latest: &Snapshot) {
        let lang = self.lang;
        let mut facts = Vec::new();
        if let Some(cpu) = &latest.cpu {
            facts.push(fill_template(
                lang.text(Msg::MonitorCpuFacts),
                &[("{brand}", &cpu.brand), ("{cores}", &cpu.cores.to_string())],
            ));
            if let Some(kinds) = cpu.kinds {
                data.split_after = Some(if kinds.efficient_first {
                    kinds.efficient
                } else {
                    kinds.fast
                });
                data.core_kinds = Some(fill_template(
                    lang.text(Msg::MonitorCoreKinds),
                    &[
                        ("{efficient}", &kinds.efficient.to_string()),
                        ("{fast}", &kinds.fast.to_string()),
                    ],
                ));
            }
        }
        if let Some(host) = &latest.host {
            if let Some(seconds) = host.uptime_seconds {
                facts.push(fill_template(
                    lang.text(Msg::MonitorUpSince),
                    &[("{time}", &uptime_text(seconds, lang))],
                ));
            }
            data.host_tip = format!("{} \u{b7} {} \u{b7} {}", host.name, host.os, host.kernel);
        }
        data.cpu_facts = facts.join(", ");
    }
}

impl HeadData {
    pub fn collect(
        recording: &Recording,
        looking: &Looking,
        room: HeadRoom,
        facts: &HeadFacts,
        now: u64,
        lang: Language,
    ) -> Self {
        let sheet = Sheet {
            recording,
            looking,
            busy: recording.history.busy_spans(Window {
                from: now.saturating_sub(KEPT_SECONDS),
                to: now,
            }),
            cores: recording
                .latest
                .as_ref()
                .and_then(|seen| seen.cpu.as_ref())
                .and_then(|cpu| u16::try_from(cpu.cores).ok())
                .filter(|&cores| cores > 0),
            now,
            lang,
        };
        let seen_at = looking.at.unwrap_or(now);
        let sample = recording.history.at(seen_at);
        let latest = recording.latest.as_ref();
        let drives: Vec<&DriveRow> = recording
            .drives
            .iter()
            .filter(|drive| facts.show_system_volumes || !drive.is_system_volume)
            .collect();

        let input = match (looking.at, recording.history.at(now)) {
            (Some(at), _) => VerdictInput::Past {
                at,
                now,
                with_seconds: looking.span != Span::Day,
                seen: sheet.past_seen(at),
            },
            (None, Some(present)) => VerdictInput::Now(sheet.now_seen(&present, facts, &drives)),
            (None, None) => VerdictInput::Measuring,
        };

        let rate = |per_second: Option<u64>, bits: bool| {
            per_second.map_or_else(
                || percent_or_dash(None),
                |measured| wording::rate(measured, bits, lang),
            )
        };
        let total = latest
            .and_then(|snapshot| snapshot.memory)
            .map_or(0, |memory| memory.total);

        let mut data = Self {
            verdict: verdict(&input, facts.sandboxed, lang),
            cpu: sheet.cpu_graph(room.cpu),
            cpu_value: percent_or_dash(sample.map(|seen| seen.cpu)),
            memory: sheet.memory_graph(room.side, total),
            memory_value: sample.map_or_else(
                || percent_or_dash(None),
                |seen| wording::bytes(seen.memory, lang),
            ),
            memory_of: fill_template(
                lang.text(Msg::MonitorMemoryUsedOf),
                &[("{total}", &wording::bytes(total, lang))],
            ),
            swapped: sample.filter(|seen| seen.swap > 0).map(|seen| {
                fill_template(
                    lang.text(Msg::MonitorSwapped),
                    &[("{size}", &wording::bytes(seen.swap, lang))],
                )
            }),
            pressure: sample.and_then(|seen| {
                let value = percent_or_dash(Some(seen.pressure?));
                Some((value, sheet.pressure_graph(room.side)))
            }),
            pressure_raised: sample.is_some_and(|seen| seen.pressure_raised),
            network: sheet.network_graph(room.side, facts.bits),
            received: rate(sample.map(|seen| seen.received), facts.bits),
            sent: rate(sample.map(|seen| seen.sent), facts.bits),
            disk: sheet.disk_graph(room.side),
            read: rate(sample.map(|seen| seen.read), false),
            written: rate(sample.map(|seen| seen.written), false),
            drives: drives
                .iter()
                .map(|drive| sheet.drive_line(drive, facts))
                .collect(),
            load: sample
                .and_then(|seen| seen.load)
                .zip(sheet.cores)
                .map(|(load, cores)| load::load_text(load, cores, looking.at.is_some(), lang)),
            cores_busy: sheet
                .busy
                .iter()
                .any(|span| (span.from..=span.to.max(span.from)).contains(&seen_at)),
            ..Self::default()
        };
        if facts.playful {
            let pressed_now = recording
                .history
                .at(now)
                .is_some_and(|present| present.pressure_raised);
            data.cpu.hidden = Some(extras::cpu_word(now));
            data.memory.hidden = Some(extras::memory_word(pressed_now));
            data.network.hidden = Some(extras::network_word());
        }

        data.cpu_peak = sheet
            .peak(Metric::Cpu)
            .map(|(at, value)| sheet.peak_text(at, &percent_or_dash(Some(value))));
        data.network_peak = sheet.peak(Metric::Received).map(|(at, peak)| {
            let value = wording::rate(peak as u64, facts.bits, lang);
            sheet.peak_text(at, &format!("\u{2193} {value}"))
        });
        let read_peak = sheet.peak(Metric::Read);
        let write_peak = sheet.peak(Metric::Written);
        data.disk_peak = read_peak
            .into_iter()
            .chain(write_peak)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(at, value)| sheet.peak_text(at, &wording::rate(value as u64, false, lang)));

        data.graphics = sheet
            .strip(room.strip, Metric::Gpu, 0.0, 100.0, |value| {
                percent_or_dash(Some(value))
            })
            .map(|graph| {
                let value = percent_or_dash(sample.and_then(|seen| seen.gpu));
                (value, graph)
            });
        let degrees = |value: f32| format!("{value:.0} \u{b0}C");
        data.hottest = sheet
            .strip(
                room.strip,
                Metric::Hottest,
                TEMPERATURE_FLOOR,
                TEMPERATURE_TOP,
                degrees,
            )
            .map(|graph| {
                let value = sample
                    .and_then(|seen| seen.hottest)
                    .map_or_else(|| percent_or_dash(None), degrees);
                (value, graph)
            });

        if let Some(snapshot) = latest {
            sheet.fill_host(&mut data, snapshot);
            data.cores = match looking.at {
                Some(at) => recording.history.cores_at(at),
                None => snapshot
                    .cpu
                    .as_ref()
                    .map_or_else(Vec::new, |cpu| cpu.per_core.clone()),
            };
            if looking.at.is_none() {
                let interfaces: Vec<String> = snapshot
                    .networks
                    .iter()
                    .filter(|network| network.has_traffic)
                    .map(|network| {
                        let traffic = network
                            .received_per_second
                            .unwrap_or_default()
                            .saturating_add(network.transmitted_per_second.unwrap_or_default());
                        let value = wording::rate(traffic, facts.bits, lang);
                        format!("{} {value}", network.name)
                    })
                    .collect();
                data.interfaces = (!interfaces.is_empty()).then(|| interfaces.join(" \u{b7} "));
                let mut sensors: Vec<_> = snapshot.sensors.iter().collect();
                sensors.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
                data.sensors_tip = sensors
                    .iter()
                    .take(SENSORS_IN_TIP)
                    .map(|sensor| format!("{}  {}", sensor.label, degrees(sensor.celsius)))
                    .collect::<Vec<_>>()
                    .join("\n");
            }
        }
        data
    }
}

mod extras;
mod load;
pub use extras::WalkClock;

#[cfg(test)]
mod tests;
