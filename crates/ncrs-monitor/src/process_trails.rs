//! What the single processes used, kept only while the page is open.

use std::collections::{HashMap, HashSet, VecDeque};

use ncrs_ui_kit::history_graph::Column;

use crate::history::{column_series, packed_kib, Window};
use crate::program_history::{
    UseMetric, CPU_STEPS_PER_PERCENT, GAP_SECONDS, KIBIBYTE, ROUND_SECONDS,
};
use crate::programs::ProgramUse;
use crate::snapshot::TaskRow;

const TRAIL_POINTS: usize = 360;
const TRAIL_GROWTH_END: usize = 256;
const TRAIL_CPU_FROM: f32 = 0.1;
const TRAIL_MEMORY_FROM: u64 = 50 * 1024 * 1024;

/// Ten seconds of one process, packed like the rounds.
#[derive(Debug, Clone, Copy)]
struct Point {
    at: u32,
    cpu: u16,
    readings: u16,
    memory_kib: u32,
    read_kib: u32,
    written_kib: u32,
}

/// The history of single processes, only while the page is open.
#[derive(Debug, Default)]
pub struct ProcessTrails {
    since: Option<u64>,
    trails: HashMap<(u32, u64), VecDeque<Point>>,
}

impl ProcessTrails {
    pub fn push(&mut self, at: u64, tasks: &[TaskRow], cores: usize) {
        self.since = Some(self.since.map_or(at, |since| since.min(at)));
        let present: HashSet<(u32, u64)> = tasks
            .iter()
            .map(|task| (task.pid, task.start_time))
            .collect();
        self.trails.retain(|key, _| present.contains(key));
        for task in tasks {
            let usage = ProgramUse {
                cpu: task.cpu.unwrap_or(0.0) / cores.max(1) as f32,
                memory: task.resident,
                read: task.read_per_second.unwrap_or(0),
                written: task.written_per_second.unwrap_or(0),
                processes: 1,
            };
            let key = (task.pid, task.start_time);
            let is_worth_a_trail = usage.cpu >= TRAIL_CPU_FROM
                || usage.memory >= TRAIL_MEMORY_FROM
                || usage.read > 0
                || usage.written > 0;
            if !is_worth_a_trail && !self.trails.contains_key(&key) {
                continue;
            }
            let trail = self.trails.entry(key).or_default();
            // The clock was set back: what lies ahead of it now never happened.
            while trail.back().is_some_and(|point| u64::from(point.at) > at) {
                trail.pop_back();
            }
            match trail.back_mut() {
                Some(point) if at.saturating_sub(u64::from(point.at)) < ROUND_SECONDS => {
                    point.add_reading(usage);
                }
                _ => {
                    // Doubling past a full trail would hold 512 points.
                    if trail.len() == TRAIL_GROWTH_END {
                        trail.reserve_exact(TRAIL_POINTS + 1 - trail.len());
                    }
                    trail.push_back(Point::new(at, usage));
                }
            }
            while trail.len() > TRAIL_POINTS {
                trail.pop_front();
            }
        }
    }

    pub fn columns(
        &self,
        pid: u32,
        start_time: u64,
        metric: UseMetric,
        window: Window,
        count: usize,
    ) -> Vec<Option<Column>> {
        let points = self
            .trails
            .get(&(pid, start_time))
            .into_iter()
            .flatten()
            .map(|point| (u64::from(point.at), metric.of(point.usage())));
        column_series(points, window, count, GAP_SECONDS)
    }

    /// What was read or written in the window: each point's rate over the time it stands for.
    pub fn total(&self, pid: u32, start_time: u64, metric: UseMetric, window: Window) -> u64 {
        let mut points = self
            .trails
            .get(&(pid, start_time))
            .into_iter()
            .flatten()
            .skip_while(|point| u64::from(point.at) < window.from)
            .take_while(|point| u64::from(point.at) <= window.to)
            .peekable();
        let mut sum: f64 = 0.0;
        while let Some(point) = points.next() {
            let at = u64::from(point.at);
            let until_next = points.peek().map(|next| u64::from(next.at) - at);
            let covered = match until_next {
                // Longer than that, nothing was measured in between.
                Some(seconds) if seconds <= 2 * ROUND_SECONDS => seconds,
                Some(_) => ROUND_SECONDS,
                None => window.to.saturating_sub(at).min(ROUND_SECONDS),
            };
            sum += f64::from(metric.of(point.usage())) * covered as f64;
        }
        sum as u64
    }

