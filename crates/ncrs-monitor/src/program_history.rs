//! What the programs used over the last 24 hours, and the single processes
//! while the page is open.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use ncrs_ui_kit::history_graph::Column;

use crate::history::{column_series, packed_kib, Window, KEPT_SECONDS};
use crate::programs::{ProgramFacts, ProgramKey, ProgramUse};
use crate::snapshot::TaskRow;

const ROUND_SECONDS: u64 = 10;
/// Three rounds apart, nothing was measured in between.
const GAP_SECONDS: u64 = 3 * ROUND_SECONDS;
const KEPT_PER_METRIC: usize = 10;
/// What a program takes while it gets going is no growth.
const WARM_UP_SECONDS: u64 = 600;
/// Command lines can be megabytes long, and a day holds many of them.
const KEPT_COMMAND_BYTES: usize = 4 * 1024;
/// Of a program that works in many folders: the most used are enough to know it again.
const KEPT_FOLDERS: usize = 4;

const TRAIL_POINTS: usize = 360;
const TRAIL_GROWTH_END: usize = 256;
const TRAIL_CPU_FROM: f32 = 0.1;
const TRAIL_MEMORY_FROM: u64 = 50 * 1024 * 1024;

const CPU_STEPS_PER_PERCENT: f32 = 100.0;
const KIBIBYTE: u64 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseMetric {
    Cpu,
    Memory,
    Read,
    Written,
}

impl UseMetric {
    const ALL: [Self; 4] = [Self::Cpu, Self::Memory, Self::Read, Self::Written];

