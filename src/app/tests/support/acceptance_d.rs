//! The Platz boards as whole-app pictures: the drive of the design boards, a fixed clock and
//! the panels the boards show in their tab strip.

use crate::app::*;
use ncrs_space::decide::{DownloadGroups, DownloadItem, DuplicateSet, Matched};
use ncrs_space::{Group, Holder, InstalledApp, LogRow, RunLog, Skip, UseCheck, VersionRelation};
use ncrs_space_view::{DecideMessage, Message as SpaceMessage};
use std::time::{Duration, SystemTime};

const GB: u64 = 1_000_000_000;
const MB: u64 = 1_000_000;
const HOME: &str = "/Users/marc";

/// The moment of every picture: 2026-11-27 14:20 local time.
pub(in crate::app) fn board_now() -> SystemTime {
    use chrono::TimeZone as _;
    SystemTime::from(
        chrono::Local
            .with_ymd_and_hms(2026, 11, 27, 14, 20, 0)
            .single()
            .expect("a local time that exists"),
    )
}

#[derive(Debug)]
struct FixedClock(SystemTime);

impl ncrs_pipeline::Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

/// The window of the boards, in German, with Marc's home folder and a clock that stands still.
pub(in crate::app) fn board_app() -> App {
    let mut app = App::with_fixed_panels();
    dress(&mut app);
    app
}

fn dress(app: &mut App) {
    app.set_language(Language::German);
    app.apply_window_size(iced::Size::new(1740.0, 1130.0));
    app.home = PathBuf::from(HOME);
    app.wall_clock = Arc::new(FixedClock(board_now()));
    app.panels = Panels::new(
        PanelState::new(PathBuf::from("/Users/marc/code/ncrs")),
        PanelState::new(PathBuf::from("/Users/marc/Downloads")),
        PanelSide::Left,
    );
}

/// The drive of the boards. The boards write "nach Aufräumen 213 GB frei" next to "78 GB frei"
/// and "134 GB" safe: the bytes behind those rounded numbers are 78,2 and 134,4 GB.
pub(in crate::app) fn board_scan() -> Arc<ncrs_space::Scan> {
    const TENTH: u64 = 100_000_000;
    let mut scan = (*ncrs_space::test_support::board_scan(board_now(), true)).clone();
    scan.volume.available += 2 * TENTH;
    if let Some(first) = scan.entries.first_mut() {
        first.size.bytes += 3 * TENTH;
    }
    let last_used = board_now() - Duration::from_secs(6 * 86_400);
    for safe in scan
        .entries
        .iter_mut()
        .filter(|entry| entry.group == Group::Safe)
    {
        safe.facts.use_check = UseCheck::Free;
        safe.facts.last_used = Some(last_used);
    }
    Arc::new(scan)
}

fn space(app: &mut App, message: SpaceMessage) {
    drop(app.update_space(message));
}

/// The Platz tab opened and answered by a measure of the board drive.
pub(in crate::app) fn platz_app() -> App {
    let mut app = board_app();
    drop(app.open_space());
    let run = app.space.as_ref().expect("the tab is open").scan_run();
    space(
        &mut app,
        SpaceMessage::Scanned {
            run,
            scan: Some(board_scan()),
        },
    );
    app
}

/// "Alle sicheren löschen" pressed: the question before the run.
pub(in crate::app) fn confirm_app() -> App {
    let mut app = platz_app();
    space(&mut app, SpaceMessage::DeleteSafe);
    app
}

fn tenths(count: u64) -> u64 {
    count * 100_000_000
}

fn log_rows() -> Vec<LogRow> {
    let used = Some(board_now() - Duration::from_secs(8 * 86_400));
    let done = |location: &str, bytes: u64| LogRow {
        path: PathBuf::from(location),
        size: bytes,
        outcome: Ok(bytes),
        last_used: used,
        use_checked: true,
    };
    vec![
        done("/Users/marc/.cargo-target/ncrs", tenths(1013)),
        done("/Users/marc/.cargo-target/ncrs-a", tenths(49)),
        done("/Users/marc/.cargo-target/ncrs-eval", tenths(36)),
        done("/Users/marc/.cargo-target/ncrs-fix-rest-a", tenths(23)),
        done("/Users/marc/Library/Caches/Mozilla.sccache", tenths(100)),
        done("/Users/marc/Library/Caches/Yarn", tenths(45)),
        LogRow {
            path: PathBuf::from("/Users/marc/Library/Caches/Homebrew"),
            size: tenths(21),
            outcome: Err(Skip::ToolRunning(Holder {
                pid: 4242,
                name: "brew".to_owned(),
            })),
            last_used: None,
            use_checked: false,
        },
        done("/Users/marc/Library/Developer/CoreSimulator", tenths(57)),
    ]
}

