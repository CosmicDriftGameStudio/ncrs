//! The page as the draft shows it, drawn from a recording made up here.

use std::path::PathBuf;
#[cfg(not(feature = "sandbox"))]
use std::time::Instant;

use iced::Size;
use iced_test::Simulator;
use ncrs_i18n::Language;
use ncrs_os_probe::{CoreKinds, Pressure};
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
use ncrs_ui_kit::theme;

use crate::*;

/// 2026-12-23 14:32 in Berlin, the zone of `.cargo/config.toml`.
pub const NOW: u64 = 1_798_032_720;
const DRAFT: Size = Size::new(1740.0, 1130.0);
const GIB: f32 = 1_073_741_800.0;
const MB: u64 = 1_000_000;
const CORES: usize = 12;

/// Stretches of seconds before now in which `cargo build` ran; the draft's.
const BUILDS: [(u64, u64); 4] = [(372, 0), (2950, 2480), (6900, 6100), (16200, 15600)];

/// Which of the builds was running `ago` seconds before [`NOW`].
pub(in crate::tests) fn build_of(ago: u64) -> Option<usize> {
    BUILDS
        .iter()
        .position(|&(from, to)| ago <= from && ago >= to)
}
const ASLEEP: (u64, u64) = (51_000, 19_600);

fn building(ago: u64) -> bool {
    build_of(ago).is_some()
}

/// Name, processes, share of all cores, GiB, started seconds ago, where it lies.
type Program = (&'static str, u32, f32, f32, u64, &'static str);

const PROGRAMS: [Program; 16] = [
    (
        "Simulator",
        96,
        5.6,
        3.1,
        19_200,
        "/Applications/Simulator.app/Contents/MacOS",
    ),
    (
        "OrbStack",
        3,
        4.7,
        2.5,
        90_000,
        "/Applications/OrbStack.app/Contents/MacOS",
    ),
    ("claude", 16, 1.0, 4.3, 21_100, "/Users/anna/.local/bin"),
    (
        "Xcode",
        48,
        1.6,
        1.3,
        19_300,
        "/Applications/Xcode.app/Contents/MacOS",
    ),
    ("bun", 12, 0.9, 1.0, 16_000, "/Users/anna/.bun/bin"),
    ("node", 1, 0.1, 1.1, 260_000, "/opt/homebrew/bin"),
    (
        "Brave Browser",
        36,
        0.7,
        2.2,
        95_000,
        "/Applications/Brave Browser.app/Contents/MacOS",
    ),
    (
        "Mail",
        3,
        0.1,
        0.3,
        96_000,
        "/System/Applications/Mail.app/Contents/MacOS",
    ),
    (
        "Discord",
        7,
        0.1,
        0.22,
        97_000,
        "/Applications/Discord.app/Contents/MacOS",
    ),
    (
        "Steam",
        8,
        0.1,
        0.14,
        98_000,
        "/Applications/Steam.app/Contents/MacOS",
    ),
    (
        "WhatsApp",
        2,
        0.1,
        0.14,
        99_000,
        "/Applications/WhatsApp.app/Contents/MacOS",
    ),
    (
        "Zed Preview",
        5,
        0.2,
        0.6,
        92_000,
        "/Applications/Zed Preview.app/Contents/MacOS",
    ),
    (
        "Terminal",
        9,
        0.0,
        0.1,
        93_000,
        "/System/Applications/Utilities/Terminal.app/Contents/MacOS",
    ),
    (
        "WindowServer",
        1,
        2.2,
        0.4,
        100_000,
        "/System/Library/PrivateFrameworks/SkyLight.framework/Resources",
    ),
    ("logd", 2, 0.1, 0.02, 100_000, "/usr/libexec"),
    ("airportd", 1, 0.1, 0.04, 100_000, "/usr/libexec"),
];

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