    fn of(self, usage: ProgramUse) -> f32 {
        match self {
            Self::Cpu => usage.cpu,
            Self::Memory => usage.memory as f32,
            Self::Read => usage.read as f32,
            Self::Written => usage.written as f32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Totals {
    pub cpu_mean: f32,
    pub read: u64,
    pub written: u64,
    /// `None`: the program has ended.
    pub memory: Option<u64>,
    pub growth: Growth,
    /// The time of the reading the growth counts from, where that is later than the window.
    pub growth_since: Option<u64>,
    /// Different start times within the window.
    pub runs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Growth {
    #[default]
    Unchanged,
    /// Too young to have grown.
    New,
    /// Seen starting, and not read after its warm-up.
    Unknown,
    By(i64),
}

/// One program of one round, packed: a day holds several hundred thousand.
#[derive(Debug, Clone, Copy)]
struct Kept {
    facts: u32,
    cpu: u16,
    processes: u16,
    memory_kib: u32,
    read_kib: u32,
    written_kib: u32,
}

impl Kept {
    fn pack(facts: u32, usage: ProgramUse) -> Self {
        Self {
            facts,
            cpu: (usage.cpu.clamp(0.0, 100.0) * CPU_STEPS_PER_PERCENT).round() as u16,
            processes: u16::try_from(usage.processes).unwrap_or(u16::MAX),
            memory_kib: packed_kib(usage.memory),
            read_kib: packed_kib(usage.read),
            written_kib: packed_kib(usage.written),
        }
    }

    fn usage(self) -> ProgramUse {
        ProgramUse {
            cpu: f32::from(self.cpu) / CPU_STEPS_PER_PERCENT,
            memory: u64::from(self.memory_kib) * KIBIBYTE,
            read: u64::from(self.read_kib) * KIBIBYTE,
            written: u64::from(self.written_kib) * KIBIBYTE,
            processes: u32::from(self.processes),
        }
    }
}

#[derive(Debug)]
struct Round {
    at: u64,
    covered_seconds: u32,
    programs: Box<[Kept]>,
}

/// Every distinct description is stored once, as long as a round uses it.
#[derive(Debug, Default)]
struct FactsTable {
    slots: Vec<Option<(Arc<ProgramFacts>, u32)>>,
    ids: HashMap<Arc<ProgramFacts>, u32>,
    free: Vec<u32>,
    /// Apart from the descriptions: a folder or a child count that changes
    /// must not store the command line again. Counted per description.
    commands: HashMap<Arc<str>, u32>,
}

fn kept_part(command: &str) -> &str {
    let mut end = command.len().min(KEPT_COMMAND_BYTES);
    while !command.is_char_boundary(end) {
        end -= 1;
    }
    command.get(..end).unwrap_or_default()
}

impl FactsTable {
    fn hold(&mut self, mut facts: ProgramFacts) -> u32 {
        let kept = kept_part(&facts.command);
        facts.folders.truncate(KEPT_FOLDERS);
        if let Some(detail) = &mut facts.detail {
            detail.truncate(kept_part(detail).len());
        }
        facts.command = match self.commands.get_key_value(kept) {
            Some((stored, _)) => Arc::clone(stored),
            None => kept.into(),
        };
        if let Some(&id) = self.ids.get(&facts) {
            if let Some(Some((_, uses))) = self.slots.get_mut(id as usize) {
                *uses = uses.saturating_add(1);
            }
            return id;
        }
        let uses = self.commands.entry(Arc::clone(&facts.command)).or_default();
        *uses = uses.saturating_add(1);
        let shared = Arc::new(facts);
        let slot = Some((Arc::clone(&shared), 1));
        let id = match self.free.pop() {
            Some(id) => {
                if let Some(empty) = self.slots.get_mut(id as usize) {
                    *empty = slot;
                }
                id
            }
            None => {
                self.slots.push(slot);
                u32::try_from(self.slots.len() - 1).unwrap_or(u32::MAX)
            }
        };
        self.ids.insert(shared, id);
        id
    }

    fn release(&mut self, id: u32) {
        let Some(slot) = self.slots.get_mut(id as usize) else {
            return;
        };
        let Some((facts, uses)) = slot.as_mut() else {
            return;
        };
        *uses = uses.saturating_sub(1);
        if *uses == 0 {
            self.ids.remove(facts);
            if let Some(held) = self.commands.get_mut(&facts.command) {
                *held = held.saturating_sub(1);
                if *held == 0 {
                    self.commands.remove(&facts.command);
                }
            }
            *slot = None;
            self.free.push(id);
        }
    }

    fn get(&self, id: u32) -> Option<&ProgramFacts> {
        let (facts, _) = self.slots.get(id as usize)?.as_ref()?;
        Some(facts)
    }
}

#[derive(Debug, Default)]
pub struct ProgramHistory {
    rounds: VecDeque<Round>,
    facts: FactsTable,
    /// Every program of the latest round, kept or not.
    running: HashSet<ProgramKey>,
}

struct Sum<'a> {
    facts: &'a ProgramFacts,
    cpu_seconds: f64,
    read: u64,
    written: u64,
    first_at: u64,
    first_memory: u64,
    /// The first reading after the warm-up.
    settled: Option<(u64, u64)>,
    last_memory: u64,
    last_round: u64,
    earliest_start: Option<u64>,
    starts: HashSet<u64>,
}

impl ProgramHistory {
    /// Keeps the ten largest of each metric.
    pub fn push(
        &mut self,
        at: u64,
        covered_seconds: u32,
        programs: Vec<(ProgramFacts, ProgramUse)>,
    ) {
        // The clock was set back: what lies ahead of it now never happened.
        while self.rounds.back().is_some_and(|last| last.at >= at) {
            let round = self.rounds.pop_back();
            self.release(round);
        }
        self.running = programs.iter().map(|(facts, _)| facts.key()).collect();
        let mut chosen = HashSet::new();
        for metric in UseMetric::ALL {
            let mut ranked: Vec<(usize, f32)> = programs
                .iter()
                .enumerate()
                .map(|(position, (_, usage))| (position, metric.of(*usage)))
                .filter(|&(_, value)| value > 0.0)
                .collect();
            ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
            chosen.extend(
                ranked
                    .iter()
                    .take(KEPT_PER_METRIC)
                    .map(|&(position, _)| position),
            );
        }
        let kept: Box<[Kept]> = programs
            .into_iter()
            .enumerate()
            .filter(|(position, _)| chosen.contains(position))
            .map(|(_, (facts, usage))| Kept::pack(self.facts.hold(facts), usage))
            .collect();
        self.rounds.push_back(Round {
            at,
            covered_seconds,
            programs: kept,
        });
        while self
            .rounds
            .front()
            .is_some_and(|first| first.at.saturating_add(KEPT_SECONDS) <= at)
        {
            let round = self.rounds.pop_front();
            self.release(round);
        }
    }

    fn release(&mut self, round: Option<Round>) {
        for kept in round.iter().flat_map(|gone| gone.programs.iter()) {
            self.facts.release(kept.facts);
        }
    }

    pub fn at(&self, at: u64) -> Vec<(&ProgramFacts, ProgramUse)> {
        let after = self.rounds.partition_point(|round| round.at <= at);
        let Some(round) = after
            .checked_sub(1)
            .and_then(|position| self.rounds.get(position))
        else {
            return Vec::new();
        };
        let reaches_to = self.rounds.get(after).map_or(at, |next| next.at);
        if round.at != at && reaches_to.saturating_sub(round.at) > GAP_SECONDS {
            return Vec::new();
        }
        round
            .programs
            .iter()
            .filter_map(|kept| Some((self.facts.get(kept.facts)?, kept.usage())))
            .collect()
    }

    pub fn columns(
        &self,
        key: &ProgramKey,
        metric: UseMetric,
        window: Window,
        count: usize,
    ) -> Vec<Option<Column>> {
        self.columns_of(&[key], metric, window, count)
            .pop()
            .unwrap_or_default()
    }

    /// The columns of several programs from one pass over the rounds, in the
    /// order of `keys`.
    pub fn columns_of(
        &self,
        keys: &[&ProgramKey],
        metric: UseMetric,
        window: Window,
        count: usize,
    ) -> Vec<Vec<Option<Column>>> {
        let wanted: HashMap<u32, usize> = self
            .facts
            .ids
            .iter()
            .filter_map(|(facts, &id)| {
                let position = keys
                    .iter()
                    .position(|key| key.name == facts.name && key.is_system == facts.is_system)?;
                Some((id, position))
            })
            .collect();
        let first = self
            .rounds
            .partition_point(|round| round.at.saturating_add(GAP_SECONDS) < window.from);
        // One round past the window, to see whether the last one reaches its end.
        let end = self
            .rounds
            .partition_point(|round| round.at <= window.to)
            .saturating_add(1)
            .min(self.rounds.len());
        let mut points: Vec<Vec<(u64, f32)>> = vec![Vec::new(); keys.len()];
        for round in self.rounds.range(first.min(end)..end) {
            for series in &mut points {
                series.push((round.at, 0.0));
            }
            for kept in round.programs.iter() {
                let value = wanted
                    .get(&kept.facts)
                    .and_then(|&position| points.get_mut(position))
                    .and_then(|series| series.last_mut());
                if let Some((_, sum)) = value {
                    *sum += metric.of(kept.usage());
                }
            }
        }
        // Only the largest are kept per round: a round without a program says nothing about
        // the memory it held then, so it must not count as none.
        if metric == UseMetric::Memory {
            for series in &mut points {
                series.retain(|&(_, held)| held > 0.0);
            }
        }
        points
            .into_iter()
            .map(|series| column_series(series.into_iter(), window, count, GAP_SECONDS))
            .collect()
    }

    pub fn totals(&self, window: Window) -> Vec<(&ProgramFacts, Totals)> {
        self.totals_where(window, |_| true)
    }

    pub fn totals_of(&self, key: &ProgramKey, window: Window) -> Option<Totals> {
        self.totals_where(window, |kept| {
            kept.name == key.name && kept.is_system == key.is_system
        })
        .pop()
        .map(|(_, totals)| totals)
    }

    fn totals_where(
        &self,
        window: Window,
        wanted: impl Fn(&ProgramFacts) -> bool,
    ) -> Vec<(&ProgramFacts, Totals)> {
        let mut awake_seconds: u64 = 0;
        let mut last_round = 0;
        let mut sums: HashMap<(&str, bool), Sum<'_>> = HashMap::new();
        for round in self
            .rounds
            .iter()
            .filter(|round| (window.from..=window.to).contains(&round.at))
        {
            let covered = u64::from(round.covered_seconds);
            awake_seconds = awake_seconds.saturating_add(covered);
            last_round = round.at;
            for kept in round.programs.iter() {
                let Some(facts) = self.facts.get(kept.facts).filter(|facts| wanted(facts)) else {
                    continue;
                };
                let usage = kept.usage();
                let key = (facts.name.as_str(), facts.is_system);
                let sum = sums.entry(key).or_insert_with(|| Sum {
                    facts,
                    cpu_seconds: 0.0,
                    read: 0,
                    written: 0,
                    first_at: round.at,
                    first_memory: usage.memory,
                    settled: None,
                    last_memory: usage.memory,
                    last_round: round.at,
                    earliest_start: None,
                    starts: HashSet::new(),
                });
                sum.facts = facts;
                // Started after it was last seen: growth counts for the run that is on.
                if facts.known_since > sum.last_round {
                    sum.first_at = round.at;
                    sum.first_memory = usage.memory;
                    sum.settled = None;
                    sum.earliest_start = None;
                }
                sum.cpu_seconds += f64::from(usage.cpu) * covered as f64;
                sum.read = sum.read.saturating_add(usage.read.saturating_mul(covered));
                sum.written = sum
                    .written
                    .saturating_add(usage.written.saturating_mul(covered));
                sum.last_memory = usage.memory;
                sum.last_round = round.at;
                sum.earliest_start = [sum.earliest_start, Some(facts.known_since)]
                    .into_iter()
                    .flatten()
                    .filter(|&start| start > 0)
                    .min();
                if sum.settled.is_none()
                    && sum
                        .earliest_start
                        .is_some_and(|start| round.at >= start.saturating_add(WARM_UP_SECONDS))
                {
                    sum.settled = Some((round.at, usage.memory));
                }
                sum.starts.insert(facts.start_time);
            }
        }
        let recorded_from = self.rounds.front().map_or(u64::MAX, |round| {
            round.at.saturating_sub(u64::from(round.covered_seconds))
        });
        sums.into_values()
            .map(|sum| {
                let start = sum.earliest_start;
                let young = start.is_some_and(|at| window.to.saturating_sub(at) < WARM_UP_SECONDS);
                // Only a start somebody saw has a warm-up to leave out.
                let seen_starting =
                    start.is_some_and(|at| at >= window.from && at >= recorded_from);
                let base = if seen_starting {
                    sum.settled
                } else {
                    Some((sum.first_at, sum.first_memory))
                };
                let (growth, growth_since) = match base {
                    _ if young => (Growth::New, None),
                    None => (Growth::Unknown, None),
                    Some((at, held)) => {
                        let growth = match sum.last_memory as i64 - held as i64 {
                            0 => Growth::Unchanged,
                            by => Growth::By(by),
                        };
                        let later = at > window.from.saturating_add(GAP_SECONDS);
                        (growth, later.then_some(at))
                    }
                };
                let totals = Totals {
                    cpu_mean: (sum.cpu_seconds / awake_seconds.max(1) as f64) as f32,
                    read: sum.read,
                    written: sum.written,
                    memory: (sum.last_round == last_round
                        || self.running.contains(&sum.facts.key()))
                    .then_some(sum.last_memory),
                    growth,
                    growth_since,
                    runs: u32::try_from(sum.starts.len()).unwrap_or(u32::MAX),
                };
                (sum.facts, totals)
            })
            .collect()
    }

    /// Without the descriptions, of which there is one per program.
    #[cfg(test)]
    fn kept_bytes(&self) -> usize {
        self.rounds.capacity() * size_of::<Round>()
            + self
                .rounds
                .iter()
                .map(|round| size_of_val(&*round.programs))
                .sum::<usize>()
    }

    #[cfg(test)]
    fn facts_kept(&self) -> usize {
        self.facts.ids.len()
    }
}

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
    use crate::history::{History, Sample};

    const DAY: Window = Window {
        from: 1_000,
        to: 1_000 + KEPT_SECONDS,
    };

    fn facts(name: &str, pid: u32, start_time: u64) -> ProgramFacts {
        ProgramFacts {
            name: name.to_owned(),
            detail: None,
            folders: Vec::new(),
            children: None,
            service: None,
            is_system: false,
            user: "marc".to_owned(),
            command: name.into(),
            program: None,
            pid,
            start_time,
            known_since: start_time,
        }
    }

    fn usage(cpu: f32, memory: u64, read: u64) -> ProgramUse {
        ProgramUse {
            cpu,
            memory,
            read,
            written: 2 * read,
            processes: 1,
        }
    }

    fn of<'a>(totals: &'a [(&ProgramFacts, Totals)], name: &str) -> &'a Totals {
        &totals
            .iter()
            .find(|(facts, _)| facts.name == name)
            .unwrap()
            .1
    }