fn log_lines(rows: &[LogRow]) -> Vec<String> {
    let started = board_now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let mut lines = vec![format!(
        "# run\tstarted={started}\tfinished={}\tfreed=0",
        started + 64
    )];
    for (place, row) in rows.iter().enumerate() {
        let at = started + 11 + place as u64 * 6;
        let outcome = match &row.outcome {
            Ok(freed) => format!("freed\t{freed}"),
            Err(_) => "skipped\ttool-running brew 4242".to_owned(),
        };
        lines.push(format!(
            "{at}\t{}\t{}\t{outcome}",
            row.path.display(),
            row.size
        ));
        if row.outcome.is_ok() {
            lines.push(format!(
                "# detail\t{}\tuse-checked\t{}",
                row.path.display(),
                started - 8 * 86_400
            ));
        }
    }
    lines
}

/// The run of the board is finished: Homebrew skipped because brew runs, the cursor on its row.
pub(in crate::app) fn result_app() -> App {
    let mut app = confirm_app();
    space(&mut app, SpaceMessage::ConfirmAccept);
    let run = app
        .space
        .as_ref()
        .and_then(|state| state.running())
        .expect("the run started")
        .run;
    let rows = log_rows();
    let freed: u64 = rows
        .iter()
        .filter_map(|row| row.outcome.as_ref().ok())
        .sum();
    let free_after = 78 * GB + freed;
    let lines = log_lines(&rows);
    let log = Arc::new(RunLog {
        started: board_now(),
        finished: board_now() + Duration::from_secs(64),
        rows,
    });
    let finished = ncrs_space_view::Finished {
        run,
        log: Arc::clone(&log),
        free_after: Some(free_after),
        log_error: None,
    };
    space(&mut app, SpaceMessage::RunFinished(finished));
    space(&mut app, SpaceMessage::LogRead(lines));
    let again = app.space.as_ref().expect("the tab is open").scan_run();
    let mut scan = (*board_scan()).clone();
    scan.volume.available = free_after;
    space(
        &mut app,
        SpaceMessage::Scanned {
            run: again,
            scan: Some(Arc::new(scan)),
        },
    );
    space(
        &mut app,
        SpaceMessage::RowPressed(PathBuf::from("/Users/marc/Library/Caches/Homebrew")),
    );
    app
}

fn item(name: &str, size: u64, days: u64) -> DownloadItem {
    let at = Some(board_now() - Duration::from_secs(days * 86_400));
    DownloadItem {
        path: PathBuf::from(format!("{HOME}/Downloads/{name}")),
        size,
        modified: at,
        touched: None,
        last_opened: at,
        open_count: Some(1),
        is_folder: false,
    }
}

fn installed(
    name: &str,
    megabytes: u64,
    days: u64,
    application: &str,
    version: Option<&str>,
    relation: VersionRelation,
) -> Matched {
    let at = PathBuf::from(format!("/Applications/{application}.app"));
    Matched {
        item: item(name, megabytes * MB, days),
        with: at.clone(),
        installed: Some(InstalledApp {
            path: at,
            version: version.map(str::to_owned),
            installer_version: None,
            relation,
        }),
    }
}

fn unpacked(name: &str, megabytes: u64, days: u64) -> Matched {
    Matched {
        item: item(name, megabytes * MB, days),
        with: PathBuf::from(format!(
            "{HOME}/Downloads/{}",
            name.trim_end_matches(".zip")
        )),
        installed: None,
    }
}

fn copy_of(name: &str, bytes: u64, days: u64, folder: &str) -> DuplicateSet {
    let mut kept = item(name, bytes, days);
    kept.path = PathBuf::from(format!("{HOME}/Documents/{folder}/{name}"));
    DuplicateSet {
        keep: kept,
        extra: vec![item(name, bytes, days)],
    }
}