pub fn process(pid: u32, name: &str, folder: &str, user: &str) -> TaskRow {
    TaskRow {
        pid,
        start_time: NOW - 3_600,
        name: name.to_owned(),
        user: user.to_owned(),
        cpu: Some(0.0),
        command: format!("{folder}/{name}"),
        program: Some(PathBuf::from(folder).join(name)),
        ..TaskRow::default()
    }
}

/// The processes `ago` seconds before now.
fn processes(ago: u64, busy: bool) -> Vec<TaskRow> {
    let mut tasks = Vec::new();
    let mut pid = 600;
    for (name, count, share, gib, started, folder) in PROGRAMS {
        let system = matches!(name, "WindowServer" | "logd" | "airportd");
        for _ in 0..count {
            pid += 7;
            let grown = match name {
                "node" => (1.0 - ago as f32 / 9_900.0).max(0.3),
                "claude" => (1.0 - ago as f32 / 22_000.0).max(0.25),
                "bun" => (1.0 - ago as f32 / 17_000.0).max(0.2),
                _ => 1.0,
            };
            tasks.push(TaskRow {
                start_time: NOW - started,
                cpu: Some(share * CORES as f32 / count as f32),
                resident: (gib * grown * GIB / count as f32) as u64,
                written_per_second: (name == "Mail").then_some(200_000),
                ..process(pid, name, folder, if system { "root" } else { "anna" })
            });
        }
    }
    let own = TaskRow {
        start_time: NOW - 21_600,
        cpu: Some(0.4 * CORES as f32),
        resident: 123 * 0x0010_0000,
        ..process(
            std::process::id(),
            "ncrs",
            "/Applications/ncrs.app/Contents/MacOS",
            "anna",
        )
    };
    tasks.push(own);
    // What was started by hand: its command, its folder and the shell it came from.
    let terminal = tasks.iter().find(|task| task.name == "Terminal");
    let shell = TaskRow {
        start_time: NOW - 93_000,
        parent: terminal.map(|task| task.pid),
        ..process(4_990, "zsh", "/bin", "anna")
    };
    for task in &mut tasks {
        let (command, folder) = match task.name.as_str() {
            "node" => (
                "node /Users/anna/code/shop/node_modules/.bin/vite dev",
                "code/shop",
            ),
            "claude" => ("claude --resume", "code/ncrs"),
            "bun" => ("bun run test --watch", "code/shop"),
            _ => continue,
        };
        command.clone_into(&mut task.command);
        task.folder = Some(home().join(folder));
        task.parent = Some(shell.pid);
    }
    let shell_pid = shell.pid;
    tasks.push(shell);
    let build = build_of(ago).map(|at| BUILDS[at]);
    if let Some((began, _)) = build.filter(|_| busy) {
        let project = home().join("code/ncrs");
        let cargo = TaskRow {
            start_time: NOW - began,
            parent: Some(shell_pid),
            cpu: Some(1.3 * CORES as f32),
            resident: (0.4 * GIB) as u64,
            read_per_second: Some(21 * MB),
            written_per_second: Some(63 * MB),
            command: "cargo build --release -p ncrs".to_owned(),
            folder: Some(project.clone()),
            ..process(5_000, "cargo", "/Users/anna/.cargo/bin", "anna")
        };
        let crates = [
            "ncrs_ui_kit",
            "ncrs_monitor",
            "ncrs_files",
            "ncrs_index",
            "iced_widget",
            "ncrs_core",
        ];
        for (child, built) in (0..13).zip(crates.iter().cycle()) {
            // The same share of the whole, spread unevenly.
            let part = (19 - child) as f32 / 169.0;
            tasks.push(TaskRow {
                start_time: NOW - began + 2,
                cpu: Some(60.0 * part * CORES as f32),
                resident: (5.9 * part * GIB) as u64,
                command: format!("rustc --crate-name {built} --edition=2021"),
                parent: Some(cargo.pid),
                folder: Some(project.clone()),
                ..process(5_010 + child, "rustc", "/Users/anna/.rustup/bin", "anna")
            });
        }
        tasks.push(cargo);
    }
    for task in &mut tasks {
        let running = (NOW - ago).saturating_sub(task.start_time);
        let used = task.cpu.unwrap_or(0.0) / 100.0 * running as f32;
        task.cpu_seconds = (used as u64).max(2);
    }
    tasks
}

