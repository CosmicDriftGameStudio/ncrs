use crate::programs::ProgramKey;
use std::path::PathBuf;

use ncrs_i18n::Language;

use super::{ancestors, shape_trail, Depth, Endable, ListData, ListRow};
use crate::page::{ListKind, Looking, RowKey, SortKey, Span};
use crate::program_history::UseMetric;
use crate::programs::{Program, ProgramFacts, ProgramUse, ServiceNote};
use crate::recorder::Recording;
use crate::snapshot::{Snapshot, TaskRow};
use ncrs_ui_kit::history_graph::Column;

const NOW: u64 = 100_000;
const OLD: u64 = 1_000;
const MB: u64 = 1_000_000;

struct Fake {
    name: &'static str,
    cpu: f32,
    memory: u64,
    start: u64,
    processes: Vec<&'static str>,
}

fn fake(name: &'static str, cpu: f32, memory: u64) -> Fake {
    Fake {
        name,
        cpu,
        memory,
        start: OLD,
        processes: vec![name],
    }
}

fn recording(fakes: &[Fake]) -> Recording {
    let mut tasks = Vec::new();
    let mut grouped = Vec::new();
    let mut pid = 10;
    for program in fakes {
        let first = tasks.len();
        let leader = pid;
        for process in &program.processes {
            tasks.push(TaskRow {
                pid,
                start_time: program.start,
                name: (*process).to_owned(),
                user: "anna".to_owned(),
                command: (*process).to_owned(),
                ..TaskRow::default()
            });
            pid += 1;
        }
        grouped.push(Program {
            facts: ProgramFacts {
                name: program.name.to_owned(),
                detail: None,
                folders: vec![PathBuf::from("/code")],
                children: None,
                service: None,
                is_system: false,
                user: "anna".to_owned(),
                command: program.name.into(),
                program: None,
                pid: leader,
                start_time: program.start,
                known_since: program.start,
            },
            usage: ProgramUse {
                cpu: program.cpu,
                memory: program.memory,
                processes: program.processes.len() as u32,
                ..ProgramUse::default()
            },
            members: (first..tasks.len()).collect(),
            zombies: 0,
        });
    }
    let mut recording = Recording {
        latest: Some(Snapshot {
            tasks,
            ..Snapshot::default()
        }),
        grouped,
        ..Recording::default()
    };
    push_round(&mut recording, NOW);
    recording
}

fn push_round(recording: &mut Recording, at: u64) {
    let round = recording
        .grouped
        .iter()
        .map(|program| (program.facts.clone(), program.usage))
        .collect();
    recording.programs.push(at, 2, round);
}

fn looking(kind: ListKind, sort: SortKey) -> Looking {
    Looking {
        kind,
        sort,
        ..Looking::default()
    }
}

fn names(list: &ListData) -> Vec<&str> {
    list.rows.iter().map(|row| row.name.as_str()).collect()
}

fn row<'a>(list: &'a ListData, name: &str) -> &'a ListRow {
    list.rows.iter().find(|row| row.name == name).unwrap()
}

fn cargo() -> Fake {
    Fake {
        processes: vec!["cargo", "rustc", "ld", "cc", "sh", "clang", "ar", "nm"],
        ..fake("cargo build", 14.0, 500 * MB)
    }
}

fn user_program(name: &str) -> ProgramKey {
    ProgramKey {
        name: name.to_owned(),
        is_system: false,
    }
}

#[test]
fn a_row_trail_ends_where_the_big_graphs_end_also_looking_back() {
    let mut recording = recording(&[cargo()]);
    recording.programs = Default::default();
    for at in (NOW - 600..=NOW).step_by(2) {
        push_round(&mut recording, at);
    }
    let back = Looking {
        at: Some(NOW - 300),
        ..looking(ListKind::Programs, SortKey::Cpu)
    };
    let mut list = ListData::collect(&recording, &back, "", NOW, Language::German);
    list.fill_trails(&recording, &back, 0..1, 10, NOW);
    let trail = &list.rows.first().unwrap().trail;
    // Ending at the point looked at would leave the first columns without a measurement.
    assert!(trail.iter().all(Option::is_some), "{trail:?}");
}