fn downloads_groups() -> DownloadGroups {
    use VersionRelation::{InstalledNewer, Same, Unknown};
    let more_unpacked = ["a1.zip", "a2.zip", "a3.zip", "a4.zip", "a5.zip"]
        .into_iter()
        .zip([400, 300, 200, 100, 100]);
    DownloadGroups {
        installed: vec![
            installed("Xcode_17.xip", 9_800, 71, "Xcode", Some("17.0"), Same),
            installed("Docker.dmg", 1_900, 178, "Docker Desktop", None, Same),
            installed(
                "gitkraken-amd64.tar.gz",
                260,
                230,
                "GitKraken",
                None,
                Unknown,
            ),
            installed(
                "ncrs-1.6.0.dmg",
                48,
                6,
                "ncrs",
                Some("1.7.1"),
                InstalledNewer,
            ),
        ],
        unpacked: [
            ("qwen2.5-7b-gguf.zip", 2_100, 89),
            ("Brother-Scans-2025-09.zip", 1_600, 421),
            ("Steuer-2024-Belege.zip", 880, 258),
            ("llama.cpp-b4521-macos-arm64.zip", 412, 142),
            ("ncrs-testbaum.zip", 230, 26),
            ("pdfium-mac-arm64.tgz", 28, 39),
            ("JetBrainsMono-2.304.zip", 6, 358),
        ]
        .into_iter()
        .chain(more_unpacked.map(|(name, megabytes)| (name, megabytes, 120)))
        .map(|(name, megabytes, days)| unpacked(name, megabytes, days))
        .collect(),
        duplicates: [
            ("IMG_4412.MOV", 1_200 * MB, 463, "Urlaub-2025"),
            ("ncrs-trailer-v3.mp4", 420 * MB, 5, "ncrs/trailer"),
            ("Mietvertrag-Scan.pdf", 14 * MB, 567, "Wohnung"),
            ("Kontoauszug-2026-09.pdf", 2 * MB, 55, "Bank/2026"),
            (
                "Rechnung-Hetzner-2026-10.pdf",
                180_000,
                25,
                "Rechnungen/2026",
            ),
            ("b1.pdf", 115 * MB, 20, "Rechnungen/2026"),
            ("b2.pdf", 115 * MB, 20, "Rechnungen/2026"),
            ("b3.pdf", 115 * MB, 20, "Rechnungen/2026"),
            ("b4.pdf", 115 * MB, 20, "Rechnungen/2026"),
        ]
        .map(|(name, bytes, days, folder)| copy_of(name, bytes, days, folder))
        .to_vec(),
        untouched_year: [
            ("ubuntu-24.04-desktop-arm64.iso", 3_100, 939),
            ("Win11_ARM64_Insider.vhdx", 2_400, 800),
            ("Konferenz-Talk-2024.mov", 1_300, 781),
        ]
        .into_iter()
        .map(|(name, megabytes, days)| item(name, megabytes * MB, days))
        .chain((0..28).map(|place: u64| {
            let stem = [
                "Angebot-Umbau",
                "Steuerbescheid",
                "Reisebericht",
                "Handbuch-Drucker",
            ][place as usize % 4];
            item(
                &format!("{stem}-{:02}.pdf", place.div_euclid(4) + 1),
                107 * MB,
                420 + place,
            )
        }))
        .collect(),
        rest: (0..12)
            .map(|place| item(&format!("Notizen-{place:02}.txt"), 390 * MB, 30 + place))
            .collect(),
        ..DownloadGroups::default()
    }
}

/// The Downloads folder opened for the decision: Hermes' groups, the cursor on the first file.
pub(in crate::app) fn decide_app() -> App {
    let mut app = platz_app();
    app.trash = Arc::new(PurgingTrash);
    let downloads = PathBuf::from(format!("{HOME}/Downloads"));
    space(&mut app, SpaceMessage::RowPressed(downloads.clone()));
    space(&mut app, SpaceMessage::Enter);
    space(
        &mut app,
        SpaceMessage::Decide(DecideMessage::Loaded {
            folder: downloads,
            groups: Box::new(downloads_groups()),
        }),
    );
    space(&mut app, SpaceMessage::Down);
    app
}

/// A trash that can delete single entries for good, so the decide page offers "Danach Papierkorb leeren".
struct PurgingTrash;