pub fn drive(name: &str, mount: &str, total: u64, free: u64) -> DriveRow {
    DriveRow {
        name: name.to_owned(),
        mount: PathBuf::from(mount),
        file_system: "apfs".to_owned(),
        total,
        available: free,
        read_per_second: Some(0),
        written_per_second: Some(0),
        is_system_volume: false,
        read_only: false,
        removable: false,
        device: name.to_owned(),
        busy: None,
    }
}

/// What is read and written now.
fn disk_rate(busy: bool) -> (u64, u64) {
    if busy {
        (21 * MB, 186 * MB)
    } else {
        (MB, 2 * MB)
    }
}

fn drives(busy: bool) -> Vec<DriveRow> {
    const GB: u64 = 1_000 * MB;
    let mut system = drive("Macintosh HD", "/", 994 * GB, 47 * GB);
    let (read, written) = disk_rate(busy);
    system.read_per_second = Some(read);
    system.written_per_second = Some(written);
    vec![
        system,
        drive("T7 Fotos", "/Volumes/T7 Fotos", 2_000 * GB, 758 * GB),
        drive("Backup", "/Volumes/Backup", 2_100 * GB, 1_200 * GB),
    ]
}

/// The 1 minute mean as the system would tell it: it climbs for about a minute once a stretch
/// begins, moves while it lasts and falls off after it.
fn one_minute_load(ago: u64, busy: &impl Fn(u64) -> bool) -> f32 {
    const CALM: f32 = 8.4;
    let latest = BUILDS
        .iter()
        .find(|&&(from, to)| from >= ago && busy(to))
        .copied();
    let Some((from, to)) = latest else {
        return CALM;
    };
    // 68 now, between 35 and 90 before; the earliest build swamped the computer.
    let at_work = |then: u64| {
        if from == BUILDS[3].0 {
            140.0
        } else {
            62.5 + 27.5 * (then as f32 / 47.0 + f32::asin(0.2)).sin()
        }
    };
    let climbed = |seconds: u64, towards: f32| {
        CALM + (towards - CALM) * (1.0 - (-(seconds as f32) / 25.0).exp())
    };
    if ago >= to {
        climbed(from - ago, at_work(ago))
    } else {
        CALM + (climbed(from - to, at_work(to)) - CALM) * (-((to - ago) as f32) / 90.0).exp()
    }
}

fn sample(ago: u64, busy: bool, one: f32) -> Sample {
    let wave =
        |period: u64| ((ago.checked_div(period).unwrap_or(0) * 7_919 + 5) % 11) as f32 / 11.0;
    let burst = (120..230).contains(&ago);
    let scan = (444..478).contains(&ago);
    Sample {
        at: NOW - ago,
        cpu: if busy {
            84.0 + 16.0 * wave(20)
        } else {
            17.0 + 6.0 * wave(30)
        },
        memory: ((if busy { 29.5 } else { 24.4 } + wave(70)) * GIB) as u64,
        swap: (12.6 * GIB) as u64,
        pressure: Some(if busy { 38.0 } else { 22.0 }),
        pressure_raised: false,
        received: if burst {
            38 * MB + (4.0 * wave(10)) as u64 * MB
        } else {
            (900_000.0 * wave(10)) as u64
        },
        sent: (400_000.0 * wave(20)) as u64,
        read: if scan {
            1_100 * MB
        } else if busy {
            21 * MB
        } else {
            MB
        },
        written: if busy {
            150 * MB + (80.0 * wave(10)) as u64 * MB
        } else {
            2 * MB
        },
        gpu: Some(14.0 + 14.0 * wave(20)),
        hottest: Some(if busy { 76.0 } else { 54.0 }),
        load: Some(if busy {
            [one, 59.0, 29.0]
        } else {
            [one, 7.1, 6.0]
        }),
    }
}

