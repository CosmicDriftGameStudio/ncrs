//! The machine over the last 24 hours, one entry per measurement.

use std::collections::VecDeque;

use ncrs_ui_kit::history_graph::Column;

pub const KEPT_SECONDS: u64 = 24 * 60 * 60;

/// Three times the slowest pace (5 s): further apart, nothing was measured
/// in between.
const GAP_SECONDS: u64 = 15;

const BUSY_PERCENT: f32 = 85.0;
const BUSY_OVER_SECONDS: u64 = 30;
/// Readings are up to 5 s apart, so a full stretch may only span this much.
const BUSY_COVERED_SECONDS: u64 = BUSY_OVER_SECONDS - 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub from: u64,
    pub to: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sample {
    pub at: u64,
    pub cpu: f32,
    pub memory: u64,
    pub swap: u64,
    pub pressure: Option<f32>,
    pub pressure_raised: bool,
    pub received: u64,
    pub sent: u64,
    pub read: u64,
    pub written: u64,
    pub gpu: Option<f32>,
    pub hottest: Option<f32>,
    pub load: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Cpu,
    Memory,
    Pressure,
    Received,
    Sent,
    Read,
    Written,
    Gpu,
    Hottest,
    /// The 1 minute load above what this many cores can run at once.
    Waiting(u16),
}

impl Sample {
    fn value(&self, metric: Metric) -> Option<f32> {
        match metric {
            Metric::Cpu => Some(self.cpu),
            Metric::Memory => Some(self.memory as f32),
            Metric::Pressure => self.pressure,
            Metric::Received => Some(self.received as f32),
            Metric::Sent => Some(self.sent as f32),
            Metric::Read => Some(self.read as f32),
            Metric::Written => Some(self.written as f32),
            Metric::Gpu => self.gpu,
            Metric::Hottest => self.hottest,
            Metric::Waiting(cores) => self.load.map(|[one, ..]| (one - f32::from(cores)).max(0.0)),
        }
    }
}

const KIBIBYTE: u64 = 1024;
const STEPS_PER_UNIT: f32 = 100.0;
/// A value that was not measured.
const NOTHING: u16 = u16::MAX;

/// Room for a day of readings every 2 s and 1 % more, taken once: doubling
/// would hold up to twice that.
const DAY_OF_SAMPLES: usize = 43_200 + 432;
const RESERVE_FROM: usize = 1_000;

/// A [`Sample`] as it is kept: a day holds more than forty thousand.
#[derive(Debug, Clone, Copy)]
struct Packed {
    at: u32,
    memory_kib: u32,
    swap_kib: u32,
    received_kib: u32,
    sent_kib: u32,
    read_kib: u32,
    written_kib: u32,
    cpu: u16,
    pressure: u16,
    gpu: u16,
    hottest: u16,
    load: [u16; 3],
    pressure_raised: bool,
}

pub fn packed_kib(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(KIBIBYTE)).unwrap_or(u32::MAX)
}

/// In hundredths, up to 655.
fn packed(value: Option<f32>) -> u16 {
    value.map_or(NOTHING, |unit| {
        ((unit * STEPS_PER_UNIT).round() as u16).min(NOTHING - 1)
    })
}

fn unpacked(value: u16) -> Option<f32> {
    (value != NOTHING).then(|| f32::from(value) / STEPS_PER_UNIT)
}

impl Packed {
    fn new(sample: Sample) -> Self {
        Self {
            at: u32::try_from(sample.at).unwrap_or(u32::MAX),
            memory_kib: packed_kib(sample.memory),
            swap_kib: packed_kib(sample.swap),
            received_kib: packed_kib(sample.received),
            sent_kib: packed_kib(sample.sent),
            read_kib: packed_kib(sample.read),
            written_kib: packed_kib(sample.written),
            cpu: packed(Some(sample.cpu)),
            pressure: packed(sample.pressure),
            gpu: packed(sample.gpu),
            hottest: packed(sample.hottest),
            load: sample
                .load
                .map_or([NOTHING; 3], |load| load.map(|value| packed(Some(value)))),
            pressure_raised: sample.pressure_raised,
        }
    }

    fn at(self) -> u64 {
        u64::from(self.at)
    }

    fn sample(self) -> Sample {
        let bytes = |kib: u32| u64::from(kib) * KIBIBYTE;
        let [one, five, fifteen] = self.load.map(unpacked);
        Sample {
            at: self.at(),
            cpu: unpacked(self.cpu).unwrap_or_default(),
            memory: bytes(self.memory_kib),
            swap: bytes(self.swap_kib),
            pressure: unpacked(self.pressure),
            pressure_raised: self.pressure_raised,
            received: bytes(self.received_kib),
            sent: bytes(self.sent_kib),
            read: bytes(self.read_kib),
            written: bytes(self.written_kib),
            gpu: unpacked(self.gpu),
            hottest: unpacked(self.hottest),
            load: one
                .zip(five)
                .zip(fifteen)
                .map(|((first, second), third)| [first, second, third]),
        }
    }
}