impl fs::Trash for PurgingTrash {
    fn trash(&self, _path: &Path) -> Result<(), String> {
        Err("the fixture has no trash".to_owned())
    }

    fn reach(&self) -> fs::TrashReach {
        fs::TrashReach::Everything
    }

    fn list(&self) -> Result<Vec<fs::TrashedItem>, String> {
        Ok(Vec::new())
    }

    fn restore(&self, _item: &fs::TrashedItem) -> Result<(), fs::RestoreError> {
        Err(fs::RestoreError::Failed(
            "the fixture has no trash".to_owned(),
        ))
    }

    fn can_purge(&self) -> bool {
        true
    }
}

/// "Was gilt als sicher": the rules page.
pub(in crate::app) fn rules_app() -> App {
    let mut app = platz_app();
    space(&mut app, SpaceMessage::ShowRules);
    app.refresh_space_facts();
    app
}

/// The Platz page of the settings, open next to the Platz tab, with the two drives of the board.
pub(in crate::app) fn settings_app() -> App {
    let mut app = App::with_settings_file(
        crate::messages::SettingsFeature::Space,
        Ok(crate::config::from_text(
            "[space]\nwarn_drives = [\"Macintosh HD\"]\nknown_drives = [\"Macintosh HD\", \"Archiv\"]\n\
             never_touch = ['/Users/marc/Backups', '/Users/marc/Documents', '/Users/marc/Library/Mobile Documents']\n",
        )
        .expect("the config of the board")),
    );
    dress(&mut app);
    drop(app.open_space());
    app.home_volume = Some(ncrs_os_probe::VolumeSpace {
        total: 926 * GB,
        available: 78 * GB,
    });
    app.shown_tab = ShownTab::Settings;
    let settings_drive =
        |name: &str, total_gb: u64, used_gb: u64, is_home| ncrs_settings::message::DriveRow {
            name: name.to_owned(),
            total: total_gb * GB,
            used: used_gb * GB,
            is_home,
        };
    drop(app.update(Message::Settings(
        ncrs_settings::SettingsMessage::DrivesLoaded(vec![settings_drive(
            "Macintosh HD",
            926,
            848,
            true,
        )]),
    )));
    app
}

fn drive(
    name: &str,
    mount: &str,
    total_gb: u64,
    available_gb: u64,
    (read, written): (u64, u64),
) -> ncrs_monitor::DriveRow {
    ncrs_monitor::DriveRow {
        name: name.to_owned(),
        mount: PathBuf::from(mount),
        file_system: "apfs".to_owned(),
        total: total_gb * GB,
        available: available_gb * GB,
        read_per_second: Some(read),
        written_per_second: Some(written),
        is_system_volume: false,
    }
}

fn drives_measured(app: &mut App, rows: Vec<ncrs_monitor::DriveRow>) {
    drop(app.update(Message::Monitor(
        ncrs_monitor::MonitorMessage::DrivesMeasured(rows),
    )));
}

/// One process of the board's list: cpu, resident MB, pid, user, seconds of cpu time, status, command.
type Process = (f32, u64, u32, &'static str, u64, char, &'static str);

