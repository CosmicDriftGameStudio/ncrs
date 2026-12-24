//! What the program list and the detail below it show, collected from the
//! recording. The views only format it.

use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use ncrs_i18n::Language;
use ncrs_ui_kit::format::home_relative;
use ncrs_ui_kit::history_graph::Column;
use ncrs_ui_kit::page::list_model::Stop;

use crate::ending::{EndRequest, EndTarget};
use crate::page::{ListKind, Looking, RowKey, SortKey};
use crate::program_history::{Growth, Totals, UseMetric};
use crate::programs::{
    is_system_task, process_label, shared_folders, Program, ProgramFacts, ProgramKey, ProgramUse,
    ServiceNote,
};
use crate::recorder::Recording;
use crate::snapshot::TaskRow;

mod rows;

pub use rows::trail_metric;
use rows::{
    compare, flatten, memory_scale, named_like, parent_of, process_rows, program_groups,
    shape_trail,
};

const UNLISTED_SHOWN_FROM: u32 = 5;
/// Writing no program accounts for is said from this much and a tenth of all of it on.
const UNLISTED_WRITTEN_FROM: u64 = 10 * MEGABYTE;
/// Children of a program in the tree before the rest is summed in one row.
const SHOWN_CHILDREN: usize = 5;
/// A trail is as high as its own highest value, from these on.
const CPU_TRAIL_LEAST_TOP: f32 = 25.0;
const MEGABYTE: u64 = 1_000_000;
/// Smaller changes of memory count as none.
const GROWTH_FROM: i64 = 50 * MEGABYTE as i64;
const MEMORY_TRAIL_LEAST_SPAN: f32 = (50 * MEGABYTE) as f32;
const MEMORY_TRAIL_LEAST_SHARE: f32 = 0.1;
/// The share of its range a memory trail stands above its floor, so that steady memory shows.
const MEMORY_TRAIL_FOOT: f32 = 0.2;
const TRANSFER_TRAIL_LEAST_TOP: f32 = (10 * MEGABYTE) as f32;
/// Below these a trail draws nothing.
const CPU_TRAIL_FROM: f32 = 0.15;
const TRANSFER_TRAIL_FROM: f32 = 300_000.0;
const SMALLEST_MEMORY_SCALE: u64 = 128 << 20;
/// The walk up the parents ends here, also when the chain loops.
const MAX_ANCESTORS: usize = 32;
/// Fewer ended processes left behind are normal for a moment.
const ZOMBIES_SHOWN_FROM: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endable {
    Yes(EndRequest),
    System,
    Ended,
    Own,
    OtherUser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Program,
    Child { last: bool },
}

/// What the faint text beside a name is made of.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct About {
    pub is_system: bool,
    pub service: Option<ServiceNote>,
    /// The script or sub-command.
    pub detail: Option<String>,
    pub folders: Vec<PathBuf>,
    pub children: Option<(usize, String)>,
    /// The program a single process belongs to, when it is named differently.
    pub program: Option<String>,
    /// Ended processes the program has not cleared away, from [`ZOMBIES_SHOWN_FROM`] on.
    pub zombies_left: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    pub key: RowKey,
    pub depth: Depth,
    /// For a row that leads a group of the tree: whether the group is open.
    pub open: Option<bool>,
    pub name: String,
    /// Processes of a program; in the "more" row the number left out.
    pub count: u32,
    pub about: About,
    pub own: bool,
    pub zombie: bool,
    /// Percent of the whole computer.
    pub cpu: Option<f32>,
    /// `None`: ended.
    pub memory: Option<u64>,
    /// Bytes per second, or bytes over the time shown where the list shows sums.
    pub read: Option<u64>,
    pub written: Option<u64>,
    pub growth: Growth,
    pub since: Option<u64>,
    /// Of the leading process.
    pub pid: u32,
    pub user: String,
    pub cpu_seconds: u64,
    pub end: Endable,
    pub folder: Option<PathBuf>,
    pub command: String,
    pub trail: Vec<Option<Column>>,
    pub trail_max: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    Running { since: u64 },
    Runs { count: u32, since: u64 },
    Ended,
    System,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub name: String,
    pub life: Life,
    pub processes: u32,
    pub pid: u32,
    /// `None` for parts of the system.
    pub user: Option<String>,
    pub command: String,
    pub folder: Option<PathBuf>,
    /// The parent of the leading process and the app above it.
    pub parent: Option<(String, Option<String>)>,
    pub end: Endable,
    pub zombies_left: Option<u32>,
    pub cpu_now: f32,
    pub memory_now: Option<u64>,
    pub growth: Growth,
    /// Set where the growth counts from later than the time shown begins.
    pub growth_since: Option<u64>,
    pub cpu_mean: f32,
    pub read: u64,
    pub written: u64,
    pub cpu: Vec<Option<Column>>,
    pub memory: Vec<Option<Column>>,
    pub memory_max: f32,
}

