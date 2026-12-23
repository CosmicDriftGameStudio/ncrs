//! What the program list and the detail below it show, collected from the
//! recording. The views only format it.

use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use ncrs_i18n::Language;
use ncrs_ui_kit::format::home_relative;
use ncrs_ui_kit::history_graph::Column;

use crate::ending::{EndRequest, EndTarget};
use crate::page::{ListKind, Looking, RowKey, SortKey};
use crate::program_history::{Growth, Totals, UseMetric};
use crate::programs::{
    is_system_task, process_label, shared_folders, Program, ProgramFacts, ProgramKey, ProgramUse,
    ServiceNote,
};
use crate::recorder::Recording;
use crate::snapshot::{TaskRow, TaskStatus};

/// Children of a program in the tree before the rest is summed in one row.
const SHOWN_CHILDREN: usize = 5;
/// The full height of a processor trail, in percent of the whole computer.
const CPU_TRAIL_TOP: f32 = 80.0;
const MEGABYTE: u64 = 1_000_000;
/// Smaller changes of memory count as none.
const GROWTH_FROM: i64 = 50 * MEGABYTE as i64;
const MEMORY_TRAIL_LEAST_SPAN: f32 = (50 * MEGABYTE) as f32;
const MEMORY_TRAIL_LEAST_SHARE: f32 = 0.1;
/// The share of its range a memory trail stands above its floor, so that steady memory shows.
const MEMORY_TRAIL_FOOT: f32 = 0.2;
const TRANSFER_TRAIL_TOP: f32 = (300 * MEGABYTE) as f32;
/// Below these a trail draws nothing.
const CPU_TRAIL_FROM: f32 = 0.15;
const TRANSFER_TRAIL_FROM: f32 = 300_000.0;
const SMALLEST_MEMORY_SCALE: u64 = 125 * MEGABYTE;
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
    pub detail: Option<Detail>,
    pub programs: usize,
    pub processes: usize,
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
            rows
        } else {
            let mut groups = program_groups(recording, &index, looking, &needle, now, lang);
            groups.sort_by(|a, b| compare(&a.row, &b.row, sort));
            let tree = looking.kind == ListKind::Tree && looking.at.is_none();
            flatten(groups, looking, &needle, sort, tree)
        };
        Self {
            rows,
            detail: None,
            programs: recording.grouped.len(),
            processes: index
                .tasks
                .iter()
                .filter(|task| task.status != Some(TaskStatus::Zombie))
                .count(),
            now,
        }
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
        let window = looking.use_window(now);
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
    let (cpu_now, memory_now, cpu_mean, read, written, cpu, memory) = match &row.key {
        RowKey::Program(key) => {
            let totals = recording.programs.totals_of(key, window);
            if let Some(sums) = &totals {
                runs = sums.runs;
                growth = sums.growth;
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
            let column_seconds =
                window.to.saturating_sub(window.from) as f32 / columns.max(1) as f32;
            let total = |metric| {
                let sum: f32 = curve(metric, window).iter().flatten().map(|c| c.mean).sum();
                (sum * column_seconds) as u64
            };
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
        parent: parent_of(recording, &index, row.pid),
        end: row.end.clone(),
        zombies_left: row.about.zombies_left,
        cpu_now,
        memory_now,
        growth,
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
            if task.status != Some(TaskStatus::Zombie) {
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
                is_system: false,
            })
            .collect();
        if self.members(program).any(|task| task.pid == self.own_pid) {
            Endable::Own
        } else if self.is_other_user(&program.facts.user) {
            Endable::OtherUser
        } else {
            Endable::Yes(EndRequest {
                name: program.facts.name.clone(),
                since: program.facts.start_time,
                // The question names the home folder too, the list does not.
                folders: shared_folders(ended.iter().map(|task| task.folder.as_deref()), None),
                takes_ncrs_along: self.takes_ncrs_along(&targets),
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
                is_system,
            }];
            Endable::Yes(EndRequest {
                name: task.name.clone(),
                since: task.start_time,
                folders: task.folder.clone().into_iter().collect(),
                takes_ncrs_along: self.takes_ncrs_along(&targets),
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
        since: Some(facts.start_time),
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
        zombie: task.status == Some(TaskStatus::Zombie),
        cpu: task.cpu.map(|cpu| cpu / index.cores),
        memory: Some(task.resident),
        read: task.read_per_second,
        written: task.written_per_second,
        growth: Growth::Unchanged,
        since: Some(task.start_time),
        pid: task.pid,
        user: task.user.clone(),
        cpu_seconds: task.cpu_seconds,
        end: if task.status == Some(TaskStatus::Zombie) {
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

fn contains(text: &str, needle: &str) -> bool {
    text.to_lowercase().contains(needle)
}

fn folder_contains(folder: &Path, needle: &str) -> bool {
    let home = std::env::home_dir().unwrap_or_default();
    contains(&home_relative(folder, &home), needle)
}

fn task_matches(task: &TaskRow, needle: &str) -> bool {
    contains(&task.name, needle)
        || contains(&task.command, needle)
        || task
            .folder
            .as_deref()
            .is_some_and(|folder| folder_contains(folder, needle))
}

fn program_matches(facts: &ProgramFacts, needle: &str, lang: Language) -> bool {
    needle.is_empty()
        || facts
            .service
            .is_some_and(|service| contains(lang.text(service.text()), needle))
        || contains(&facts.name, needle)
        || contains(&facts.command, needle)
        || facts.detail.as_deref().is_some_and(|d| contains(d, needle))
        || facts
            .children
            .as_ref()
            .is_some_and(|(_, name)| contains(name, needle))
        || facts.folders.iter().any(|f| folder_contains(f, needle))
}

fn process_rows(
    recording: &Recording,
    index: &Index<'_>,
    needle: &str,
    lang: Language,
) -> Vec<ListRow> {
    index
        .tasks
        .iter()
        .enumerate()
        .filter_map(|(position, task)| {
            let program = index
                .program_of
                .get(&position)
                .and_then(|&at| recording.grouped.get(at));
            let shown = needle.is_empty()
                || task_matches(task, needle)
                || program.is_some_and(|found| {
                    let facts = &found.facts;
                    contains(&facts.name, needle)
                        || facts.detail.as_deref().is_some_and(|d| contains(d, needle))
                        || facts
                            .service
                            .is_some_and(|s| contains(lang.text(s.text()), needle))
                });
            shown.then(|| process_row(index, task, program))
        })
        .collect()
}

/// One group per program that the filter lets through. Its children are all
/// processes the tree may show, or only those the filter found.
fn program_groups<'a>(
    recording: &'a Recording,
    index: &Index<'a>,
    looking: &Looking,
    needle: &str,
    now: u64,
    lang: Language,
) -> Vec<Group> {
    let sums = looking.shows_totals();
    let by_growth = matches!(looking.sort, SortKey::Memory | SortKey::Growth);
    let totals: Vec<(&ProgramFacts, Totals)> = if sums || by_growth {
        recording.programs.totals(looking.use_window(now))
    } else {
        Vec::new()
    };
    let growth: HashMap<(&str, bool), Growth> = totals
        .iter()
        .map(|(of, total)| ((of.name.as_str(), of.is_system), total.growth))
        .collect();
    let live = |facts: &ProgramFacts| {
        let key = (facts.name.as_str(), facts.is_system);
        recording.grouped.get(*index.by_key.get(&key)?)
    };
    let tree = looking.kind == ListKind::Tree && looking.at.is_none();
    let group = |facts: &ProgramFacts, mut row: ListRow, members: Option<&'a Program>| {
        row.growth = growth
            .get(&(facts.name.as_str(), facts.is_system))
            .copied()
            .unwrap_or_default();
        row.own = members
            .is_some_and(|program| index.members(program).any(|task| task.pid == index.own_pid));
        // The number is not recorded, so looking back says nothing about it.
        row.about.zombies_left = members
            .map(|program| program.zombies)
            .filter(|&left| left >= ZOMBIES_SHOWN_FROM);
        let found = program_matches(facts, needle, lang);
        let children: Vec<ListRow> = members
            .filter(|program| !found || (tree && program.members.len() > 1))
            .map(|program| {
                index
                    .members(program)
                    .filter(|task| found || task_matches(task, needle))
                    .map(|task| ListRow {
                        name: process_label(task),
                        ..process_row(index, task, Some(program))
                    })
                    .collect()
            })
            .unwrap_or_default();
        (found || !children.is_empty()).then_some(Group { row, children })
    };
    if let Some(at) = looking.at {
        recording
            .programs
            .at(at)
            .into_iter()
            .filter_map(|(facts, usage)| {
                let running = index
                    .by_leader
                    .get(&(facts.pid, facts.start_time))
                    .and_then(|&position| recording.grouped.get(position));
                let mut row = program_row(facts, usage, index.end_program(facts, running));
                // The history keeps only the start of a long command line.
                if let Some(program) = running {
                    row.command = program.facts.command.to_string();
                }
                group(facts, row, None)
            })
            .collect()
    } else if sums {
        totals
            .iter()
            .filter_map(|(facts, sums_of)| {
                // The history keeps the facts of a program that has ended.
                let program = live(facts).filter(|_| sums_of.memory.is_some());
                let usage = ProgramUse {
                    cpu: sums_of.cpu_mean,
                    memory: 0,
                    read: sums_of.read,
                    written: sums_of.written,
                    processes: program.map_or(1, |running| running.usage.processes),
                };
                let mut row = program_row(facts, usage, index.end_program(facts, program));
                row.memory = sums_of.memory;
                if let Some(running) = program {
                    row.command = running.facts.command.to_string();
                }
                group(facts, row, program)
            })
            .collect()
    } else {
        recording
            .grouped
            .iter()
            .filter_map(|program| {
                let facts = &program.facts;
                let end = index.end_program(facts, Some(program));
                group(facts, program_row(facts, program.usage, end), Some(program))
            })
            .collect()
    }
}

fn flatten(
    groups: Vec<Group>,
    looking: &Looking,
    needle: &str,
    sort: SortKey,
    tree: bool,
) -> Vec<ListRow> {
    let mut rows = Vec::new();
    for Group { row, mut children } in groups {
        let key = match &row.key {
            RowKey::Program(key) => Some(key.clone()),
            _ => None,
        };
        let sums = looking.shows_totals();
        rows.push(row);
        children.sort_by(|a, b| compare(a, b, sort));
        let cut =
            tree && needle.is_empty() && looking.opened != key && children.len() > SHOWN_CHILDREN;
        let more = key
            .filter(|_| cut)
            .map(|hidden| more_row(hidden, &children.split_off(SHOWN_CHILDREN)));
        children.extend(more);
        let count = children.len();
        for (position, mut child) in children.into_iter().enumerate() {
            child.depth = Depth::Child {
                last: position + 1 == count,
            };
            // A rate does not belong in a column of sums.
            if sums {
                (child.read, child.written) = (None, None);
            }
            rows.push(child);
        }
    }
    rows
}

fn more_row(key: ProgramKey, hidden: &[ListRow]) -> ListRow {
    let sum = |value: fn(&ListRow) -> Option<u64>| Some(hidden.iter().filter_map(value).sum());
    ListRow {
        key: RowKey::More(key),
        depth: Depth::Program,
        name: String::new(),
        count: hidden.len() as u32,
        about: About::default(),
        own: false,
        zombie: false,
        cpu: Some(hidden.iter().filter_map(|row| row.cpu).sum()),
        memory: sum(|row| row.memory),
        read: sum(|row| row.read),
        written: sum(|row| row.written),
        growth: Growth::Unchanged,
        since: None,
        pid: 0,
        user: String::new(),
        cpu_seconds: 0,
        end: Endable::Ended,
        folder: None,
        command: String::new(),
        trail: Vec::new(),
        trail_max: 0.0,
    }
}

/// Growing programs by their growth, then the new ones, then all others.
fn growth_rank(row: &ListRow) -> (u8, Reverse<i64>) {
    match row.growth {
        Growth::By(by) if by >= GROWTH_FROM && row.memory.is_some() => (0, Reverse(by)),
        Growth::New if row.memory.is_some() => (1, Reverse(0)),
        Growth::By(_) | Growth::New | Growth::Unchanged => (2, Reverse(0)),
    }
}

/// The largest first, the oldest first for the age; then memory, then name.
fn compare(a: &ListRow, b: &ListRow, sort: SortKey) -> Ordering {
    let first = match sort {
        SortKey::Cpu => b
            .cpu
            .unwrap_or_default()
            .total_cmp(&a.cpu.unwrap_or_default()),
        SortKey::CpuTime => b.cpu_seconds.cmp(&a.cpu_seconds),
        SortKey::Memory => Ordering::Equal,
        SortKey::Growth => growth_rank(a).cmp(&growth_rank(b)),
        SortKey::Read => b.read.cmp(&a.read),
        SortKey::Written => b.written.cmp(&a.written),
        SortKey::Age => a
            .since
            .unwrap_or(u64::MAX)
            .cmp(&b.since.unwrap_or(u64::MAX)),
    };
    first
        .then_with(|| b.memory.cmp(&a.memory))
        .then_with(|| a.name.cmp(&b.name))
}

pub fn trail_metric(sort: SortKey) -> UseMetric {
    match sort {
        SortKey::Cpu | SortKey::CpuTime => UseMetric::Cpu,
        SortKey::Memory | SortKey::Growth | SortKey::Age => UseMetric::Memory,
        SortKey::Read => UseMetric::Read,
        SortKey::Written => UseMetric::Written,
    }
}

/// Memory is drawn as the distance to a floor just below the smallest value shown, so that
/// memory which does not change is a low even line instead of a full block.
fn shape_trail(metric: UseMetric, mut series: Vec<Option<Column>>) -> (Vec<Option<Column>>, f32) {
    let peak = series.iter().flatten().map(|c| c.peak).fold(0.0, f32::max);
    let (low, top, least) = match metric {
        UseMetric::Cpu => (0.0, CPU_TRAIL_TOP, CPU_TRAIL_FROM),
        UseMetric::Memory => {
            let low = series
                .iter()
                .flatten()
                .map(|c| c.mean)
                .reduce(f32::min)
                .unwrap_or_default();
            let range = (peak - low)
                .max(low * MEMORY_TRAIL_LEAST_SHARE)
                .max(MEMORY_TRAIL_LEAST_SPAN);
            let foot = range * MEMORY_TRAIL_FOOT;
            ((low - foot).max(0.0), range + foot, 0.0)
        }
        UseMetric::Read | UseMetric::Written => {
            (0.0, peak.max(TRANSFER_TRAIL_TOP), TRANSFER_TRAIL_FROM)
        }
    };
    let shown = |value: f32| {
        let distance = value - low;
        if distance < least {
            0.0
        } else {
            distance
        }
    };
    for column in series.iter_mut().flatten() {
        column.mean = shown(column.mean);
        column.peak = shown(column.peak);
    }
    (series, top)
}

/// 125 MB, 250, 500, 1 GB, 2, 4 and so on.
fn memory_scale(peak: f32) -> f32 {
    let mut top = SMALLEST_MEMORY_SCALE;
    while (top as f32) < peak && top < u64::MAX >> 1 {
        top *= 2;
    }
    top as f32
}

fn parent_of(
    recording: &Recording,
    index: &Index<'_>,
    pid: u32,
) -> Option<(String, Option<String>)> {
    let row_of = |of_pid: u32| {
        let at = *index.by_pid.get(&of_pid)?;
        Some((at, index.tasks.get(at)?))
    };
    let program_name = |at: usize| {
        let program = *index.program_of.get(&at)?;
        Some(recording.grouped.get(program)?.facts.name.as_str())
    };
    let (own_at, own) = row_of(pid)?;
    let own_program = program_name(own_at);
    // Everything is a child of the first process, which says nothing.
    let mut next = own.parent.filter(|&above| above > 1);
    let (_, parent) = row_of(next?)?;
    let parent_name = parent.name.clone();
    for _ in 0..MAX_ANCESTORS {
        let Some((at, ancestor)) = next.and_then(row_of) else {
            break;
        };
        if let Some(app) = program_name(at) {
            if Some(app) != own_program && !app.eq_ignore_ascii_case(&parent_name) {
                return Some((parent_name, Some(app.to_owned())));
            }
        }
        next = ancestor.parent.filter(|&above| above > 1);
    }
    Some((parent_name, None))
}

#[cfg(test)]
mod tests;