#[derive(Debug, Default)]
pub struct History {
    samples: VecDeque<Packed>,
    /// The use of each core in whole percent, `stride` bytes per sample.
    cores: VecDeque<u8>,
    stride: usize,
}

impl History {
    pub fn push(&mut self, sample: Sample, cores: &[f32]) {
        let kept = Packed::new(sample);
        // The clock was set back: what lies ahead of it now never happened.
        while self.samples.back().is_some_and(|last| last.at >= kept.at) {
            self.samples.pop_back();
            self.cores
                .truncate(self.cores.len().saturating_sub(self.stride));
        }
        if cores.len() != self.stride {
            self.stride = cores.len();
            self.cores.clear();
            self.cores
                .resize(self.stride.saturating_mul(self.samples.len()), 0);
        }
        if self.samples.len() == RESERVE_FROM {
            self.samples
                .reserve_exact(DAY_OF_SAMPLES - self.samples.len());
            let cores_of_a_day = DAY_OF_SAMPLES.saturating_mul(self.stride);
            self.cores
                .reserve_exact(cores_of_a_day.saturating_sub(self.cores.len()));
        }
        self.forget_before(kept.at().saturating_sub(KEPT_SECONDS - 1));
        self.samples.push_back(kept);
        self.cores.extend(
            cores
                .iter()
                .map(|percent| percent.clamp(0.0, 100.0).round() as u8),
        );
    }

    pub fn forget_before(&mut self, from: u64) {
        while self.samples.front().is_some_and(|first| first.at() < from) {
            self.samples.pop_front();
            self.cores.drain(..self.stride.min(self.cores.len()));
        }
    }

    pub fn newest(&self) -> Option<u64> {
        self.samples.back().map(|sample| sample.at())
    }

    /// The last sample at or before `at`; `None` in a gap.
    pub fn at(&self, at: u64) -> Option<Sample> {
        Some(self.samples.get(self.position(at)?)?.sample())
    }

    fn position(&self, at: u64) -> Option<usize> {
        let after = self.samples.partition_point(|sample| sample.at() <= at);
        let position = after.checked_sub(1)?;
        let before = self.samples.get(position)?.at();
        let reaches_to = self.samples.get(after).map_or(at, |next| next.at());
        (before == at || reaches_to.saturating_sub(before) <= GAP_SECONDS).then_some(position)
    }

    #[cfg(test)]
    pub fn kept_bytes(&self) -> usize {
        self.samples.capacity() * size_of::<Packed>() + self.cores.capacity()
    }

    pub fn cores_at(&self, at: u64) -> Vec<f32> {
        let Some(position) = self.position(at) else {
            return Vec::new();
        };
        let start = position.saturating_mul(self.stride);
        let end = start.saturating_add(self.stride).min(self.cores.len());
        self.cores
            .range(start.min(end)..end)
            .map(|&percent| f32::from(percent))
            .collect()
    }

    pub fn columns(&self, metric: Metric, window: Window, count: usize) -> Vec<Option<Column>> {
        column_series(self.points(metric, window), window, count, GAP_SECONDS)
    }

    /// Per column of the CPU graph whether its highest moment lies in one of
    /// `spans`; a height that is also reached outside them does not count.
    pub fn busy_columns(&self, window: Window, count: usize, spans: &[Window]) -> Vec<bool> {
        let outside = self.points(Metric::Cpu, window).map(|(at, value)| {
            let busy = spans.iter().any(|span| (span.from..=span.to).contains(&at));
            // Lower than any measured value: it takes no part in the peak.
            (at, if busy { -1.0 } else { value })
        });
        self.columns(Metric::Cpu, window, count)
            .into_iter()
            .zip(column_series(outside, window, count, GAP_SECONDS))
            .map(|columns| matches!(columns, (Some(all), Some(rest)) if rest.peak < all.peak))
            .collect()
    }