const PROCESSES: [Process; 34] = [
    (
        48.2,
        1_300,
        81244,
        "marc",
        761,
        'R',
        "/Users/marc/.cargo-target/ncrs/debug/ncrs",
    ),
    (31.7, 590, 80412, "marc", 182, 'R', "rust-analyzer"),
    (
        22.4,
        3_100,
        1422,
        "marc",
        7_833,
        'S',
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ),
    (
        14.0,
        780,
        1519,
        "marc",
        2_900,
        'S',
        "Google Chrome Helper (Renderer)",
    ),
    (9.8, 410, 77310, "marc", 1_267, 'S', "claude"),
    (
        7.5,
        190,
        420,
        "root",
        4_360,
        'S',
        "/usr/libexec/WindowServer",
    ),
    (
        5.1,
        260,
        77311,
        "marc",
        594,
        'S',
        "node /Users/marc/.bun/bin/lean-ctx",
    ),
    (4.2, 120, 612, "_spotlight", 1_811, 'S', "mds_stores"),
    (3.6, 64, 71, "root", 1_082, 'S', "kernel_task"),
    (
        2.9,
        1_100,
        2210,
        "marc",
        3_731,
        'S',
        "/Applications/Mail.app/Contents/MacOS/Mail",
    ),
    (2.4, 140, 80530, "marc", 44, 'S', "sccache"),
    (1.8, 450, 1890, "marc", 862, 'S', "Terminal"),
    (1.5, 58, 533, "root", 451, 'S', "/usr/libexec/logd"),
    (1.2, 210, 1601, "marc", 669, 'S', "Finder"),
    (1.0, 110, 1688, "marc", 340, 'S', "Dock"),
    (0.9, 42, 455, "root", 258, 'S', "/usr/sbin/bluetoothd"),
    (0.8, 280, 2304, "marc", 235, 'S', "Notes"),
    (0.7, 36, 340, "root", 361, 'S', "/usr/libexec/coreduetd"),
    (0.6, 98, 1720, "marc", 167, 'S', "ControlCenter"),
    (0.5, 30, 388, "root", 192, 'S', "/usr/sbin/cfprefsd"),
    (0.4, 18, 80611, "marc", 2, 'S', "zsh"),
    (0.4, 390, 1980, "marc", 513, 'S', "Slack"),
    (
        0.3,
        44,
        612,
        "root",
        129,
        'S',
        "/System/Library/CoreServices/backupd",
    ),
    (0.3, 22, 701, "root", 100, 'S', "/usr/libexec/trustd"),
    (0.2, 14, 80612, "marc", 1, 'S', "git fsmonitor--daemon"),
    (0.2, 40, 1544, "marc", 82, 'S', "Spotlight"),
    (0.1, 12, 366, "root", 58, 'S', "/usr/sbin/distnoted"),
    (0.1, 26, 1655, "marc", 49, 'S', "SystemUIServer"),
    (0.1, 9, 412, "root", 31, 'S', "/usr/libexec/securityd"),
    (0.0, 8, 1, "root", 200, 'S', "/sbin/launchd"),
    (0.0, 34, 1702, "marc", 20, 'S', "TextInputMenuAgent"),
    (0.0, 6, 399, "root", 12, 'S', "/usr/sbin/syslogd"),
    (0.0, 5, 80700, "marc", 0, 'S', "ssh-agent"),
    (0.0, 7, 421, "root", 9, 'S', "/usr/libexec/diskarbitrationd"),
];

fn board_snapshot() -> ncrs_monitor::Snapshot {
    use ncrs_monitor::{
        CpuInfo, HostInfo, LoadInfo, NetworkRow, SensorRow, TaskCounts, TaskRow, TaskStatus, Usage,
    };
    let tasks = PROCESSES
        .iter()
        .map(
            |&(cpu, megabytes, pid, user, seconds, status, command)| TaskRow {
                pid,
                start_time: 1_000 + u64::from(pid),
                name: command.rsplit('/').next().unwrap_or(command).to_owned(),
                user: user.to_owned(),
                cpu: Some(cpu),
                resident: megabytes * MB,
                cpu_seconds: seconds,
                status: Some(if status == 'R' {
                    TaskStatus::Running
                } else {
                    TaskStatus::Sleeping
                }),
                command: command.to_owned(),
                program: None,
            },
        )
        .collect();
    let network = |name: &str, received: u64, sent: u64| NetworkRow {
        name: name.to_owned(),
        received_per_second: Some(received),
        transmitted_per_second: Some(sent),
        has_traffic: true,
    };
    ncrs_monitor::Snapshot {
        host: Some(HostInfo {
            name: "MacBook-Pro-von-Marc".to_owned(),
            os: "macOS 27.2".to_owned(),
            kernel: "Darwin 27.2.0".to_owned(),
            arch: "arm64".to_owned(),
            uptime_seconds: Some(6 * 86_400 + 4 * 3_600),
        }),
        cpu: Some(CpuInfo {
            brand: "Apple M3 Max".to_owned(),
            cores: 16,
            percent: Some(34.0),
        }),
        memory: Some(Usage {
            total: 64 * GB,
            used: 45_400 * MB,
            free: 18_600 * MB,
        }),
        swap: Some(Usage {
            total: 4 * GB,
            used: 500 * MB,
            free: 3_500 * MB,
        }),
        load: Some(LoadInfo {
            one: 4.62,
            five: 5.10,
            fifteen: 4.88,
        }),
        networks: vec![
            network("en0", 1_200_000, 84_000),
            network("utun4", 12_000, 3_000),
        ],
        sensors: vec![
            SensorRow {
                label: "CPU-Kern (Durchschnitt)".to_owned(),
                celsius: 58.0,
            },
            SensorRow {
                label: "SSD".to_owned(),
                celsius: 41.0,
            },
        ],
        tasks,
        counts: Some(TaskCounts {
            total: 612,
            running: 4,
            sleeping: 598,
            other: 10,
        }),
    }
}