    pub fn since(&self) -> Option<u64> {
        self.since
    }

    pub fn clear(&mut self) {
        self.since = None;
        self.trails = HashMap::new();
    }

    #[cfg(test)]
    fn kept_bytes(&self) -> usize {
        self.trails.capacity() * size_of::<((u32, u64), VecDeque<Point>)>()
            + self
                .trails
                .values()
                .map(|trail| trail.capacity() * size_of::<Point>())
                .sum::<usize>()
    }
}

impl Point {
    fn new(at: u64, usage: ProgramUse) -> Self {
        let mut point = Self {
            at: u32::try_from(at).unwrap_or(u32::MAX),
            cpu: 0,
            readings: 1,
            memory_kib: 0,
            read_kib: 0,
            written_kib: 0,
        };
        point.put(usage);
        point
    }

    fn put(&mut self, usage: ProgramUse) {
        self.cpu = (usage.cpu.clamp(0.0, 100.0) * CPU_STEPS_PER_PERCENT).round() as u16;
        self.memory_kib = packed_kib(usage.memory);
        self.read_kib = packed_kib(usage.read);
        self.written_kib = packed_kib(usage.written);
    }

    fn usage(self) -> ProgramUse {
        ProgramUse {
            cpu: f32::from(self.cpu) / CPU_STEPS_PER_PERCENT,
            memory: u64::from(self.memory_kib) * KIBIBYTE,
            read: u64::from(self.read_kib) * KIBIBYTE,
            written: u64::from(self.written_kib) * KIBIBYTE,
            processes: 1,
        }
    }

    /// The running mean of the readings that fall into one point.
    fn add_reading(&mut self, next: ProgramUse) {
        let before = u64::from(self.readings);
        self.readings = self.readings.saturating_add(1);
        let count = u64::from(self.readings);
        let mean = |old: u64, new: u64| {
            old.saturating_mul(before)
                .saturating_add(new)
                .checked_div(count)
                .unwrap_or(new)
        };
        let old = self.usage();
        self.put(ProgramUse {
            cpu: (old.cpu * before as f32 + next.cpu) / count as f32,
            memory: mean(old.memory, next.memory),
            read: mean(old.read, next.read),
            written: mean(old.written, next.written),
            processes: 1,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every process of a busy computer with a trail, the page open for more
    /// than an hour. Kept only while the page is open, on top of the day.
    #[test]
    fn the_trails_of_every_process_take_at_most_ten_megabytes() {
        let tasks: Vec<TaskRow> = (0..1_350)
            .map(|pid: u32| TaskRow {
                pid,
                resident: 1 << 30,
                ..TaskRow::default()
            })
            .collect();
        let mut trails = ProcessTrails::default();
        let points: u64 = 400;
        for number in 0..points {
            trails.push(10 * number, &tasks, 12);
        }
        assert!(trails.trails.values().all(|trail| trail.len() == 360));
        let bytes = trails.kept_bytes();
        assert!(bytes <= 10_000_000, "{bytes} bytes");
    }

    #[test]
    fn a_clock_set_back_does_not_freeze_the_trail_of_a_process() {
        let tasks = [TaskRow {
            pid: 7,
            resident: 1 << 30,
            ..TaskRow::default()
        }];
        let mut trails = ProcessTrails::default();
        trails.push(1_000, &tasks, 1);
        trails.push(500, &tasks, 1);
        let window = Window { from: 490, to: 510 };
        let columns = trails.columns(7, 0, UseMetric::Memory, window, 2);
        assert!(columns.iter().any(Option::is_some), "{columns:?}");
        assert_eq!(trails.since(), Some(500));
    }

    #[test]
    fn a_total_counts_each_rate_only_for_the_time_it_was_measured() {
        const RATE: u64 = 10 * 1024 * 1024;
        let tasks = [TaskRow {
            pid: 7,
            read_per_second: Some(RATE),
            ..TaskRow::default()
        }];
        let mut trails = ProcessTrails::default();
        for at in [100, 112, 500] {
            trails.push(at, &tasks, 1);
        }
        let day = Window { from: 0, to: 505 };
        // 12 s up to the next point, 10 s before the gap, 5 s up to the end.
        assert_eq!(trails.total(7, 0, UseMetric::Read, day), 27 * RATE);
        assert_eq!(trails.total(7, 0, UseMetric::Written, day), 0);
    }
}