#[derive(Debug, Default)]
pub struct ListData {
    pub rows: Vec<ListRow>,
    /// One for every row, for the keyboard.
    pub stops: Vec<Stop<RowKey>>,
    pub detail: Option<Detail>,
    pub programs: usize,
    pub processes: usize,
    /// Percent of the processor the list does not account for, from
    /// `UNLISTED_SHOWN_FROM` on.
    pub unlisted: Option<u32>,
    /// Bytes per second the drives write beyond what the programs do, where that is worth saying.
    pub unlisted_written: Option<u64>,
    /// Those bytes are about as many as the recognised copy writes.
    pub unlisted_is_copy: bool,
    pub now: u64,
}

struct Group {
    row: ListRow,
    children: Vec<ListRow>,
}

impl ListData {
    /// Leaves the trails empty, see [`Self::fill_trails`].
    pub fn collect(
        recording: &Recording,
        looking: &Looking,
        filter: &str,
        now: u64,
        lang: Language,
    ) -> Self {
        let index = Index::new(recording);
        let needle = filter.trim().to_lowercase();
        let flat = looking.kind == ListKind::Processes && looking.at.is_none();
        let sort = match looking.sort {
            SortKey::CpuTime if !flat => SortKey::Cpu,
            sort => sort,
        };
        let rows = if flat {
            let mut rows = process_rows(recording, &index, &needle, lang);
            rows.sort_by(|a, b| compare(a, b, sort));
            rows.sort_by_cached_key(|row| !named_like(row, &needle));
            rows
        } else {
            let mut groups = program_groups(recording, &index, looking, &needle, now, lang);
            groups.sort_by(|a, b| compare(&a.row, &b.row, sort));
            // A program the filter names stands before one it merely runs in.
            groups.sort_by_cached_key(|group| !named_like(&group.row, &needle));
            let tree = looking.is_tree();
            flatten(groups, looking, &needle, sort, tree)
        };
        Self {
            unlisted_written: unlisted_written(recording, looking),
            unlisted_is_copy: false,
            stops: rows.iter().map(stop_of).collect(),
            rows,
            detail: None,
            unlisted: recording
                .unlisted_cpu
                .map(|percent| percent.round() as u32)
                .filter(|&percent| percent >= UNLISTED_SHOWN_FROM),
            programs: recording.grouped.len(),
            processes: index.tasks.iter().filter(|task| !task.zombie).count(),
            now,
        }
    }

    pub fn name_copy(&mut self, per_second: Option<u64>) {
        // Half to one and a half times the copy.
        self.unlisted_is_copy =
            per_second
                .zip(self.unlisted_written)
                .is_some_and(|(copy, unlisted)| {
                    (copy..=copy.saturating_mul(3)).contains(&unlisted.saturating_mul(2))
                });
    }

    /// Mini histories are costly, so only the rows in view get one.
    pub fn fill_trails(
        &mut self,
        recording: &Recording,
        looking: &Looking,
        range: Range<usize>,
        columns: usize,
        now: u64,
    ) {
        let end = range.end.min(self.rows.len());
        let Some(rows) = self.rows.get_mut(range.start.min(end)..end) else {
            return;
        };
        if columns == 0 || (looking.kind == ListKind::Processes && looking.at.is_none()) {
            return;
        }
        let window = looking.window(now);
        let metric = trail_metric(looking.sort);
        let keys: Vec<&ProgramKey> = rows
            .iter()
            .filter_map(|row| match &row.key {
                RowKey::Program(key) => Some(key),
                _ => None,
            })
            .collect();
        let mut programs = recording
            .programs
            .columns_of(&keys, metric, window, columns)
            .into_iter();
        for row in rows {
            let series = match &row.key {
                RowKey::Program(_) => programs.next(),
                RowKey::Process { pid, start_time } => {
                    Some(
                        recording
                            .trails
                            .columns(*pid, *start_time, metric, window, columns),
                    )
                }
                RowKey::More(_) => None,
            };
            if let Some(found) = series {
                (row.trail, row.trail_max) = shape_trail(metric, found);
            }
        }
    }

