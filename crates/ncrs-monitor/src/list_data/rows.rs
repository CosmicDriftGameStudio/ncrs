//! The rows of the list: which the filter lets through, and in what order.

use super::*;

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

pub fn process_rows(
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
            shown.then(|| {
                let mut row = process_row(index, task, program);
                // The leading process says in its note what it does.
                if program.is_none_or(|found| found.facts.pid != task.pid) {
                    row.name = process_label(task);
                }
                row
            })
        })
        .collect()
}

/// One group per program that the filter lets through. Its children are all
/// processes the tree may show, or only those the filter found.
pub fn program_groups<'a>(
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
    let tree = looking.is_tree();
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
                row.memory = program
                    .map(|running| running.usage.memory)
                    .or(sums_of.memory);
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

pub fn flatten(
    groups: Vec<Group>,
    looking: &Looking,
    needle: &str,
    sort: SortKey,
    tree: bool,
) -> Vec<ListRow> {
    let mut rows = Vec::new();
    for Group {
        mut row,
        mut children,
    } in groups
    {
        let key = match &row.key {
            RowKey::Program(key) => Some(key.clone()),
            _ => None,
        };
        let sums = looking.shows_totals();
        // A filter opens every group it found something in.
        row.open = key
            .as_ref()
            .filter(|_| tree && !children.is_empty())
            .map(|leading| {
                !needle.is_empty()
                    || looking
                        .unfolded
                        .as_ref()
                        .is_some_and(|open| open.contains(leading))
            });
        if row.open == Some(false) {
            children.clear();
        }
        let leader = row.pid;
        rows.push(row);
        // The process that started the program leads its group, whatever the order.
        children
            .sort_by(|a, b| ((b.pid == leader).cmp(&(a.pid == leader))).then(compare(a, b, sort)));
        if let Some(long) =
            key.filter(|_| tree && needle.is_empty() && children.len() > SHOWN_CHILDREN)
        {
            let rest = children.split_off(SHOWN_CHILDREN);
            let open = looking.opened.contains(&long);
            children.push(more_row(long, &rest, open));
            if open {
                children.extend(rest);
            }
        }
        let count = children.len();
        for (position, mut child) in children.into_iter().enumerate() {
            child.depth = Depth::Child {
                last: position + 1 == count,
            };
            // A momentary value does not belong in a column of sums and means.
            if sums {
                (child.cpu, child.read, child.written) = (None, None, None);
            }
            rows.push(child);
        }
    }
    rows
}

fn more_row(key: ProgramKey, rest: &[ListRow], open: bool) -> ListRow {
    let sum = |value: fn(&ListRow) -> Option<u64>| Some(rest.iter().filter_map(value).sum());
    // Nothing measured stays nothing, not zero.
    let measured = |value: fn(&ListRow) -> Option<u64>| {
        rest.iter().filter_map(value).reduce(u64::saturating_add)
    };
    ListRow {
        key: RowKey::More(key),
        depth: Depth::Program,
        open: Some(open),
        name: String::new(),
        count: rest.len() as u32,
        about: About::default(),
        own: false,
        zombie: false,
        cpu: Some(rest.iter().filter_map(|row| row.cpu).sum()),
        memory: sum(|row| row.memory),
        read: measured(|row| row.read),
        written: measured(|row| row.written),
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
        Growth::By(_) | Growth::New | Growth::Unchanged | Growth::Unknown => (2, Reverse(0)),
    }
}

pub fn named_like(row: &ListRow, needle: &str) -> bool {
    needle.is_empty() || row.name.to_lowercase().contains(needle)
}

/// The largest first, the oldest first for the age; then memory, then name.
pub fn compare(a: &ListRow, b: &ListRow, sort: SortKey) -> Ordering {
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
pub fn shape_trail(
    metric: UseMetric,
    mut series: Vec<Option<Column>>,
) -> (Vec<Option<Column>>, f32) {
    let peak = series.iter().flatten().map(|c| c.peak).fold(0.0, f32::max);
    let (low, top, least) = match metric {
        UseMetric::Cpu => (0.0, peak.max(CPU_TRAIL_LEAST_TOP), CPU_TRAIL_FROM),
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
            (0.0, peak.max(TRANSFER_TRAIL_LEAST_TOP), TRANSFER_TRAIL_FROM)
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

/// 128 MB, 256, 512, 1 GB, 2, 4 and so on.
pub fn memory_scale(peak: f32) -> f32 {
    let mut top = SMALLEST_MEMORY_SCALE;
    while (top as f32) < peak && top < u64::MAX >> 1 {
        top *= 2;
    }
    top as f32
}

pub fn parent_of(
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
