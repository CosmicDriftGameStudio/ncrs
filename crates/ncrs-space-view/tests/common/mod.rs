//! A scan without a disk: the entries are written down, the messages are fed by hand.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test support: each test file uses some of it; a failing unwrap is the signal"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ncrs_core::FolderSize;
use ncrs_i18n::Language;
use ncrs_space::decide::DecideKind;
use ncrs_space::{
    CatalogId, Entry, EntryKind, Group, Holder, LogRow, RunLog, Scan, Skip, VolumeSpace,
    WorktreeSpace,
};
use ncrs_space_view::{open, update, Action, Ctx, Message, State};

pub const HOME: &str = "/Users/marc";
/// A gigabyte as the boards write it: decimal, like the sizes the kit shows.
pub const GB: u64 = 1_000_000_000;

/// The clock of every test: a fixed moment, so "measured 2 min ago" does not move.
pub fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_785_600)
}

pub fn home() -> PathBuf {
    PathBuf::from(HOME)
}

pub fn ctx() -> Ctx {
    let mut ctx = Ctx::new(Language::German, home());
    ctx.now = now();
    ctx
}

fn size(bytes: u64) -> FolderSize {
    FolderSize {
        bytes,
        partial: false,
    }
}

pub fn entry(path: &str, group: Group, kind: EntryKind, bytes: u64) -> Entry {
    Entry {
        path: PathBuf::from(path),
        group,
        kind,
        size: size(bytes),
        modified: Some(now() - Duration::from_secs(5 * 86_400)),
        device: None,
        held_by: Vec::new(),
        facts: Default::default(),
    }
}

pub fn catalog(path: &str, id: CatalogId, bytes: u64) -> Entry {
    entry(path, Group::Safe, EntryKind::Catalog(id), bytes)
}

pub fn worktree(path: &str, branch: &str, bytes: u64) -> Entry {
    let space = WorktreeSpace {
        repo: PathBuf::from("/Users/marc/code/ncrs"),
        path: PathBuf::from(path),
        branch: branch.to_owned(),
        size: size(bytes),
        modified: Some(now() - Duration::from_secs(20 * 86_400)),
        ignored_files: Vec::new(),
    };
    entry(path, Group::Worktrees, EntryKind::Worktree(space), bytes)
}

pub fn decide(path: &str, bytes: u64) -> Entry {
    entry(
        path,
        Group::Decide,
        EntryKind::Decide(DecideKind::BigFolder),
        bytes,
    )
}

pub fn in_use(path: &str, id: CatalogId, bytes: u64, tool: &str) -> Entry {
    let mut held = entry(path, Group::InUse, EntryKind::Catalog(id), bytes);
    held.held_by = vec![Holder {
        pid: 4242,
        name: tool.to_owned(),
    }];
    held
}

pub fn scan_of(entries: Vec<Entry>, processes_known: bool) -> Arc<Scan> {
    Arc::new(Scan {
        volume: VolumeSpace {
            total: 926 * GB,
            available: 78 * GB,
        },
        entries,
        partial: false,
        processes_known,
        volume_name: "Macintosh HD".to_owned(),
        worktree_roots: Vec::new(),
        measured_at: now() - Duration::from_secs(120),
        took: Duration::from_millis(4_200),
    })
}

/// A handful of rows, one of each group.
pub fn small_scan() -> Arc<Scan> {
    scan_of(
        vec![
            catalog("/Users/marc/.cargo-target", CatalogId::CargoTarget, 40 * GB),
            catalog("/Users/marc/.yarn/cache", CatalogId::Yarn, 6 * GB),
            worktree("/Users/marc/code/ncrs/.wt/old-a", "feat/old-a", 11 * GB),
            decide("/Users/marc/Downloads/Setup.dmg", 3 * GB),
            decide("/Users/marc/Downloads/photos.zip", 2 * GB),
            decide("/Users/marc/Movies", 30 * GB),
            in_use("/Users/marc/.gradle", CatalogId::Gradle, 5 * GB, "gradle"),
        ],
        true,
    )
}

const CACHES: [&str; 12] = [
    "ms-playwright",
    "go-build",
    "typescript",
    "node-gyp",
    "pypoetry",
    "CocoaPods",
    "org.swift.swiftpm",
    "Cypress",
    "puppeteer",
    "pre-commit",
    "uv",
    "mypy",
];