    pub fn detail_of(
        &mut self,
        recording: &Recording,
        looking: &Looking,
        key: Option<&RowKey>,
        columns: usize,
        now: u64,
    ) {
        let selected = key.and_then(|wanted| self.rows.iter().find(|shown| shown.key == *wanted));
        self.detail = selected.and_then(|found| detail(recording, looking, found, columns, now));
    }
}

fn stop_of(row: &ListRow) -> Stop<RowKey> {
    let level = u8::from(row.depth != Depth::Program);
    Stop::row(row.key.clone(), level, None)
}

/// Only of what runs now: the sums and the past are not compared with the drives.
fn unlisted_written(recording: &Recording, looking: &Looking) -> Option<u64> {
    if looking.at.is_some() || looking.shows_totals() {
        return None;
    }
    let disks = recording.latest.as_ref()?.disk?.written;
    let listed: u64 = recording
        .grouped
        .iter()
        .map(|program| program.usage.written)
        .sum();
    let missing = disks.checked_sub(listed).filter(|&missing| missing > 0)?;
    let asked = matches!(looking.sort, SortKey::Read | SortKey::Written);
    (asked || missing > UNLISTED_WRITTEN_FROM && missing.saturating_mul(10) > disks)
        .then_some(missing)
}

fn detail(
    recording: &Recording,
    looking: &Looking,
    row: &ListRow,
    columns: usize,
    now: u64,
) -> Option<Detail> {
    let index = Index::new(recording);
    // Sums end at the looked-at time; the curves span what the page's graphs do.
    let window = looking.use_window(now);
    let shown = looking.window(now);
    let since = row.since.unwrap_or_default();
    let mut runs = 1;
    let mut growth = Growth::Unchanged;
    let mut growth_since = None;
    let (cpu_now, memory_now, cpu_mean, read, written, cpu, memory) = match &row.key {
        RowKey::Program(key) => {
            let totals = recording.programs.totals_of(key, window);
            if let Some(sums) = &totals {
                runs = sums.runs;
                growth = sums.growth;
                growth_since = sums.growth_since;
            }
            let live = index
                .by_key
                .get(&(key.name.as_str(), key.is_system))
                .and_then(|&at| recording.grouped.get(at));
            let cpu_now = if looking.at.is_some() {
                row.cpu.unwrap_or_default()
            } else {
                live.map_or(0.0, |program| program.usage.cpu)
            };
            let series = |metric| recording.programs.columns(key, metric, shown, columns);
            (
                cpu_now,
                // The list's figure: one program never shows two sizes.
                row.memory,
                totals.as_ref().map_or(0.0, |sums| sums.cpu_mean),
                totals.as_ref().map_or(0, |sums| sums.read),
                totals.as_ref().map_or(0, |sums| sums.written),
                series(UseMetric::Cpu),
                series(UseMetric::Memory),
            )
        }
        RowKey::Process { pid, start_time } => {
            let curve = |metric, span| {
                recording
                    .trails
                    .columns(*pid, *start_time, metric, span, columns)
            };
            let used = curve(UseMetric::Cpu, window);
            let total = |metric| recording.trails.total(*pid, *start_time, metric, window);
            let measured = used.iter().flatten().count().max(1) as f32;
            let mean = used.iter().flatten().map(|c| c.mean).sum::<f32>() / measured;
            (
                row.cpu.unwrap_or_default(),
                row.memory,
                mean,
                total(UseMetric::Read),
                total(UseMetric::Written),
                curve(UseMetric::Cpu, shown),
                curve(UseMetric::Memory, shown),
            )
        }
        RowKey::More(_) => return None,
    };
    let life = if row.about.is_system {
        Life::System
    } else if memory_now.is_none() || row.end == Endable::Ended {
        Life::Ended
    } else if runs > 1 {
        Life::Runs { count: runs, since }
    } else {
        Life::Running { since }
    };
    let peak = memory.iter().flatten().map(|c| c.peak).fold(0.0, f32::max);
    Some(Detail {
        name: row.name.clone(),
        life,
        processes: row.count,
        pid: row.pid,
        user: (!row.about.is_system).then(|| row.user.clone()),
        command: row.command.replace(['\n', '\r'], " "),
        folder: row.folder.clone(),
        // The id of an ended program may belong to another one by now.
        parent: (row.end != Endable::Ended)
            .then(|| parent_of(recording, &index, row.pid))
            .flatten(),
        end: row.end.clone(),
        zombies_left: row.about.zombies_left,
        cpu_now,
        memory_now,
        growth,
        growth_since,
        cpu_mean,
        read,
        written,
        cpu,
        memory,
        memory_max: memory_scale(peak),
    })
}

