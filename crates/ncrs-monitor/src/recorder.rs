//! Measures on its own thread, also while the page is closed, so that what
//! happened before it was opened can still be seen.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::copying::ROUNDS;
use crate::drives::{disk_rate, DriveDepth, DriveMeasurer, DriveProbe};
use crate::history::{History, Sample};
use crate::process_trails::ProcessTrails;
use crate::program_history::ProgramHistory;
use crate::programs::{group_programs, Program, ProgramFacts, ProgramKey, ProgramUse};
use crate::sampler::{Basics, Sampler};
use crate::snapshot::{DiskRate, DriveRow, NetworkRow, SensorRow, Snapshot, TaskRow};
use crate::status::{is_loopback, BADGE_SECONDS};

const BACKGROUND_STEP: Duration = Duration::from_secs(2);
const BACKGROUND_TASKS_EVERY: Duration = Duration::from_secs(10);
const BACKGROUND_SENSORS_EVERY: Duration = Duration::from_secs(60);
const OPEN_SLOW_EVERY: Duration = Duration::from_secs(10);
const PROGRAMS_EVERY: Duration = Duration::from_secs(10);
/// A wake-up this much early still counts.
const EARLY: Duration = Duration::from_millis(500);
/// CPU use needs two readings, at least 200 ms apart.
const SECOND_MEASUREMENT_AFTER: Duration = Duration::from_millis(300);
const DRIVE_RATE_HOLDS: Duration = Duration::from_secs(10);
const ROUND_SECONDS: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    Off,
    Background,
    Open(Duration),
}

impl Pace {
    fn step(self) -> Option<Duration> {
        match self {
            Self::Off => None,
            Self::Background => Some(BACKGROUND_STEP),
            Self::Open(every) => Some(every),
        }
    }

    fn is_open(self) -> bool {
        matches!(self, Self::Open(_))
    }
}

/// How much of the history stays in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Keep {
    Nothing,
    /// The stretch the history in the badge draws.
    Badge,
    Day,
}

#[derive(Debug, Default)]
pub struct Recording {
    pub history: History,
    pub programs: ProgramHistory,
    pub trails: ProcessTrails,
    pub latest: Option<Snapshot>,
    /// The programs of `latest.tasks`; their `members` are positions in it.
    pub grouped: Vec<Program>,
    /// Percent of the processor no listed program accounts for, smoothed so
    /// that it does not flicker.
    pub unlisted_cpu: Option<f32>,
    pub drives: Vec<DriveRow>,
    /// The last drive measurements, the latest last; only while the page is open.
    pub drive_rounds: VecDeque<Vec<DriveRow>>,
    /// Counts every measurement.
    pub round: u64,
    /// How often the page was closed; a drive run of an earlier opening is dropped.
    pub closings: u64,
    pub failure: Option<String>,
}

#[derive(Debug)]
enum Command {
    Set(Pace, Keep),
    MeasureNow,
}

/// Holds the thread; dropping it ends the thread.
#[derive(Debug)]
pub struct Recorder {
    commands: Sender<Command>,
    shared: Arc<Mutex<Recording>>,
}