    #[test]
    fn a_program_that_ran_thirty_seconds_and_ended_is_summed_over_the_day() {
        let mut history = ProgramHistory::default();
        let editor = facts("editor", 1, 10);
        let rounds: std::ops::Range<u64> = 0..10;
        for round in rounds {
            let mut programs = vec![(editor.clone(), usage(1.0, 4096, 0))];
            if (2..5).contains(&round) {
                programs.push((facts("build", 2, 1_015), usage(50.0, 8192, 2048)));
            }
            history.push(1_010 + 10 * round, 10, programs);
        }
        let totals = history.totals(DAY);
        let build = of(&totals, "build");
        assert_eq!(build.cpu_mean, 15.0);
        assert_eq!(build.read, 2048 * 30);
        assert_eq!(build.written, 4096 * 30);
        assert_eq!(build.memory, None);
        assert_eq!(build.growth, Growth::Unknown);
        assert_eq!(build.runs, 1);
        assert_eq!(of(&totals, "editor").memory, Some(4096));
    }

    #[test]
    fn a_program_from_before_the_window_grew_by_the_difference() {
        let mut history = ProgramHistory::default();
        history.push(1_010, 10, vec![(facts("a", 1, 10), usage(1.0, 4096, 0))]);
        history.push(1_020, 10, vec![(facts("a", 1, 10), usage(1.0, 10_240, 0))]);
        let totals = history.totals(DAY);
        assert_eq!(of(&totals, "a").growth, Growth::By(6144));
    }