/// 70 rows: what Marc's drive looks like, so a list that is too slow or too long shows.
pub fn crowded_scan(processes_known: bool) -> Arc<Scan> {
    let mut entries = Vec::new();
    for (place, name) in CACHES.iter().enumerate() {
        entries.push(catalog(
            &format!("/Users/marc/Library/Caches/{name}"),
            CatalogId::AppCache(name),
            u64::div_euclid((place as u64 + 1) * GB, 2),
        ));
    }
    entries.push(catalog(
        "/Users/marc/.cargo-target/ncrs",
        CatalogId::CargoTarget,
        101 * GB,
    ));
    for place in 0..24 {
        entries.push(catalog(
            &format!("/Users/marc/.cargo-target/ncrs-{place}"),
            CatalogId::CargoTargetHome,
            u64::div_euclid((place + 2) * GB, 3),
        ));
    }
    for place in 0..22 {
        entries.push(worktree(
            &format!("/Users/marc/code/ncrs/.wt/branch-{place}"),
            &format!("feat/branch-{place}"),
            u64::div_euclid((place + 1) * GB, 4),
        ));
    }
    for place in 0..7 {
        entries.push(decide(
            &format!("/Users/marc/Documents/archive-{place}"),
            (place + 3) * GB,
        ));
    }
    entries.push(decide("/Users/marc/Downloads/Setup.dmg", 3 * GB));
    entries.push(decide("/Users/marc/Downloads/photos.zip", 2 * GB));
    entries.push(in_use(
        "/Users/marc/.gradle",
        CatalogId::Gradle,
        5 * GB,
        "gradle",
    ));
    entries.push(in_use("/Users/marc/.npm", CatalogId::Npm, 2 * GB, "node"));
    entries.push(in_use("/Users/marc/.bun", CatalogId::Bun, GB, "bun"));
    scan_of(entries, processes_known)
}

/// A tab whose measure has answered with `scan`.
pub fn tab(scan: Arc<Scan>, ctx: &Ctx) -> (State, Vec<Action>) {
    let (mut state, _task) = open(ctx);
    let run = state.scan_run();
    let (_scan_task, actions) = update(
        &mut state,
        Message::Scanned {
            run,
            scan: Some(scan),
        },
        ctx,
    );
    (state, actions)
}

pub fn send(state: &mut State, message: Message, ctx: &Ctx) -> Vec<Action> {
    update(state, message, ctx).1
}

pub fn path(text: &str) -> PathBuf {
    Path::new(text).to_path_buf()
}

pub fn log_of(rows: Vec<ncrs_space::LogRow>) -> Arc<RunLog> {
    Arc::new(RunLog {
        started: now(),
        finished: now() + Duration::from_secs(3),
        rows,
        branch_kept: Vec::new(),
    })
}

/// A gigabyte in tenths, so the boards' "4,5 GB" can be written down.
fn tenths(tenths: u64) -> u64 {
    tenths * u64::div_euclid(GB, 10)
}

/// The drive of the design boards: 926 GB, 78 GB free, 6 safe rows, 35 merged worktrees,
/// 5 folders to decide on and one in use.
pub fn board_scan(processes_known: bool) -> Arc<Scan> {
    ncrs_space::test_support::board_scan(now(), processes_known)
}

/// What "Alle sicheren löschen" logs on the board drive: Homebrew is skipped, brew runs.
pub fn board_run_rows() -> Vec<LogRow> {
    let done = |location: &str, bytes: u64| LogRow {
        path: path(location),
        size: bytes,
        outcome: Ok(bytes),
        last_used: Some(now() - Duration::from_secs(8 * 86_400)),
        use_checked: true,
        at: now(),
    };
    vec![
        done("/Users/marc/.cargo-target/ncrs", tenths(1010)),
        done("/Users/marc/.cargo-target/ncrs-a", tenths(49)),
        done("/Users/marc/.cargo-target/ncrs-eval", tenths(36)),
        done("/Users/marc/.cargo-target/ncrs-fix-rest-a", tenths(23)),
        done("/Users/marc/Library/Caches/Mozilla.sccache", tenths(100)),
        done("/Users/marc/Library/Caches/Yarn", tenths(45)),
        LogRow {
            path: path("/Users/marc/Library/Caches/Homebrew"),
            size: tenths(21),
            outcome: Err(Skip::ToolRunning(Holder {
                pid: 4242,
                name: "brew".to_owned(),
            })),
            last_used: None,
            use_checked: false,
            at: now(),
        },
        done("/Users/marc/Library/Developer/CoreSimulator", tenths(57)),
    ]
}

/// The lines of the log file of a run, as the tab reads them back to show the time of each row.
pub fn log_lines(rows: &[LogRow]) -> Vec<String> {
    let started: u64 = 1_795_785_600;
    let mut lines = vec![format!(
        "# run\tstarted={started}\tfinished={}\tfreed=0",
        started + 64
    )];
    for (place, row) in rows.iter().enumerate() {
        let at = started + 11 + place as u64 * 8;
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

/// The tab after a delete run of the safe rows, the result and its log on the page.
pub fn result_tab(app: &Ctx) -> State {
    let (mut state, _) = tab(crowded_scan(true), app);
    send(&mut state, Message::DeleteSafe, app);
    send(&mut state, Message::ConfirmAccept, app);
    let run = state.running().unwrap().run;
    let rows = board_run_rows();
    let lines = log_lines(&rows);
    send(
        &mut state,
        Message::RunFinished(ncrs_space_view::Finished {
            run,
            log: log_of(rows),
            free_after: Some(80 * GB),
            log_error: None,
        }),
        app,
    );
    send(&mut state, Message::LogRead(lines), app);
    state
}