#[test]
fn programs_sort_by_processor_and_processes_list_every_task() {
    let recording = recording(&[fake("mail", 1.0, 90 * MB), cargo()]);
    let programs = ListData::collect(
        &recording,
        &looking(ListKind::Programs, SortKey::Cpu),
        "",
        NOW,
        Language::German,
    );
    assert_eq!(names(&programs), ["cargo build", "mail"]);
    let processes = ListData::collect(
        &recording,
        &looking(ListKind::Processes, SortKey::Cpu),
        "",
        NOW,
        Language::German,
    );
    assert_eq!(processes.rows.len(), 9);
}

#[test]
fn the_tree_sums_the_rest_and_opens_it() {
    let recording = recording(&[cargo()]);
    let mut tree = looking(ListKind::Tree, SortKey::Cpu);
    let closed = ListData::collect(&recording, &tree, "", NOW, Language::German);
    assert_eq!((closed.rows.len(), closed.rows[0].open), (1, Some(false)));
    tree.unfolded = Some([user_program("cargo build")].into());
    let list = ListData::collect(&recording, &tree, "", NOW, Language::German);
    assert_eq!(list.rows.len(), 7);
    let more = list.rows.last().unwrap();
    assert_eq!(more.key, RowKey::More(user_program("cargo build")));
    assert_eq!(more.count, 3);
    assert_eq!(more.depth, Depth::Child { last: true });
    tree.opened.insert(user_program("cargo build"));
    let open = ListData::collect(&recording, &tree, "", NOW, Language::German);
    assert_eq!(open.rows.len(), 10);
    let rest = &open.rows[6];
    assert_eq!((rest.open, rest.count), (Some(true), 3));
    assert_eq!(open.rows[1].pid, open.rows[0].pid);
}

#[test]
fn the_filter_finds_a_child_and_shows_its_program_above_it() {
    let recording = recording(&[fake("mail", 1.0, 90 * MB), cargo()]);
    let list = ListData::collect(
        &recording,
        &looking(ListKind::Programs, SortKey::Cpu),
        "RUSTC",
        NOW,
        Language::German,
    );
    assert_eq!(names(&list), ["cargo build", "rustc"]);
}

#[test]
fn growth_puts_growing_first_then_new_then_unchanged() {
    let mut recording = recording(&[
        fake("large", 0.0, 9_000 * MB),
        fake("node", 0.0, 100 * MB),
        Fake {
            start: NOW - 1,
            ..fake("fresh", 0.0, 6_000 * MB)
        },
    ]);
    recording.grouped[1].usage.memory = 500 * MB;
    push_round(&mut recording, NOW + 10);
    let list = ListData::collect(
        &recording,
        &looking(ListKind::Programs, SortKey::Growth),
        "",
        NOW + 10,
        Language::German,
    );
    assert_eq!(names(&list), ["node", "fresh", "large"]);
}

#[test]
fn an_ended_program_stays_in_the_day() {
    let mut recording = recording(&[fake("mail", 1.0, 90 * MB), fake("ccusage", 2.0, MB)]);
    recording.grouped.pop();
    push_round(&mut recording, NOW + 10);
    let day = Looking {
        span: Span::Day,
        ..Looking::default()
    };
    let list = ListData::collect(&recording, &day, "", NOW + 10, Language::German);
    let ended = row(&list, "ccusage");
    assert_eq!(ended.memory, None);
    assert_eq!(ended.end, Endable::Ended);
}