    #[test]
    fn a_program_that_ran_again_grows_by_the_run_that_is_on() {
        let mut history = ProgramHistory::default();
        history.push(1_010, 10, vec![(facts("a", 1, 10), usage(1.0, 9 << 20, 0))]);
        history.push(
            5_000,
            10,
            vec![(facts("a", 2, 4_900), usage(1.0, 1 << 20, 0))],
        );
        assert_eq!(
            of(&history.totals(window_to(5_000)), "a").growth,
            Growth::New
        );
        history.push(
            5_600,
            10,
            vec![(facts("a", 2, 4_900), usage(1.0, 3 << 20, 0))],
        );
        history.push(
            6_000,
            10,
            vec![(facts("a", 2, 4_900), usage(1.0, 8 << 20, 0))],
        );
        let grown = history.totals(window_to(6_000));
        assert_eq!(of(&grown, "a").growth, Growth::By(5 << 20));
    }

    fn window_to(to: u64) -> Window {
        Window { from: 1_000, to }
    }

    /// One reading every ten minutes from 09:00 on, of a program started at `started`.
    fn grown(started: u64, held: &[(u64, u64)]) -> Totals {
        let mut history = ProgramHistory::default();
        history.push(1_010, 10, vec![(facts("other", 9, 1), usage(1.0, 1, 0))]);
        for &(at, memory) in held {
            history.push(
                at,
                10,
                vec![(facts("a", 1, started), usage(1.0, memory, 0))],
            );
        }
        *of(&history.totals(DAY), "a")
    }