fn snapshot(busy: bool) -> Snapshot {
    let (percent, floor) = if busy { (87.0, 84.0) } else { (20.0, 15.0) };
    let network = |name: &str, received, sent| NetworkRow {
        name: name.to_owned(),
        received_per_second: Some(received),
        transmitted_per_second: Some(sent),
        has_traffic: received + sent > 0,
    };
    let memory = |total: u64, used: u64| Usage {
        total: total << 30,
        used: used << 30,
        free: (total - used) << 30,
    };
    Snapshot {
        host: Some(HostInfo {
            name: "studio".to_owned(),
            os: "macOS 27.2".to_owned(),
            kernel: "27.2.0".to_owned(),
            arch: "arm64".to_owned(),
            uptime_seconds: Some(3 * 86_400 + 4 * 3_600),
        }),
        cpu: Some(CpuInfo {
            brand: "Apple M4 Pro".to_owned(),
            cores: CORES,
            percent: Some(percent),
            per_core: (0..CORES)
                .map(|core| floor + (core % 3) as f32 * 5.0)
                .collect(),
            kinds: Some(CoreKinds {
                efficient: 4,
                fast: 8,
                efficient_first: true,
            }),
        }),
        memory: Some(memory(48, 31)),
        swap: Some(memory(16, 13)),
        load: Some(LoadInfo {
            one: 26.7,
            five: 12.1,
            fifteen: 6.0,
        }),
        networks: vec![network("en0", 900_000, 400_000), network("utun4", 0, 0)],
        sensors: vec![SensorRow {
            label: "CPU die".to_owned(),
            celsius: 76.0,
        }],
        tasks: processes(0, busy),
        pressure: Some(Pressure {
            percent: 38.0,
            raised: false,
        }),
        gpu_percent: Some(24.0),
        disk: Some(DiskRate {
            read: disk_rate(busy).0,
            written: disk_rate(busy).1,
        }),
    }
}

/// A day on Marc's computer, up to now.
pub fn recorded() -> Recording {
    recorded_with(building)
}

fn recorded_with(busy: impl Fn(u64) -> bool) -> Recording {
    recorded_as(busy, |_, _| {})
}

fn recorded_as(busy: impl Fn(u64) -> bool, change: impl Fn(u64, &mut Sample)) -> Recording {
    let mut recording = Recording::of(snapshot(busy(0)), drives(busy(0)), NOW);
    recording.history = History::default();
    recording.programs = ProgramHistory::default();
    let mut rounds = std::collections::HashMap::new();
    for step in (0..8_640).rev() {
        let ago = step * 10;
        if ago < ASLEEP.0 && ago > ASLEEP.1 {
            continue;
        }
        let mut seen = sample(ago, busy(ago), one_minute_load(ago, &busy));
        change(ago, &mut seen);
        let cores: Vec<f32> = (0..CORES)
            .map(|core| seen.cpu * if core < 4 { 1.0 } else { 0.8 })
            .collect();
        recording.history.push(seen, &cores);
        // The programs only change when a build starts or ends, or node has grown.
        let (tasks, programs) = rounds
            .entry((busy(ago), ago.min(22_200).checked_div(600)))
            .or_insert_with(|| {
                let tasks = processes(ago, busy(ago));
                let programs: Vec<_> = group_programs(&tasks, CORES)
                    .into_iter()
                    .map(|program| (program.facts, program.usage))
                    .collect();
                (tasks, programs)
            });
        recording.programs.push(NOW - ago, 10, programs.clone());
        if ago <= 600 {
            recording.trails.push(NOW - ago, tasks, CORES);
        }
    }
    recording
}

pub fn ctx(window: Size) -> Ctx {
    Ctx {
        window_size: window,
        unix_now: NOW,
        lang: Language::German,
        ..crate::tests::ctx()
    }
}

/// The page as it opens on the recording.
pub fn opened(window: Size) -> State {
    opened_on(recorded(), window)
}