#[test]
fn only_running_programs_of_the_own_user_can_be_ended() {
    let mut recording = recording(&[
        fake("mail", 1.0, MB),
        fake("kernel", 1.0, MB),
        fake("other", 1.0, MB),
        fake("ncrs", 1.0, MB),
    ]);
    recording.grouped[1].facts.is_system = true;
    recording.grouped[2].facts.user = "ben".to_owned();
    let own = std::process::id();
    let tasks = &mut recording.latest.as_mut().unwrap().tasks;
    tasks[3].pid = own;
    let list = ListData::collect(&recording, &Looking::default(), "", NOW, Language::German);
    assert!(matches!(&row(&list, "mail").end, Endable::Yes(request) if request.targets.len() == 1));
    assert_eq!(row(&list, "kernel").end, Endable::System);
    assert_eq!(row(&list, "other").end, Endable::OtherUser);
    assert_eq!(row(&list, "ncrs").end, Endable::Own);
}

#[test]
fn memory_that_does_not_change_draws_a_low_even_line() {
    let flat = Some(Column {
        mean: 41e6,
        peak: 41e6,
    });
    let (columns, max) = shape_trail(UseMetric::Memory, vec![flat; 4]);
    assert!(columns
        .iter()
        .flatten()
        .all(|column| column.peak > 0.0 && column.peak < max / 2.0));
}

#[test]
fn many_processes_are_grouped_and_sorted() {
    let fakes: Vec<Fake> = (0..670)
        .map(|at| Fake {
            processes: vec!["worker", "helper"],
            ..fake(Box::leak(format!("p{at}").into_boxed_str()), at as f32, MB)
        })
        .collect();
    let recording = recording(&fakes);
    let mut tree = looking(ListKind::Tree, SortKey::Cpu);
    tree.unfolded = Some(fakes.iter().map(|fake| user_program(fake.name)).collect());
    let list = ListData::collect(&recording, &tree, "", NOW, Language::German);
    assert_eq!(list.rows.len(), 670 * 3);
    assert_eq!(list.rows[0].name, "p669");
}

#[test]
fn the_filter_finds_a_service_by_its_explanation() {
    let mut recording = recording(&[fake("mds", 1.0, MB), fake("mail", 1.0, MB)]);
    recording.grouped[0].facts.service = Some(ServiceNote::Spotlight);
    let explanation = Language::German.text(ServiceNote::Spotlight.text());
    let list = ListData::collect(
        &recording,
        &Looking::default(),
        explanation,
        NOW,
        Language::German,
    );
    assert_eq!(names(&list), ["mds"]);
}

/// One program that has left `zombies` ended processes behind.
fn leaving(zombies: u32) -> Recording {
    let mut recording = recording(&[fake("cogno", 1.0, MB)]);
    recording.grouped[0].zombies = zombies;
    recording
}

#[test]
fn ended_processes_left_behind_are_said_from_ten_on() {
    for (left, said) in [(9, None), (10, Some(10)), (40, Some(40))] {
        for kind in [ListKind::Programs, ListKind::Tree] {
            let list = ListData::collect(
                &leaving(left),
                &looking(kind, SortKey::Cpu),
                "",
                NOW,
                Language::German,
            );
            assert_eq!(list.rows[0].about.zombies_left, said);
        }
    }
    let past = Looking {
        at: Some(NOW),
        ..Looking::default()
    };
    let list = ListData::collect(&leaving(40), &past, "", NOW, Language::German);
    assert_eq!(list.rows[0].about.zombies_left, None);
}

#[test]
fn an_ended_process_cannot_be_ended() {
    let mut recording = recording(&[fake("cogno", 1.0, MB)]);
    if let Some(latest) = &mut recording.latest {
        latest.tasks.push(TaskRow {
            pid: 90_000,
            parent: latest.tasks.first().map(|task| task.pid),
            name: "<defunct>".to_owned(),
            user: "anna".to_owned(),
            zombie: true,
            ..TaskRow::default()
        });
    }
    let list = ListData::collect(
        &recording,
        &looking(ListKind::Processes, SortKey::Cpu),
        "",
        NOW,
        Language::German,
    );
    let ended: Vec<_> = list.rows.iter().filter(|row| row.zombie).collect();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].end, Endable::Ended);
    assert_eq!(ended[0].about.program.as_deref(), Some("cogno"));
}