    #[test]
    fn only_a_program_younger_than_ten_minutes_is_new() {
        let started = DAY.to - 599;
        let totals = grown(started, &[(DAY.to - 500, 4096), (DAY.to, 8192)]);
        assert_eq!(totals.growth, Growth::New);
    }

    #[test]
    fn a_program_started_this_morning_has_grown_from_after_its_warm_up() {
        let readings = [(5_010, 1 << 20), (5_600, 4 << 20), (50_000, 6 << 20)];
        let totals = grown(5_000, &readings);
        assert_eq!(totals.growth, Growth::By(2 << 20));
        assert_eq!(totals.growth_since, Some(5_600));
    }

    #[test]
    fn what_a_program_takes_while_it_gets_going_is_no_growth() {
        let totals = grown(
            5_000,
            &[(5_010, 1 << 20), (5_600, 4 << 20), (50_000, 4 << 20)],
        );
        assert_eq!(totals.growth, Growth::Unchanged);
    }

    #[test]
    fn a_program_started_before_the_recording_grew_from_its_first_reading() {
        let totals = grown(1_005, &[(5_000, 1 << 20), (50_000, 3 << 20)]);
        assert_eq!(totals.growth, Growth::By(2 << 20));
        assert_eq!(totals.growth_since, Some(5_000));
        let from_the_start = grown(500, &[(1_020, 1 << 20), (50_000, 3 << 20)]);
        assert_eq!(from_the_start.growth_since, None);
    }

    #[test]
    fn every_start_time_is_a_run() {
        let mut history = ProgramHistory::default();
        history.push(1_010, 10, vec![(facts("a", 1, 1_001), usage(1.0, 1024, 0))]);
        history.push(1_020, 10, vec![(facts("a", 2, 1_011), usage(1.0, 1024, 0))]);
        assert_eq!(of(&history.totals(DAY), "a").runs, 2);
    }