impl Recorder {
    pub fn spawn(probe: Arc<dyn DriveProbe>) -> std::io::Result<Self> {
        let (commands, inbox) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Recording::default()));
        let written = Arc::clone(&shared);
        thread::Builder::new()
            .name("monitor-recorder".to_owned())
            .spawn(move || Worker::new(written, probe).run(&inbox))?;
        Ok(Self { commands, shared })
    }

    pub fn set(&self, pace: Pace, keep: Keep) {
        // Fails only when the thread is gone, and then nothing is measured.
        let _ = self.commands.send(Command::Set(pace, keep));
    }

    pub fn measure_now(&self) {
        let _ = self.commands.send(Command::MeasureNow);
    }

    /// Measurements taken so far.
    pub fn round(&self) -> u64 {
        self.shared()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .round
    }

    pub fn shared(&self) -> Arc<Mutex<Recording>> {
        Arc::clone(&self.shared)
    }

    /// Without a thread: tests and pictures write the measurements themselves.
    pub fn detached() -> Self {
        let (commands, _) = mpsc::channel();
        Self {
            commands,
            shared: Arc::default(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a step measures besides the basic values and the drive IO, which are
/// due at every step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Due {
    tasks: bool,
    sensors: bool,
    drive_sizes: bool,
    program_round: bool,
}

/// When each kind was last due, as time since the thread started.
#[derive(Debug, Default)]
struct Schedule {
    tasks: Option<Duration>,
    sensors: Option<Duration>,
    drive_sizes: Option<Duration>,
    program_round: Option<Duration>,
}

impl Schedule {
    fn due(&mut self, pace: Pace, now: Duration) -> Due {
        let take = |last: &mut Option<Duration>, every: Duration| {
            let due = last.is_none_or(|at| now.saturating_add(EARLY) >= at.saturating_add(every));
            if due {
                *last = Some(now);
            }
            due
        };
        match pace {
            Pace::Off => Due::default(),
            Pace::Background => Due {
                tasks: take(&mut self.tasks, BACKGROUND_TASKS_EVERY),
                sensors: take(&mut self.sensors, BACKGROUND_SENSORS_EVERY),
                drive_sizes: false,
                program_round: take(&mut self.program_round, PROGRAMS_EVERY),
            },
            Pace::Open(_) => Due {
                tasks: take(&mut self.tasks, Duration::ZERO),
                sensors: take(&mut self.sensors, OPEN_SLOW_EVERY),
                drive_sizes: take(&mut self.drive_sizes, OPEN_SLOW_EVERY),
                program_round: take(&mut self.program_round, PROGRAMS_EVERY),
            },
        }
    }

    /// The page has just opened: everything it shows is wanted now.
    fn open_page(&mut self) {
        self.tasks = None;
        self.sensors = None;
        self.drive_sizes = None;
    }
}

#[derive(Debug)]
struct Summed {
    facts: ProgramFacts,
    usage: ProgramUse,
    present: u32,
}

/// The task measurements of one round, averaged per program.
#[derive(Debug, Default)]
struct ProgramRound {
    measurements: u32,
    programs: HashMap<ProgramKey, Summed>,
}

impl ProgramRound {
    fn add(&mut self, programs: &[Program]) {
        self.measurements = self.measurements.saturating_add(1);
        for program in programs {
            let summed = self
                .programs
                .entry(program.facts.key())
                .or_insert_with(|| Summed {
                    facts: program.facts.clone(),
                    usage: ProgramUse::default(),
                    present: 0,
                });
            summed.facts.clone_from(&program.facts);
            summed.present = summed.present.saturating_add(1);
            summed.usage.cpu += program.usage.cpu;
            summed.usage.memory = summed.usage.memory.saturating_add(program.usage.memory);
            summed.usage.read = summed.usage.read.saturating_add(program.usage.read);
            summed.usage.written = summed.usage.written.saturating_add(program.usage.written);
            summed.usage.processes = summed.usage.processes.max(program.usage.processes);
        }
    }

    /// Rates are averaged over the whole round, memory over the measurements
    /// the program was there for.
    fn take(&mut self) -> Vec<(ProgramFacts, ProgramUse)> {
        let measurements = std::mem::take(&mut self.measurements).max(1);
        std::mem::take(&mut self.programs)
            .into_values()
            .map(|summed| {
                let usage = ProgramUse {
                    cpu: summed.usage.cpu / measurements as f32,
                    memory: share(summed.usage.memory, summed.present),
                    read: share(summed.usage.read, measurements),
                    written: share(summed.usage.written, measurements),
                    processes: summed.usage.processes,
                };
                (summed.facts, usage)
            })
            .collect()
    }
}

/// What all interfaces but the loopback move together; `None` where none was measured.
pub fn traffic_of(networks: &[NetworkRow], rate: fn(&NetworkRow) -> Option<u64>) -> Option<u64> {
    networks
        .iter()
        .filter(|network| !is_loopback(&network.name))
        .filter_map(rate)
        .reduce(u64::saturating_add)
}

fn share(sum: u64, over: u32) -> u64 {
    sum.checked_div(u64::from(over)).unwrap_or_default()
}

/// The processes and the programs they make up.
type ProcessMeasurement = (Vec<TaskRow>, Vec<Program>);

struct Measurement {
    at: u64,
    basics: Basics,
    tasks: Option<ProcessMeasurement>,
    sensors: Option<Vec<SensorRow>>,
    disk: Option<DiskRate>,
}

impl Recording {
    /// What a drive run measured that started after `closings` closings.
    fn take_drives(&mut self, rows: Vec<DriveRow>, closings: u64) {
        if rows.is_empty() || closings != self.closings {
            return;
        }
        self.drive_rounds.push_back(rows.clone());
        while self.drive_rounds.len() > ROUNDS {
            self.drive_rounds.pop_front();
        }
        self.drives = rows;
        self.round = self.round.saturating_add(1);
    }

    fn take_measurement(&mut self, measured: Measurement, keep: Keep, open: bool) {
        let Measurement {
            at,
            basics,
            tasks,
            sensors,
            disk,
        } = measured;
        let latest = self.latest.get_or_insert_with(Snapshot::default);
        if let Some(measured_sensors) = sensors {
            latest.sensors = measured_sensors;
        }
        if let Some((rows, grouped)) = tasks {
            if open {
                let cores = basics.cpu.cores;
                self.trails.push(at, &rows, cores);
            }
            latest.tasks = rows;
            self.grouped = grouped;
            if let Some(total) = basics.cpu.percent {
                let now = total - listed_cpu(&self.grouped);
                self.unlisted_cpu = Some(
                    self.unlisted_cpu
                        .map_or(now, |before| before + (now - before) * UNLISTED_STEP),
                );
            }
        }
        if let (true, Some(cpu)) = (keep != Keep::Nothing, basics.cpu.percent) {
            let sum = |rate: fn(&NetworkRow) -> Option<u64>| {
                traffic_of(&basics.networks, rate).unwrap_or_default()
            };
            let sample = Sample {
                at,
                cpu,
                memory: basics.memory.used,
                swap: basics.swap.used,
                pressure: basics.pressure.map(|pressure| pressure.percent),
                pressure_raised: basics.pressure.is_some_and(|pressure| pressure.raised),
                received: sum(|network| network.received_per_second),
                sent: sum(|network| network.transmitted_per_second),
                read: disk.map_or(0, |rate| rate.read),
                written: disk.map_or(0, |rate| rate.written),
                gpu: basics.gpu_percent,
                hottest: latest
                    .sensors
                    .iter()
                    .map(|sensor| sensor.celsius)
                    .max_by(f32::total_cmp),
                load: basics
                    .load
                    .map(|load| [load.one as f32, load.five as f32, load.fifteen as f32]),
            };
            self.history.push(sample, &basics.cpu.per_core);
            if keep == Keep::Badge {
                self.history.forget_before(at.saturating_sub(BADGE_SECONDS));
            }
        }
        latest.host = Some(basics.host);
        latest.cpu = Some(basics.cpu);
        latest.memory = Some(basics.memory);
        latest.swap = Some(basics.swap);
        latest.load = basics.load;
        latest.networks = basics.networks;
        latest.pressure = basics.pressure;
        latest.gpu_percent = basics.gpu_percent;
        latest.disk = disk;
        self.failure = None;
        self.round = self.round.saturating_add(1);
    }
}

/// How much of a new reading the smoothed figure takes over.
const UNLISTED_STEP: f32 = 0.2;

fn listed_cpu(programs: &[Program]) -> f32 {
    programs.iter().map(|program| program.usage.cpu).sum()
}

impl Recording {
    /// One finished measurement of `at`, for tests and pictures.
    pub fn of(snapshot: Snapshot, drives: Vec<DriveRow>, at: u64) -> Self {
        let cpu = snapshot.cpu.as_ref();
        let grouped = group_programs(&snapshot.tasks, cpu.map_or(1, |seen| seen.cores));
        let traffic = |rate: fn(&NetworkRow) -> Option<u64>| {
            traffic_of(&snapshot.networks, rate).unwrap_or_default()
        };
        let mut recording = Self::default();
        recording.history.push(
            Sample {
                received: traffic(|network| network.received_per_second),
                sent: traffic(|network| network.transmitted_per_second),
                read: snapshot.disk.map_or(0, |rate| rate.read),
                written: snapshot.disk.map_or(0, |rate| rate.written),
                at,
                cpu: cpu.and_then(|seen| seen.percent).unwrap_or_default(),
                memory: snapshot.memory.map_or(0, |memory| memory.used),
                ..Sample::default()
            },
            &[],
        );
        let round = grouped
            .iter()
            .map(|program| (program.facts.clone(), program.usage))
            .collect();
        recording
            .programs
            .push(at, u32::try_from(ROUND_SECONDS).unwrap_or(1), round);
        recording.unlisted_cpu = cpu
            .and_then(|seen| seen.percent)
            .map(|total| total - listed_cpu(&grouped));
        recording.grouped = grouped;
        recording.latest = Some(snapshot);
        recording.drives = drives;
        recording
    }
}

struct Worker {
    shared: Arc<Mutex<Recording>>,
    drives: DriveMeasurer,
    /// Written by the drive thread, with the time it came back.
    disk: Arc<Mutex<Option<(Instant, DiskRate)>>>,
    sampler: Option<Sampler>,
    pace: Pace,
    keep: Keep,
    started: Instant,
    schedule: Schedule,
    round: ProgramRound,
    round_taken_at: Option<u64>,
    second_measurement_pending: bool,
}

impl Worker {
    fn new(shared: Arc<Mutex<Recording>>, probe: Arc<dyn DriveProbe>) -> Self {
        Self {
            shared,
            drives: DriveMeasurer::new(probe),
            disk: Arc::default(),
            sampler: None,
            pace: Pace::Off,
            keep: Keep::Nothing,
            started: Instant::now(),
            schedule: Schedule::default(),
            round: ProgramRound::default(),
            round_taken_at: None,
            second_measurement_pending: false,
        }
    }

    fn run(mut self, inbox: &Receiver<Command>) {
        let mut next: Option<Instant> = None;
        loop {
            let received = match next {
                Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => inbox
                    .recv()
                    .map_err(|_closed| RecvTimeoutError::Disconnected),
            };
            match received {
                Ok(Command::Set(pace, keep)) => next = self.apply(pace, keep, next),
                Ok(Command::MeasureNow) => next = self.pace.step().map(|_| Instant::now()),
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    self.measure();
                    let step = if std::mem::take(&mut self.second_measurement_pending) {
                        Some(SECOND_MEASUREMENT_AFTER)
                    } else {
                        self.pace.step()
                    };
                    let now = Instant::now();
                    next = step.map(|pause| {
                        next.and_then(|at| at.checked_add(pause))
                            .filter(|at| *at > now)
                            .unwrap_or_else(|| now + pause)
                    });
                }
            }
        }
    }

    /// Returns when to measure next.
    fn apply(&mut self, pace: Pace, keep: Keep, next: Option<Instant>) -> Option<Instant> {
        if keep < self.keep {
            let mut recording = lock(&self.shared);
            recording.programs = ProgramHistory::default();
            match recording.history.newest().filter(|_| keep == Keep::Badge) {
                Some(newest) => {
                    let from = newest.saturating_sub(BADGE_SECONDS);
                    recording.history.forget_before(from);
                }
                None => recording.history = History::default(),
            }
        }
        self.keep = keep;
        let before = std::mem::replace(&mut self.pace, pace);
        if before == pace {
            return next;
        }
        if before.is_open() && !pace.is_open() {
            let mut recording = lock(&self.shared);
            recording.trails.clear();
            recording.drives.clear();
            recording.drive_rounds.clear();
            recording.closings = recording.closings.wrapping_add(1);
        }
        self.second_measurement_pending = pace.is_open() && !before.is_open();
        match pace {
            Pace::Off => {
                {
                    let mut recording = lock(&self.shared);
                    recording.latest = None;
                    recording.grouped.clear();
                    recording.unlisted_cpu = None;
                };
                self.sampler = None;
                self.round = ProgramRound::default();
                None
            }
            Pace::Open(_) if !before.is_open() => {
                self.schedule.open_page();
                Some(Instant::now())
            }
            Pace::Background if before == Pace::Off => Some(Instant::now()),
            _ => pace.step().map(|step| Instant::now() + step),
        }
    }

    fn measure(&mut self) {
        if self.sampler.is_none() {
            match Sampler::open() {
                Ok(sampler) => self.sampler = Some(sampler),
                Err(reason) => {
                    let mut recording = lock(&self.shared);
                    recording.failure = Some(reason);
                    recording.round = recording.round.saturating_add(1);
                    return;
                }
            }
        }
        let due = self.schedule.due(self.pace, self.started.elapsed());
        self.measure_drives(due.drive_sizes);
        let Some(sampler) = self.sampler.as_mut() else {
            return;
        };
        let basics = sampler.basics();
        let tasks = due.tasks.then(|| {
            let rows = sampler.tasks();
            let grouped = group_programs(&rows, basics.cpu.cores);
            (rows, grouped)
        });
        let sensors = due.sensors.then(|| sampler.sensors());
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        // The first task measurement has no CPU use to record.
        if let Some((_, grouped)) = tasks
            .as_ref()
            .filter(|(rows, _)| rows.iter().any(|task| task.cpu.is_some()))
        {
            self.round.add(grouped);
        }
        let disk = lock(&self.disk)
            .filter(|(came_back, _)| came_back.elapsed() < DRIVE_RATE_HOLDS)
            .map(|(_, rate)| rate);
        let round = (due.program_round && self.round.measurements > 0).then(|| self.round.take());
        let mut recording = lock(&self.shared);
        if let Some(programs) = round {
            let since = self
                .round_taken_at
                .replace(at)
                .map_or(ROUND_SECONDS, |last| at.saturating_sub(last));
            // Longer than that, the computer was asleep in between.
            let covered = if since > 2 * ROUND_SECONDS {
                ROUND_SECONDS
            } else {
                since
            };
            if self.keep == Keep::Day {
                recording.programs.push(at, covered as u32, programs);
            }
        }
        recording.take_measurement(
            Measurement {
                at,
                basics,
                tasks,
                sensors,
                disk,
            },
            self.keep,
            self.pace.is_open(),
        );
    }

    /// On a thread of its own: a drive that hangs stops only the drives.
    fn measure_drives(&mut self, with_sizes: bool) {
        let Some(run) = self.drives.start() else {
            // What was copied before a drive hung says nothing about now.
            lock(&self.shared).drive_rounds.clear();
            if with_sizes {
                self.schedule.drive_sizes = None;
            }
            return;
        };
        let depth = if with_sizes {
            DriveDepth::Full
        } else {
            DriveDepth::Io
        };
        let open = self.pace.is_open();
        let closings = lock(&self.shared).closings;
        let shared = Arc::clone(&self.shared);
        let disk = Arc::clone(&self.disk);
        // Without a thread the run is dropped and the next step tries again.
        let _ = thread::Builder::new()
            .name("monitor-drives".to_owned())
            .spawn(move || {
                let mut rows = run.run(depth);
                *lock(&disk) = disk_rate(&rows).map(|rate| (Instant::now(), rate));
                rows.retain(|row| row.total > 0);
                if open {
                    lock(&shared).take_drives(rows, closings);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use ncrs_config::system_monitor::{RecordHistory, StatusStyle, StatusValue, SystemSettings};

    use super::*;
    use crate::sampler::SystemDrives;
    use crate::snapshot::{CpuInfo, HostInfo, Usage};
    use crate::state::State;

    fn due_seconds(pace: Pace, step: u64, pick: fn(Due) -> bool) -> Vec<u64> {
        let mut schedule = Schedule::default();
        (0..=60)
            .step_by(step as usize)
            .filter(|&second| pick(schedule.due(pace, Duration::from_secs(second))))
            .collect()
    }

    #[test]
    fn the_background_reads_tasks_every_ten_and_sensors_every_sixty_seconds() {
        let pace = Pace::Background;
        assert_eq!(
            due_seconds(pace, 2, |due| due.tasks),
            [0, 10, 20, 30, 40, 50, 60]
        );
        assert_eq!(
            due_seconds(pace, 2, |due| due.program_round),
            [0, 10, 20, 30, 40, 50, 60]
        );
        assert_eq!(due_seconds(pace, 2, |due| due.sensors), [0, 60]);
        assert!(due_seconds(pace, 2, |due| due.drive_sizes).is_empty());
    }

    #[test]
    fn the_open_page_reads_tasks_every_step_and_the_slow_values_every_ten_seconds() {
        let pace = Pace::Open(Duration::from_secs(5));
        assert_eq!(due_seconds(pace, 5, |due| due.tasks).len(), 13);
        let slow = [0, 10, 20, 30, 40, 50, 60];
        assert_eq!(due_seconds(pace, 5, |due| due.sensors), slow);
        assert_eq!(due_seconds(pace, 5, |due| due.drive_sizes), slow);
        assert_eq!(due_seconds(pace, 5, |due| due.program_round), slow);
    }

    fn measurement(at: u64) -> Measurement {
        let usage = Usage {
            total: 1 << 34,
            used: 1 << 33,
            free: 1 << 33,
        };
        Measurement {
            at,
            basics: Basics {
                host: HostInfo {
                    name: String::new(),
                    os: String::new(),
                    kernel: String::new(),
                    arch: String::new(),
                    uptime_seconds: None,
                },
                cpu: CpuInfo {
                    brand: String::new(),
                    cores: 1,
                    percent: Some(40.0),
                    per_core: vec![40.0],
                    kinds: None,
                },
                memory: usage,
                swap: usage,
                pressure: None,
                load: None,
                networks: Vec::new(),
                gpu_percent: None,
            },
            tasks: None,
            sensors: None,
            disk: None,
        }
    }

    fn not_recording(badge: StatusStyle) -> State {
        let mut state = State {
            recorder: Some(Recorder::detached()),
            ..State::default()
        };
        state.set_settings(SystemSettings {
            record_history: RecordHistory::Off,
            status_values: vec![StatusValue::Cpu],
            status_style: badge,
            ..SystemSettings::default()
        });
        state
    }

    #[test]
    fn the_open_page_shows_values_while_nothing_is_recorded_in_the_background() {
        let mut state = not_recording(StatusStyle::Number);
        let ctx = crate::tests::ctx();
        let _ = crate::update(&mut state, crate::MonitorMessage::Toggle, &ctx);
        let (_, keep) = state.recording_order();
        let mut recording = Recording::default();
        recording.take_measurement(measurement(ctx.unix_now), keep, true);
        state.show_recording(recording, &ctx);
        assert_eq!(state.head.cpu_value, "40 %");
    }

    #[test]
    fn closing_the_page_leaves_nothing_behind_when_nothing_is_recorded() {
        let worker_keeps = |state: &State, worker: &mut Worker| {
            let (pace, keep) = state.recording_order();
            worker.apply(pace, keep, None);
        };
        let mut state = not_recording(StatusStyle::Number);
        let shared = Arc::new(Mutex::new(Recording::default()));
        let mut worker = Worker::new(Arc::clone(&shared), Arc::new(SystemDrives::default()));
        let _ = crate::update(
            &mut state,
            crate::MonitorMessage::Toggle,
            &crate::tests::ctx(),
        );
        worker_keeps(&state, &mut worker);
        lock(&shared).take_measurement(measurement(1_000), worker.keep, true);
        assert_eq!(lock(&shared).history.newest(), Some(1_000));
        let _ = crate::update(
            &mut state,
            crate::MonitorMessage::Toggle,
            &crate::tests::ctx(),
        );
        worker_keeps(&state, &mut worker);
        assert_eq!(lock(&shared).history.newest(), None);
    }

    #[test]
    fn closing_the_page_leaves_the_badge_its_stretch() {
        let shared = Arc::new(Mutex::new(Recording::default()));
        let mut worker = Worker::new(Arc::clone(&shared), Arc::new(SystemDrives::default()));
        worker.keep = Keep::Day;
        for at in (1_000..=2_000).step_by(10) {
            lock(&shared).take_measurement(measurement(at), Keep::Day, true);
        }
        worker.apply(Pace::Background, Keep::Badge, None);
        let kept = lock(&shared);
        assert_eq!(kept.history.oldest(), Some(2_000 - BADGE_SECONDS));
        assert_eq!(kept.history.newest(), Some(2_000));
    }

    #[test]
    fn the_badge_alone_keeps_only_the_stretch_it_draws() {
        assert_eq!(
            not_recording(StatusStyle::Number).recording_order().1,
            Keep::Nothing
        );
        let (pace, keep) = not_recording(StatusStyle::Symbol).recording_order();
        assert_eq!((pace, keep), (Pace::Background, Keep::Badge));
        let mut recording = Recording::default();
        for at in (1_000..=2_000).step_by(10) {
            recording.take_measurement(measurement(at), keep, false);
        }
        assert_eq!(recording.history.oldest(), Some(2_000 - BADGE_SECONDS));
        assert_eq!(recording.history.newest(), Some(2_000));
    }

    #[test]
    fn nothing_is_due_while_off() {
        let mut schedule = Schedule::default();
        assert_eq!(schedule.due(Pace::Off, Duration::ZERO), Due::default());
    }

    #[test]
    fn a_drive_that_hangs_leaves_no_copy_standing() {
        let shared = Arc::new(Mutex::new(Recording::default()));
        let mut worker = Worker::new(Arc::clone(&shared), Arc::new(SystemDrives::default()));
        lock(&shared).drive_rounds.push_back(Vec::new());
        let _hanging = worker.drives.start();
        worker.measure_drives(false);
        assert!(lock(&shared).drive_rounds.is_empty());
    }

    #[test]
    fn a_drive_run_from_before_the_page_was_closed_is_dropped() {
        let shared = Arc::new(Mutex::new(Recording::default()));
        let mut worker = Worker::new(Arc::clone(&shared), Arc::new(SystemDrives::default()));
        worker.apply(Pace::Open(Duration::from_secs(2)), Keep::Day, None);
        let started = lock(&shared).closings;
        worker.apply(Pace::Off, Keep::Nothing, None);
        worker.apply(Pace::Open(Duration::from_secs(2)), Keep::Day, None);
        let mut recording = lock(&shared);
        recording.take_drives(
            vec![DriveRow {
                name: "Old".to_owned(),
                mount: "/".into(),
                file_system: "apfs".to_owned(),
                total: 100,
                available: 50,
                read_per_second: None,
                written_per_second: None,
                is_system_volume: false,
                read_only: false,
                removable: false,
                device: "Old".to_owned(),
                busy: None,
            }],
            started,
        );
        assert!(recording.drives.is_empty());
        assert!(recording.drive_rounds.is_empty());
    }
}