fn task(pid: u32, parent: u32, path: &str, user: &str) -> TaskRow {
    TaskRow {
        pid,
        parent: Some(parent),
        start_time: u64::from(pid),
        name: path.rsplit('/').next().unwrap().to_owned(),
        user: user.to_owned(),
        command: path.to_owned(),
        program: Some(PathBuf::from(path)),
        ..TaskRow::default()
    }
}

fn listed(tasks: Vec<TaskRow>) -> ListData {
    let snapshot = Snapshot {
        tasks,
        ..Snapshot::default()
    };
    let recording = Recording::of(snapshot, Vec::new(), NOW);
    ListData::collect(&recording, &Looking::default(), "", NOW, Language::German)
}

#[test]
fn ending_an_app_never_takes_the_service_of_the_same_name() {
    let app = "/System/Applications/Photos.app/Contents/MacOS/Photos";
    let service = "/System/Library/PrivateFrameworks/PhotoLibraryServices.framework/photolibraryd";
    for (app_pid, service_pid) in [(10, 11), (11, 10)] {
        let list = listed(vec![
            task(app_pid, 1, app, "anna"),
            task(service_pid, 1, service, "anna"),
        ]);
        let ends: Vec<_> = list
            .rows
            .iter()
            .map(|row| (row.about.is_system, row.end.clone()))
            .collect();
        assert!(ends.contains(&(true, Endable::System)), "{ends:?}");
        assert!(
            ends.iter()
                .any(|(_, end)| matches!(end, Endable::Yes(request)
                if request.targets.iter().map(|target| target.pid).eq([app_pid]))),
            "{ends:?}"
        );
    }
}

#[test]
fn the_question_counts_only_what_will_be_ended_and_knows_every_folder() {
    let own = std::process::id();
    let mut leader = task(10, 1, "/opt/build", "anna");
    leader.folder = Some("/work/a".into());
    let mut helper = task(11, 10, "/opt/helper", "anna");
    helper.folder = Some("/work/b".into());
    let mut ncrs = task(own, 1, "/opt/ncrs", "anna");
    ncrs.parent = Some(15);
    let list = listed(vec![
        leader,
        helper,
        task(12, 10, "/opt/tool", "anna"),
        task(13, 10, "/System/Library/CoreServices/tcpdump", "anna"),
        task(14, 10, "/opt/other", "ben"),
        task(15, 1, "/bin/zsh", "anna"),
        ncrs,
    ]);
    let Endable::Yes(request) = &row(&list, "build").end else {
        panic!("{:?}", list.rows);
    };
    let pids: Vec<u32> = request.targets.iter().map(|target| target.pid).collect();
    assert_eq!(pids, [10, 11, 12]);
    assert_eq!(request.folders.len(), 2);
    assert!(!request.takes_ncrs_along);
    let Endable::Yes(shell) = &row(&list, "zsh").end else {
        panic!("{:?}", list.rows);
    };
    assert!(shell.takes_ncrs_along, "ncrs was started from this shell");
}

#[test]
fn the_chain_goes_on_past_a_login_whose_parent_the_list_does_not_tell() {
    // Terminal 10, login 11, zsh 12, ncrs 13.
    let listed = |pid: u32| match pid {
        13 => Some(12),
        12 => Some(11),
        10 => Some(1),
        _ => None,
    };
    let chain = ancestors(13, listed, |pid| (pid == 11).then_some(10));
    assert_eq!(chain, [12, 11, 10, 1].into_iter().collect());
}