fn opened_on(recording: Recording, window: Size) -> State {
    let mut state = State {
        recorder: Some(Recorder::detached()),
        ..State::default()
    };
    state.set_space_facts(SpaceFacts {
        warn_from_percent: 90,
        home: Some(home()),
        key: "\u{2325}\u{2318}P".to_owned(),
        warn_drives: None,
    });
    let _ = update(&mut state, MonitorMessage::Toggle, &ctx(window));
    state.show_recording(recording, &ctx(window));
    state
}

fn matches_image(state: &State, window: Size, name: &str) {
    let palette = ThemePreset::DEFAULT.palette();
    let view_ctx = ViewCtx {
        disk_warning: Some(95),
        space_key: "\u{2325}\u{2318}P",
        lang: Language::German,
        palette: &palette,
        window_size: window,
        panes: SavedPanes::default(),
    };
    let mut layers = iced::widget::stack![view(state, view_ctx)];
    if let Some(dialog) = dialog_view(state, view_ctx) {
        layers = layers.push(ncrs_ui_kit::kit::scrim(dialog));
    }
    let content = iced::widget::container(layers)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(theme::root(&palette));
    let mut simulator = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        window,
        content,
    );
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .expect("the page draws")
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .expect("the image can be read");
    assert!(matches, "{name} differs from its image");
}

#[cfg(not(feature = "sandbox"))]
fn send(state: &mut State, message: MonitorMessage) {
    let _ = update(state, message, &ctx(DRAFT));
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn now_matches_its_picture() {
    let mut recording = recorded();
    let mut tasks = processes(0, true);
    // The build has left 40 ended processes behind.
    tasks.extend((0..40).map(|left| TaskRow {
        parent: Some(5_000),
        zombie: true,
        ..process(6_000 + left, "rustc", "/Users/anna/.rustup/bin", "anna")
    }));
    recording.grouped = group_programs(&tasks, CORES);
    if let Some(latest) = &mut recording.latest {
        latest.tasks = tasks;
    }
    matches_image(&opened_on(recording, DRAFT), DRAFT, "monitor-now");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_time_without_a_queue_matches_its_picture() {
    let state = opened_on(recorded_with(|_| false), DRAFT);
    matches_image(&state, DRAFT, "monitor-quiet");
}

/// A calm computer on which pictures go to a slow external drive for a minute.
/// `finder` while the program that copies says itself what it moves.
fn copying_to_a_slow_drive(finder: bool) -> Recording {
    const RATE: u64 = 90 * MB;
    let mut recording = recorded_as(
        |_| false,
        |ago, seen| {
            if ago <= 60 {
                (seen.read, seen.written) = (RATE, RATE);
            }
        },
    );
    const FINDER: &str = "/System/Library/CoreServices/Finder.app/Contents/MacOS";
    let mut tasks = processes(0, false);
    if finder {
        tasks.push(TaskRow {
            cpu: Some(4.0),
            resident: 0x0800_0000,
            read_per_second: Some(RATE),
            written_per_second: Some(RATE),
            ..process(5_900, "Finder", FINDER, "anna")
        });
    }
    recording.grouped = group_programs(&tasks, CORES);
    let programs: Vec<_> = group_programs(&tasks, CORES)
        .into_iter()
        .map(|program| (program.facts, program.usage))
        .collect();
    for ago in (0..=60).rev().step_by(10) {
        recording.programs.push(NOW - ago, 10, programs.clone());
        recording.trails.push(NOW - ago, &tasks, CORES);
    }
    if let Some(latest) = &mut recording.latest {
        latest.tasks = tasks;
    }
    let mut rows = drives(false);
    for row in &mut rows {
        let (read, written, reading, writing) = match row.name.as_str() {
            "Macintosh HD" => (RATE, 0, 0.1, 0.0),
            "T7 Fotos" => (0, RATE, 0.0, 0.9),
            _ => continue,
        };
        row.read_per_second = Some(read);
        row.written_per_second = Some(written);
        row.busy = Some(DriveBusy { reading, writing });
        row.removable = row.name == "T7 Fotos";
    }
    recording.drive_rounds = std::iter::repeat_n(rows.clone(), crate::copying::ROUNDS).collect();
    recording.drives = rows;
    if let Some(latest) = &mut recording.latest {
        latest.disk = Some(DiskRate {
            read: RATE,
            written: RATE,
        });
    }
    recording
}

/// A calm computer on which pictures go to a slow external drive for a minute.
#[cfg(not(feature = "sandbox"))]
#[test]
fn a_copy_matches_its_picture() {
    let recording = copying_to_a_slow_drive(true);
    matches_image(&opened_on(recording, DRAFT), DRAFT, "monitor-copy");
}

#[test]
fn a_copy_nobody_can_be_named_for_is_still_told() {
    let unnamed = opened_on(copying_to_a_slow_drive(false), DRAFT);
    assert!(unnamed.head.verdict.lead.starts_with("Kopie von "));
    assert!(unnamed.list.unlisted_is_copy);
    let named = opened_on(copying_to_a_slow_drive(true), DRAFT);
    assert!(named.head.verdict.lead.starts_with("Finder kopiert von "));
    assert!(!named.list.unlisted_is_copy);
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_day_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    matches_image(&state, DRAFT, "monitor-day");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn looking_back_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetSpan(Span::Hour));
    send(
        &mut state,
        MonitorMessage::LookAt {
            at: NOW - 2_700,
            sort: None,
        },
    );
    matches_image(&state, DRAFT, "monitor-back");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn all_processes_match_their_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetKind(ListKind::Processes));
    // This app's row carries the number of the test run.
    for row in state.list.rows.iter_mut().filter(|row| row.own) {
        row.pid = 4_200;
    }
    matches_image(&state, DRAFT, "monitor-processes");
}