/// The system page of the board: the Mac, its three drives with the system drive at 92 %.
pub(in crate::app) fn monitor_app() -> App {
    let mut app = platz_app();
    drop(app.update(Message::Monitor(ncrs_monitor::MonitorMessage::Toggle)));
    drop(
        app.update(Message::Monitor(ncrs_monitor::MonitorMessage::Measured(
            ncrs_monitor::Depth::Full,
            Box::new(board_snapshot()),
        ))),
    );
    drives_measured(
        &mut app,
        vec![
            drive("Macintosh HD", "/", 926, 78, (22 * MB, 41 * MB)),
            drive("Archiv", "/Volumes/Archiv", 2_000, 1_180, (0, 0)),
            drive("UzeN1wWoFdWU", "/Volumes/UzeN1wWoFdWU", 512, 420, (0, 0)),
        ],
    );
    app.space_hint = Some(ncrs_monitor::DiskHint {
        used_percent: 92,
        available: 78 * GB,
    });
    app.home = PathBuf::from("/Users/marc");
    app.refresh_space_facts();
    drop(app.update(Message::Monitor(ncrs_monitor::MonitorMessage::DriveFocus)));
    app.shown_tab = ShownTab::Monitor;
    app
}

/// The Hermes tab after "Warum ist meine Platte so voll?": the chat has measured and shows the card.
pub(in crate::app) fn main_app() -> App {
    use crate::app::tests::hermes_chat_ui_tests::{ready, send};
    use chrono::TimeZone as _;
    let mut app = platz_app();
    let ctx = ncrs_hermes_chat::Ctx {
        now: chrono::Local
            .with_ymd_and_hms(2026, 11, 27, 14, 20, 0)
            .single()
            .expect("a local time that exists"),
        home: PathBuf::from(HOME),
        drive_name: "Macintosh HD".to_owned(),
        ..ready(Language::German)
    };
    send(&mut app, &ctx, HermesChatMessage::Open);
    let chats = tempfile::tempdir().expect("a folder for the saved chats");
    for (number, (title, status, days_ago, hour, minute)) in SAVED_CHATS.iter().enumerate() {
        let when = ctx
            .now
            .date_naive()
            .checked_sub_days(chrono::Days::new(*days_ago))
            .and_then(|day| day.and_hms_opt(*hour, *minute, 0))
            .and_then(|moment| chrono::Local.from_local_datetime(&moment).single())
            .expect("a local time that exists")
            .timestamp();
        let id = format!("{when:012}-{number:03}");
        let json = format!(
            "{{\"id\":\"{id}\",\"title\":\"{title}\",\"created\":{when},\"updated\":{when},\"status\":\"{status}\",\"lines\":[{{\"from\":\"user\",\"text\":\"{title}\"}}]}}"
        );
        std::fs::write(chats.path().join(format!("{id}.json")), json).expect("a saved chat");
    }
    app.hermes_chat
        .use_chat_store(chats.path().to_path_buf(), ctx.now);
    drop(app.update_hermes_chat(HermesChatMessage::SpaceAsked));
    drop(app.update_hermes_chat(HermesChatMessage::SpaceMeasured(board_scan())));
    drop(app.update_hermes_chat(HermesChatMessage::InputChanged(
        "mach alle sicheren mal".to_owned(),
    )));
    app.shown_tab = ShownTab::Hermes;
    app
}

/// Title, status, days ago, hour, minute of the chats the sidebar of the board lists besides the open one.
const SAVED_CHATS: [(&str, &str, u64, u32, u32); 5] = [
    ("Downloads aufräumen", "done", 0, 11, 20),
    ("Scans vom Brother einsortieren", "plan_open", 1, 16, 5),
    ("Rechnungen 2026", "done", 1, 9, 40),
    ("Fotos nach Jahr", "done", 9, 10, 0),
    ("Verträge umräumen", "done", 15, 10, 0),
];