    fn points(&self, metric: Metric, window: Window) -> impl Iterator<Item = (u64, f32)> + '_ {
        let from = self
            .samples
            .partition_point(|sample| sample.at().saturating_add(GAP_SECONDS) < window.from);
        self.samples
            .iter()
            .skip(from)
            .map(|sample| sample.sample())
            .filter_map(move |sample| Some((sample.at, sample.value(metric)?)))
    }

    pub fn peak(&self, metric: Metric, window: Window) -> Option<(u64, f32)> {
        self.samples
            .iter()
            .map(|sample| sample.sample())
            .filter(|sample| (window.from..=window.to).contains(&sample.at))
            .filter_map(|sample| Some((sample.at, sample.value(metric)?)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The stretches in which the mean CPU use of 30 seconds was high; one
    /// ends where it then stays below for 30 seconds.
    pub fn busy_spans(&self, window: Window) -> Vec<Window> {
        let mut spans = Vec::new();
        let mut recent: VecDeque<(u64, f32)> = VecDeque::new();
        let mut sum: f32 = 0.0;
        let mut run_start = 0;
        let mut busy_since: Option<u64> = None;
        let mut below_since: Option<u64> = None;
        let mut last_at: Option<u64> = None;
        let lead = window.from.saturating_sub(BUSY_OVER_SECONDS);
        let samples = self
            .samples
            .iter()
            .map(|sample| sample.sample())
            .filter(|sample| (lead..=window.to).contains(&sample.at));
        for sample in samples {
            if last_at.is_none_or(|last| sample.at.saturating_sub(last) > GAP_SECONDS) {
                if let (Some(from), Some(last)) = (busy_since.take(), last_at) {
                    spans.push(Window {
                        from,
                        to: below_since.unwrap_or(last),
                    });
                }
                below_since = None;
                recent.clear();
                sum = 0.0;
                run_start = sample.at;
            }
            last_at = Some(sample.at);
            recent.push_back((sample.at, sample.cpu));
            sum += sample.cpu;
            while let Some(&(at, cpu)) = recent.front() {
                if at.saturating_add(BUSY_OVER_SECONDS) > sample.at {
                    break;
                }
                recent.pop_front();
                sum -= cpu;
            }
            let high = sum / recent.len().max(1) as f32 >= BUSY_PERCENT;
            match busy_since {
                None => {
                    if high && sample.at.saturating_sub(run_start) >= BUSY_COVERED_SECONDS {
                        busy_since =
                            Some(sample.at.saturating_sub(BUSY_OVER_SECONDS).max(run_start));
                    }
                }
                Some(from) if !high => {
                    let below = *below_since.get_or_insert(sample.at);
                    if sample.at.saturating_sub(below) >= BUSY_OVER_SECONDS {
                        spans.push(Window { from, to: below });
                        busy_since = None;
                        below_since = None;
                    }
                }
                Some(_) => below_since = None,
            }
        }
        if let (Some(from), Some(last)) = (busy_since, last_at) {
            spans.push(Window {
                from,
                to: below_since.unwrap_or(last),
            });
        }
        spans
            .into_iter()
            .filter(|span| span.to > window.from)
            .map(|span| Window {
                from: span.from.max(window.from),
                to: span.to,
            })
            .collect()
    }

    pub fn oldest(&self) -> Option<u64> {
        self.samples.front().map(|sample| sample.at())
    }
}

/// Mean and highest value of each of `count` equal stretches of `window`.
/// `points` are ordered by time. A stretch without a point of its own, but
/// between two that are no more than `gap` apart (or the last one and the
/// window's end), holds the one before it.
pub fn column_series(
    points: impl Iterator<Item = (u64, f32)>,
    window: Window,
    count: usize,
    gap: u64,
) -> Vec<Option<Column>> {
    let span = u128::from(window.to.saturating_sub(window.from).max(1));
    let ordered: Vec<(u64, f32)> = points.collect();
    let column_of = |at: u64| {
        let offset = u128::from(at.saturating_sub(window.from));
        let column = offset
            .saturating_mul(count as u128)
            .checked_div(span)
            .unwrap_or_default();
        (column as usize).min(count.saturating_sub(1))
    };
    let mut next = ordered.partition_point(|&(at, _)| at < window.from);
    (0..count)
        .map(|column| {
            let mut sum: f64 = 0.0;
            let mut taken: u32 = 0;
            let mut peak = f32::MIN;
            while let Some(&(at, value)) = ordered.get(next) {
                if at > window.to || column_of(at) > column {
                    break;
                }
                sum += f64::from(value);
                taken = taken.saturating_add(1);
                peak = peak.max(value);
                next = next.saturating_add(1);
            }
            if taken > 0 {
                return Some(Column {
                    mean: (sum / f64::from(taken)) as f32,
                    peak,
                });
            }
            let &(before_at, value) = ordered.get(next.checked_sub(1)?)?;
            // Nothing after it: the window's end stands for the next point.
            let after_at = ordered.get(next).map_or(window.to, |&(at, _)| at);
            (after_at.saturating_sub(before_at) <= gap).then_some(Column {
                mean: value,
                peak: value,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: u64, cpu: f32) -> Sample {
        Sample {
            at,
            cpu,
            ..Sample::default()
        }
    }

    fn filled(times: impl Iterator<Item = u64>, cpu: impl Fn(u64) -> f32) -> History {
        let mut history = History::default();
        for at in times {
            history.push(sample(at, cpu(at)), &[cpu(at), 0.0]);
        }
        history
    }

    #[test]
    fn what_is_older_than_a_day_is_dropped() {
        let history = filled((0..=KEPT_SECONDS + 100).step_by(10), |_| 1.0);
        assert_eq!(history.oldest(), Some(110));
        assert_eq!(history.cores_at(110), [1.0, 0.0]);
    }

    #[test]
    fn a_sample_comes_back_as_it_was_pushed() {
        let pushed = Sample {
            at: 1_800_000_000,
            cpu: 41.25,
            memory: 24 << 30,
            swap: 1 << 20,
            pressure: Some(12.5),
            pressure_raised: true,
            received: 2048,
            sent: 4096,
            read: 8192,
            written: 1024,
            gpu: None,
            hottest: Some(54.5),
            load: Some([2.5, 1.5, 0.5]),
        };
        let mut history = History::default();
        history.push(pushed, &[]);
        assert_eq!(history.at(pushed.at), Some(pushed));
        assert!(size_of::<Packed>() <= 48);
    }

    #[test]
    fn nothing_is_shown_in_a_gap() {
        let history = filled([100, 102, 200, 202].into_iter(), |_| 40.0);
        assert!(history.at(101).is_some());
        assert_eq!(history.at(150), None);
        assert!(history.cores_at(150).is_empty());
        assert_eq!(history.at(218), None);
        assert_eq!(history.at(99), None);
        let window = Window { from: 100, to: 200 };
        let columns = history.columns(Metric::Cpu, window, 10);
        assert!(columns[5].is_none());
        assert!(columns[0].is_some() && columns[9].is_some());
    }

    #[test]
    fn the_columns_after_a_fresh_reading_hold_it() {
        let history = filled([100].into_iter(), |_| 40.0);
        let columns = history.columns(Metric::Cpu, Window { from: 100, to: 110 }, 5);
        assert_eq!(columns[4].map(|column| column.mean), Some(40.0));
    }

    #[test]
    fn a_column_between_two_readings_holds_the_one_before() {
        let history = filled([100, 110].into_iter(), |at| at as f32);
        let columns = history.columns(Metric::Cpu, Window { from: 100, to: 110 }, 5);
        assert_eq!(columns[2].map(|column| column.mean), Some(100.0));
    }

    #[test]
    fn a_short_spike_stays_the_peak_of_a_column_of_a_day() {
        let history = filled((0..KEPT_SECONDS).step_by(2), |at| {
            if at == 40_000 {
                100.0
            } else {
                5.0
            }
        });
        let day = Window {
            from: 0,
            to: KEPT_SECONDS,
        };
        let columns = history.columns(Metric::Cpu, day, 200);
        let peaks: Vec<f32> = columns.iter().flatten().map(|column| column.peak).collect();
        assert_eq!(peaks.iter().filter(|&&peak| peak == 100.0).count(), 1);
        assert_eq!(history.peak(Metric::Cpu, day), Some((40_000, 100.0)));
    }

    #[test]
    fn a_clock_that_jumps_back_drops_what_is_ahead_of_it() {
        let mut history = filled([100, 102, 104].into_iter(), |_| 1.0);
        history.push(sample(101, 7.0), &[7.0, 0.0]);
        assert_eq!(history.at(104).map(|kept| kept.at), Some(101));
        assert_eq!(history.cores_at(101), [7.0, 0.0]);
        history.push(sample(5, 9.0), &[9.0, 0.0]);
        assert_eq!(history.oldest(), Some(5));
    }

    #[test]
    fn a_busy_span_begins_and_ends_with_the_mean_of_thirty_seconds() {
        let history = filled((0..=200).step_by(2), |at| {
            if (60..120).contains(&at) {
                100.0
            } else {
                10.0
            }
        });
        assert_eq!(
            history.busy_spans(Window { from: 0, to: 200 }),
            [Window { from: 54, to: 124 }]
        );
    }

    #[test]
    fn a_column_is_busy_when_its_highest_moment_is() {
        // A build from 300 to 500 and a short spike at 800.
        let history = filled((0..1000).step_by(2), |at| match at {
            300..500 => 90.0,
            800 => 99.0,
            _ => 10.0,
        });
        let window = Window { from: 0, to: 1000 };
        let spans = history.busy_spans(window);
        let busy = history.busy_columns(window, 10, &spans);
        assert_eq!(
            busy,
            [false, false, false, true, true, false, false, false, false, false]
        );
        // Columns of 500 s: the first peaks in the build, the second in the short spike.
        assert_eq!(history.busy_columns(window, 2, &spans), [true, false]);
    }
}