    #[test]
    fn a_program_that_still_runs_keeps_its_memory_when_it_leaves_the_largest() {
        let mut history = ProgramHistory::default();
        history.push(1_010, 10, vec![(facts("a", 1, 10), usage(1.0, 1024, 0))]);
        history.push(1_020, 10, vec![(facts("a", 1, 10), usage(0.0, 0, 0))]);
        assert_eq!(of(&history.totals(DAY), "a").memory, Some(1024));
        history.push(1_030, 10, vec![(facts("a", 2, 20), usage(0.0, 0, 0))]);
        assert_eq!(of(&history.totals(DAY), "a").memory, Some(1024));
        history.push(1_040, 10, Vec::new());
        assert_eq!(of(&history.totals(DAY), "a").memory, None);
    }

    #[test]
    fn columns_of_several_programs_come_in_the_order_asked_for() {
        let mut history = ProgramHistory::default();
        history.push(
            1_000,
            10,
            vec![
                (facts("a", 1, 1), usage(10.0, 1024, 0)),
                (facts("b", 2, 2), usage(20.0, 1024, 0)),
            ],
        );
        let window = Window {
            from: 1_000,
            to: 1_010,
        };
        let asked = ["b", "gone", "a"].map(|name| facts(name, 0, 0).key());
        let columns = history.columns_of(&asked.each_ref(), UseMetric::Cpu, window, 1);
        let means: Vec<Option<f32>> = columns
            .iter()
            .map(|series| series[0].map(|column| column.mean))
            .collect();
        assert_eq!(means, [Some(20.0), Some(0.0), Some(10.0)]);
    }

    #[test]
    fn a_day_takes_at_most_ten_megabytes() {
        let mut machine = History::default();
        for at in (0..KEPT_SECONDS).step_by(2) {
            let sample = Sample {
                at,
                ..Sample::default()
            };
            machine.push(sample, &[0.0; 12]);
        }
        let mut programs = ProgramHistory::default();
        // Ten lead by CPU, ten by memory and five by reading: all are kept.
        let listed: u32 = 25;
        let round: Vec<_> = (0..listed)
            .map(|index| {
                let cpu = if index >= 15 { 50.0 } else { 1.0 };
                let memory = if index < 10 { 1 << 30 } else { 1 << 20 };
                let read = if (10..15).contains(&index) { 4096 } else { 0 };
                (
                    facts(&format!("program-{index}"), index, 1),
                    usage(cpu, memory, read),
                )
            })
            .collect();
        for number in 0..8_640 {
            programs.push(10 * number, 10, round.clone());
        }
        assert!(programs.rounds.iter().all(|kept| kept.programs.len() == 25));
        let bytes = machine.kept_bytes() + programs.kept_bytes();
        assert!(bytes <= 10_000_000, "{bytes} bytes");
    }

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
    fn a_new_folder_does_not_store_the_command_line_again() {
        let mut history = ProgramHistory::default();
        let mut long = facts("a", 1, 1);
        long.command = "\u{e4}".repeat(3 * KEPT_COMMAND_BYTES).into();
        long.detail = Some("\u{e4}".repeat(3 * KEPT_COMMAND_BYTES));
        let mut moved = long.clone();
        moved.folders = vec!["/work".into()];
        history.push(10, 10, vec![(long, usage(1.0, 1, 0))]);
        history.push(20, 10, vec![(moved, usage(1.0, 1, 0))]);
        let first = Arc::clone(&history.at(10)[0].0.command);
        assert!(Arc::ptr_eq(&first, &history.at(20)[0].0.command));
        assert_eq!(first.len(), KEPT_COMMAND_BYTES);
        let detail = history.at(10)[0].0.detail.as_ref().map(String::len);
        assert_eq!(detail, Some(KEPT_COMMAND_BYTES));
        history.push(20 + KEPT_SECONDS, 10, Vec::new());
        assert!(history.facts.commands.is_empty());
    }

    #[test]
    fn descriptions_nobody_uses_are_forgotten() {
        let mut history = ProgramHistory::default();
        history.push(10, 10, vec![(facts("old", 1, 1), usage(1.0, 1, 0))]);
        history.push(20, 10, vec![(facts("new", 2, 2), usage(1.0, 1, 0))]);
        assert_eq!(history.facts_kept(), 2);
        history.push(
            10 + KEPT_SECONDS,
            10,
            vec![(facts("new", 2, 2), usage(1.0, 1, 0))],
        );
        assert_eq!(history.facts_kept(), 1);
    }
}