/// Lookups into one round, built once so that no row has to search.
struct Index<'a> {
    tasks: &'a [TaskRow],
    cores: f32,
    own_pid: u32,
    own_user: Option<&'a str>,
    by_pid: HashMap<u32, usize>,
    /// Position of each task's program in `grouped`.
    program_of: HashMap<usize, usize>,
    by_key: HashMap<(&'a str, bool), usize>,
    /// The processes ncrs was started from.
    own_ancestors: HashSet<u32>,
    by_leader: HashMap<(u32, u64), usize>,
}

impl<'a> Index<'a> {
    fn new(recording: &'a Recording) -> Self {
        let snapshot = recording.latest.as_ref();
        let tasks = snapshot.map_or(&[][..], |seen| &seen.tasks);
        let cores = snapshot
            .and_then(|seen| seen.cpu.as_ref())
            .map_or(1, |cpu| cpu.cores.max(1)) as f32;
        let own_pid = std::process::id();
        let by_pid: HashMap<u32, usize> = tasks
            .iter()
            .enumerate()
            .map(|(at, task)| (task.pid, at))
            .collect();
        let own_user = by_pid
            .get(&own_pid)
            .and_then(|&at| tasks.get(at))
            .map(|task| task.user.as_str());
        let mut program_of = HashMap::new();
        let mut by_key = HashMap::new();
        let mut by_leader = HashMap::new();
        for (position, program) in recording.grouped.iter().enumerate() {
            by_key.insert(
                (program.facts.name.as_str(), program.facts.is_system),
                position,
            );
            by_leader.insert((program.facts.pid, program.facts.start_time), position);
            program_of.extend(program.members.iter().map(|&member| (member, position)));
        }
        // An ended process is no member, but its row still says whose it was.
        for (at, task) in tasks.iter().enumerate() {
            if !task.zombie {
                continue;
            }
            let parents = task
                .parent
                .and_then(|pid| by_pid.get(&pid))
                .and_then(|above| program_of.get(above).copied());
            if let Some(program) = parents {
                program_of.insert(at, program);
            }
        }
        let listed = |pid| {
            let &at = by_pid.get(&pid)?;
            tasks.get(at)?.parent
        };
        let own_ancestors = ancestors(own_pid, listed, ncrs_os_probe::parent_pid);
        Self {
            own_ancestors,
            tasks,
            cores,
            own_pid,
            own_user,
            by_pid,
            program_of,
            by_key,
            by_leader,
        }
    }

    fn members(&self, program: &'a Program) -> impl Iterator<Item = &'a TaskRow> + '_ {
        program
            .members
            .iter()
            .filter_map(|&member| self.tasks.get(member))
    }

    /// `live` is `None` once the program has ended.
    fn end_program(&self, facts: &ProgramFacts, live: Option<&'a Program>) -> Endable {
        if facts.is_system {
            return Endable::System;
        }
        let Some(program) = live else {
            return Endable::Ended;
        };
        // Parts of the system and processes of others are never signalled,
        // so the question does not count them.
        let ended: Vec<&TaskRow> = self
            .members(program)
            .filter(|task| !self.is_other_user(&task.user) && !is_system_task(task))
            .collect();
        let targets: Vec<EndTarget> = ended
            .iter()
            .map(|task| EndTarget {
                pid: task.pid,
                start_time: task.start_time,
            })
            .collect();
        if self.members(program).any(|task| task.pid == self.own_pid) {
            Endable::Own
        } else if self.is_other_user(&program.facts.user) {
            Endable::OtherUser
        } else if targets.is_empty() {
            Endable::System
        } else {
            Endable::Yes(EndRequest {
                name: program.facts.name.clone(),
                since: program.facts.known_since,
                // The question names the home folder too, the list does not.
                folders: shared_folders(ended.iter().map(|task| task.folder.as_deref()), None),
                takes_ncrs_along: self.takes_ncrs_along(&targets),
                left_running: self.members(program).count() - targets.len(),
                targets,
            })
        }
    }