#[test]
fn a_group_with_processes_of_the_own_user_ends_those_alone_whoever_is_oldest() {
    let task = |pid: u32, app: &str, user: &str| TaskRow {
        pid,
        start_time: u64::from(pid % 1_000),
        name: format!("{app}{pid}"),
        user: user.to_owned(),
        command: format!("{user}-{pid}"),
        program: Some(PathBuf::from(format!("/Applications/{app}.app/x{pid}"))),
        ..TaskRow::default()
    };
    let own = std::process::id();
    let mut recording = recording(&[]);
    let tasks = vec![
        task(10, "Sim", "root"),
        task(30, "Sim", "anna"),
        task(20, "Sim", "anna"),
        task(40, "Daemon", "root"),
        TaskRow {
            user: "anna".to_owned(),
            ..task(own, "ncrs", "anna")
        },
    ];
    recording.grouped = crate::programs::group_programs(&tasks, 12);
    recording.latest.as_mut().unwrap().tasks = tasks;
    let list = ListData::collect(&recording, &Looking::default(), "", NOW, Language::German);
    let Endable::Yes(request) = &row(&list, "Sim").end else {
        panic!("{:?}", row(&list, "Sim").end);
    };
    let targets: Vec<u32> = request.targets.iter().map(|target| target.pid).collect();
    assert_eq!(
        targets,
        [20, 30],
        "the leading one first, root's left alone"
    );
    assert_eq!(
        request.left_running, 1,
        "the question says that one goes on"
    );
    assert_eq!(request.since, 20);
    let sim = recording
        .grouped
        .iter()
        .find(|program| program.facts.name == "Sim")
        .unwrap();
    assert_eq!((sim.facts.pid, &*sim.facts.command), (20, "anna-20"));
    assert_eq!(row(&list, "Daemon").end, Endable::OtherUser);
}

#[test]
fn a_child_under_a_mean_shows_no_value_of_the_moment() {
    let mut recording = recording(&[cargo()]);
    for task in &mut recording.latest.as_mut().unwrap().tasks {
        task.cpu = Some(90.0);
    }
    let day = Looking {
        span: Span::Day,
        ..looking(ListKind::Programs, SortKey::Cpu)
    };
    let list = ListData::collect(&recording, &day, "rustc", NOW, Language::German);
    let child = row(&list, "rustc");
    assert_eq!((child.cpu, child.read, child.written), (None, None, None));
}

#[test]
fn a_program_of_which_only_parts_of_the_system_are_own_cannot_be_ended() {
    let mut recording = recording(&[fake("helper", 1.0, MB)]);
    recording.latest.as_mut().unwrap().tasks[0].user = "root".to_owned();
    for kind in [ListKind::Programs, ListKind::Processes] {
        let looking = looking(kind, SortKey::Cpu);
        let list = ListData::collect(&recording, &looking, "", NOW, Language::German);
        assert_eq!(row(&list, "helper").end, Endable::System, "{kind:?}");
    }
}

#[test]
fn what_is_written_about_as_fast_as_a_copy_is_the_copy() {
    let named = |unlisted, copy| {
        let mut list = ListData {
            unlisted_written: Some(unlisted),
            ..ListData::default()
        };
        list.name_copy(copy);
        list.unlisted_is_copy
    };
    assert!(named(50, Some(100)) && named(150, Some(100)));
    assert!(!named(49, Some(100)) && !named(151, Some(100)) && !named(100, None));
}

#[test]
fn what_one_process_read_does_not_depend_on_the_width_of_its_graph() {
    let mut recording = recording(&[fake("cogno", 1.0, MB)]);
    let tasks = [TaskRow {
        pid: 10,
        start_time: OLD,
        read_per_second: Some(10 * MB),
        ..TaskRow::default()
    }];
    recording.trails.push(NOW - 20, &tasks, 1);
    recording.trails.push(NOW - 10, &tasks, 1);
    let day = Looking {
        span: Span::Day,
        ..looking(ListKind::Processes, SortKey::Cpu)
    };
    let mut list = ListData::collect(&recording, &day, "", NOW, Language::German);
    let key = list.rows[0].key.clone();
    let mut read = |columns| {
        list.detail_of(&recording, &day, Some(&key), columns, NOW);
        list.detail.as_ref().map(|detail| detail.read)
    };
    // The trail keeps KiB: 20 s at the rate as it is kept.
    let kept = (10 * MB).div_ceil(1024) * 1024;
    assert_eq!((read(40), read(100)), (Some(20 * kept), Some(20 * kept)));
}
