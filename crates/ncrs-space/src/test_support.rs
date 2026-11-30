//! The drive of the design boards as a finished scan, for the tests of the crates that show it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ncrs_core::FolderSize;
use ncrs_os_probe::{Holder, VolumeSpace};

use crate::decide::DecideKind;
use crate::{CatalogId, Entry, EntryKind, Group, Scan, WorktreeCount, WorktreeRoot, WorktreeSpace};

const GB: u64 = 1_000_000_000;

const MERGED_TOPICS: [&str; 31] = [
    "mail-parser",
    "space-rules",
    "index-fts",
    "search-hits",
    "filing-plan",
    "hermes-chat",
    "ocr-crop",
    "keymap-f2",
    "notes-tree",
    "compare-view",
    "updates-feed",
    "viewer-pdf",
    "settings-tabs",
    "monitor-swap",
    "palette-f1",
    "files-sort",
    "remote-sftp",
    "repos-git",
    "ops-undo",
    "intake-scan",
    "jobs-queue",
    "sandbox-fs",
    "i18n-strings",
    "kit-rows",
    "release-notes",
    "store-iap",
    "priority-q",
    "console-log",
    "pipeline-ocr",
    "user-verify",
    "space-view",
];

fn tenths(tenths: u64) -> u64 {
    tenths * u64::div_euclid(GB, 10)
}

fn size(bytes: u64) -> FolderSize {
    FolderSize {
        bytes,
        partial: false,
    }
}

fn entry(path: &str, group: Group, kind: EntryKind, bytes: u64, now: SystemTime) -> Entry {
    Entry {
        path: PathBuf::from(path),
        group,
        kind,
        size: size(bytes),
        modified: Some(now - Duration::from_secs(5 * 86_400)),
        device: None,
        held_by: Vec::new(),
        facts: Default::default(),
    }
}

/// The drive of the design boards: 926 GB, 78 GB free, 6 safe rows, 35 merged worktrees of 76,
/// 5 folders to decide on and one in use. `now` is the clock of the test; the scan was measured
/// two minutes before it. A test that needs other values sets them on the returned scan.
pub fn board_scan(now: SystemTime, processes_known: bool) -> Arc<Scan> {
    let catalog =
        |path: &str, id, bytes| entry(path, Group::Safe, EntryKind::Catalog(id), bytes, now);
    let worktree = |path: &str, branch: &str, bytes| {
        let space = WorktreeSpace {
            repo: PathBuf::from("/Users/marc/code/ncrs"),
            path: PathBuf::from(path),
            branch: branch.to_owned(),
            size: size(bytes),
            modified: Some(now - Duration::from_secs(20 * 86_400)),
            ignored_files: Vec::new(),
        };
        entry(
            path,
            Group::Worktrees,
            EntryKind::Worktree(space),
            bytes,
            now,
        )
    };
    let decide = |path: &str, kind: DecideKind, bytes| {
        entry(path, Group::Decide, EntryKind::Decide(kind), bytes, now)
    };
    let mut entries = vec![
        catalog(
            "/Users/marc/.cargo-target/ncrs",
            CatalogId::CargoTarget,
            tenths(1010),
        ),
        catalog(
            "/Users/marc/.cargo-target/ncrs-a",
            CatalogId::CargoTargetHome,
            tenths(49),
        ),
        catalog(
            "/Users/marc/.cargo-target/ncrs-eval",
            CatalogId::CargoTargetHome,
            tenths(36),
        ),
        catalog(
            "/Users/marc/.cargo-target/ncrs-fix-rest-a",
            CatalogId::CargoTargetHome,
            tenths(23),
        ),
        catalog(
            "/Users/marc/Library/Caches/Mozilla.sccache",
            CatalogId::Sccache,
            tenths(100),
        ),
        catalog(
            "/Users/marc/Library/Developer/CoreSimulator",
            CatalogId::UnavailableSimulators,
            tenths(57),
        ),
        catalog(
            "/Users/marc/Library/Caches/Yarn",
            CatalogId::Yarn,
            tenths(45),
        ),
        catalog(
            "/Users/marc/Library/Caches/Homebrew",
            CatalogId::Homebrew,
            tenths(21),
        ),
    ];
    for (name, branch, size_tenths) in [
        ("ncrs-fix-rest-a", "fix/rest-a", 9),
        ("ncrs-eval", "feat/eval", 8),
        ("solon-wt-luna-doc", "docs/luna", 8),
        ("infra-wt-redis", "feat/redis-ha", 7),
    ] {
        entries.push(worktree(
            &format!("/Users/marc/code/.wt/{name}"),
            branch,
            tenths(size_tenths),
        ));
    }
    for (place, topic) in MERGED_TOPICS.iter().enumerate() {
        entries.push(worktree(
            &format!("/Users/marc/code/.wt/ncrs-{topic}"),
            &format!("feat/{topic}"),
            tenths(if place < 2 { 7 } else { 6 }),
        ));
    }
    entries.extend([
        decide("/Users/marc/Backups", DecideKind::Backups, 46 * GB),
        decide(
            "/Users/marc/Downloads/Xcode_17.xip",
            DecideKind::InstalledApp,
            12 * GB,
        ),
        decide(
            "/Users/marc/Downloads/exports.zip",
            DecideKind::Unpacked,
            4 * GB,
        ),
        decide(
            "/Users/marc/Downloads/copy-of-footage.mov",
            DecideKind::Duplicate,
            6 * GB,
        ),
        decide(
            "/Users/marc/Downloads/old-scans",
            DecideKind::UntouchedYear,
            9 * GB,
        ),
        decide("/Users/marc/Downloads/misc", DecideKind::Other, 4 * GB),
        decide(
            "/Users/marc/.claude-cosmic/projects",
            DecideKind::SessionLogs,
            24 * GB,
        ),
        decide(
            "/Users/marc/Library/Developer/CoreSimulator/Devices",
            DecideKind::Simulators,
            29 * GB,
        ),
        decide(
            "/Users/marc/Library/Caches/ncrs-model-test",
            DecideKind::ModelCache,
            tenths(46),
        ),
    ]);
    let mut held = entry(
        "/Users/marc/Library/Caches/Google",
        Group::InUse,
        EntryKind::Catalog(CatalogId::AppCache("Google")),
        5 * GB,
        now,
    );
    held.held_by = vec![Holder {
        pid: 4242,
        name: "Chrome".to_owned(),
    }];
    entries.push(held);
    let count = |count, bytes| WorktreeCount { count, bytes };
    Arc::new(Scan {
        volume: VolumeSpace {
            total: 926 * GB,
            available: 78 * GB,
        },
        entries,
        partial: false,
        processes_known,
        volume_name: "Macintosh HD".to_owned(),
        worktree_roots: vec![WorktreeRoot {
            folder: PathBuf::from("/Users/marc/code/.wt"),
            total: count(76, 37 * GB),
            merged: count(35, 22 * GB),
            kept: count(13, 15 * GB),
            kept_list: Vec::new(),
        }],
        measured_at: now - Duration::from_secs(120),
        took: Duration::from_secs(72),
    })
}