/// The one picture with somebody walking.
#[cfg(not(feature = "sandbox"))]
#[test]
fn the_tree_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetKind(ListKind::Tree));
    state.head.cpu.walk = Some(ncrs_ui_kit::pixel_words::Walk {
        who: ncrs_ui_kit::pixel_words::Walker::Cat,
        since: Instant::now(),
        held: Some(ncrs_ui_kit::pixel_words::STEP * 150),
    });
    matches_image(&state, DRAFT, "monitor-tree");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn growth_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    send(&mut state, MonitorMessage::SortBy(SortKey::Growth));
    matches_image(&state, DRAFT, "monitor-growth");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_question_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::AskEnd);
    assert!(state.dialog_is_open());
    matches_image(&state, DRAFT, "monitor-ask");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_small_window_matches_its_picture() {
    let window = Size::new(1100.0, 700.0);
    matches_image(&opened(window), window, "monitor-small");
}

#[cfg(feature = "sandbox")]
#[test]
fn the_app_store_page_matches_its_picture() {
    // The sandbox lists no processes, so nothing was recorded about programs.
    let mut recording = recorded();
    recording.programs = ProgramHistory::default();
    recording.trails = Default::default();
    recording.grouped = Vec::new();
    if let Some(latest) = &mut recording.latest {
        latest.tasks = Vec::new();
    }
    let state = opened_on(recording, DRAFT);
    assert!(state.head.cpu.names.is_empty());
    matches_image(&state, DRAFT, "monitor-store");
}

/// The size of the window the columns once cut their words in.
#[cfg(not(feature = "sandbox"))]
#[test]
fn a_medium_window_matches_its_picture() {
    let window = Size::new(1372.0, 925.0);
    let mut state = opened(window);
    state.list.unlisted = Some(35);
    for row in state.list.rows.iter_mut().skip(1).take(1) {
        row.about.zombies_left = Some(41);
    }
    if let Some(detail) = &mut state.list.detail {
        detail.growth = crate::program_history::Growth::By(100 * MB as i64);
    }
    matches_image(&state, window, "monitor-medium");
}