    fn takes_ncrs_along(&self, targets: &[EndTarget]) -> bool {
        targets
            .iter()
            .any(|target| self.own_ancestors.contains(&target.pid))
    }

    fn end_process(&self, task: &TaskRow, is_system: bool) -> Endable {
        if is_system {
            Endable::System
        } else if task.pid == self.own_pid {
            Endable::Own
        } else if self.is_other_user(&task.user) {
            Endable::OtherUser
        } else {
            let targets = vec![EndTarget {
                pid: task.pid,
                start_time: task.start_time,
            }];
            Endable::Yes(EndRequest {
                name: task.name.clone(),
                since: task.start_time,
                folders: task.folder.clone().into_iter().collect(),
                takes_ncrs_along: self.takes_ncrs_along(&targets),
                left_running: 0,
                targets,
            })
        }
    }

    fn is_other_user(&self, user: &str) -> bool {
        self.own_user.is_some_and(|own| own != user)
    }
}

/// The processes `own` was started from. `asked` fills the gaps of the list:
/// it is called for this one chain only.
fn ancestors(
    own: u32,
    listed: impl Fn(u32) -> Option<u32>,
    asked: impl Fn(u32) -> Option<u32>,
) -> HashSet<u32> {
    let parent_of = |pid: &u32| listed(*pid).or_else(|| asked(*pid));
    std::iter::successors(parent_of(&own), parent_of)
        .take(MAX_ANCESTORS)
        .filter(|&pid| pid != own)
        .collect()
}

fn about_of(facts: &ProgramFacts) -> About {
    About {
        is_system: facts.is_system,
        service: facts.service,
        detail: facts.detail.clone(),
        folders: facts.folders.clone(),
        children: facts.children.clone(),
        program: None,
        zombies_left: None,
    }
}

/// A row of a program with the values of one round.
fn program_row(facts: &ProgramFacts, usage: ProgramUse, end: Endable) -> ListRow {
    ListRow {
        key: RowKey::Program(facts.key()),
        depth: Depth::Program,
        open: None,
        name: facts.name.clone(),
        count: usage.processes,
        about: about_of(facts),
        own: false,
        zombie: false,
        cpu: Some(usage.cpu),
        memory: Some(usage.memory),
        read: Some(usage.read),
        written: Some(usage.written),
        growth: Growth::Unchanged,
        since: (facts.known_since > 0).then_some(facts.known_since),
        pid: facts.pid,
        user: facts.user.clone(),
        cpu_seconds: 0,
        end,
        folder: facts.folders.first().cloned(),
        command: facts.command.to_string(),
        trail: Vec::new(),
        trail_max: 0.0,
    }
}

fn process_row(index: &Index<'_>, task: &TaskRow, program: Option<&Program>) -> ListRow {
    let facts = program.map(|known| &known.facts);
    let is_system = is_system_task(task);
    let leads = facts.is_some_and(|known| known.pid == task.pid);
    ListRow {
        key: RowKey::Process {
            pid: task.pid,
            start_time: task.start_time,
        },
        depth: Depth::Program,
        open: None,
        name: task.name.clone(),
        count: 1,
        about: About {
            is_system,
            service: facts.and_then(|known| known.service),
            detail: facts
                .filter(|_| leads)
                .and_then(|known| known.detail.clone()),
            folders: Vec::new(),
            children: None,
            program: facts
                .filter(|known| known.name != task.name)
                .map(|known| known.name.clone()),
            zombies_left: None,
        },
        own: task.pid == index.own_pid,
        zombie: task.zombie,
        cpu: task.cpu.map(|cpu| cpu / index.cores),
        memory: Some(task.resident),
        read: task.read_per_second,
        written: task.written_per_second,
        growth: Growth::Unchanged,
        since: (task.start_time > 0).then_some(task.start_time),
        pid: task.pid,
        user: task.user.clone(),
        cpu_seconds: task.cpu_seconds,
        end: if task.zombie {
            Endable::Ended
        } else {
            index.end_process(task, is_system)
        },
        folder: task.folder.clone(),
        command: task.command.clone(),
        trail: Vec::new(),
        trail_max: 0.0,
    }
}

#[cfg(test)]
mod tests;
