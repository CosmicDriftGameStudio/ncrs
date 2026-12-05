//! The scan: what it lists, where it files it, and that it stops.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use common::{write, Fake};
use ncrs_space::{scan, CatalogId, EntryKind, Group, Os, ScanRequest, SpaceSettings};
use tempfile::TempDir;

fn request(home: &TempDir, settings: SpaceSettings) -> ScanRequest {
    ScanRequest {
        os: Os::current(),
        home: home.path().to_path_buf(),
        repos: Vec::new(),
        settings: SpaceSettings {
            show_worktrees: false,
            ..settings
        },
    }
}

fn bun_cache(home: &TempDir) {
    write(&home.path().join(".bun/install/cache/a"), 300);
    write(&home.path().join(".bun/install/cache/deep/b"), 200);
}

fn bun_entry(found: &ncrs_space::Scan) -> &ncrs_space::Entry {
    found
        .entries
        .iter()
        .find(|entry| entry.kind == EntryKind::Catalog(CatalogId::Bun))
        .unwrap()
}

#[test]
fn a_catalog_folder_is_measured_and_listed_as_safe() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let mut running = Vec::new();

    let found = scan(
        &request(&home, SpaceSettings::default()),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(false)),
        |bytes| running.push(bytes),
    )
    .unwrap();

    let entry = bun_entry(&found);
    assert_eq!(entry.group, Group::Safe);
    assert_eq!(entry.size.bytes, 500);
    assert!(entry.modified.is_some());
    assert!(entry.held_by.is_empty());
}

#[test]
fn a_running_tool_or_an_unknown_answer_moves_it_to_in_use() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let settings = SpaceSettings::default;

    let running = scan(
        &request(&home, settings()),
        &Fake::running("bun"),
        &Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    assert_eq!(bun_entry(&running).group, Group::InUse);
    assert_eq!(bun_entry(&running).held_by.len(), 1);

    let no_look = Fake {
        folder: ncrs_space::FolderUse::Unknown(ncrs_space::UnknownWhy::TimedOut),
        ..Fake::quiet()
    };
    let unknown = scan(
        &request(&home, settings()),
        &no_look,
        &Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    assert_eq!(bun_entry(&unknown).group, Group::InUse);
    assert!(bun_entry(&unknown).held_by.is_empty());
}

#[test]
fn without_a_process_list_the_catalog_stays_safe_and_the_scan_says_so() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let blind = Fake {
        processes: None,
        ..Fake::quiet()
    };

    let found = scan(
        &request(&home, SpaceSettings::default()),
        &blind,
        &Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    assert!(!found.processes_known);
    assert_eq!(bun_entry(&found).group, Group::Safe);

    let known = scan(
        &request(&home, SpaceSettings::default()),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    assert!(known.processes_known);
}

#[test]
fn a_never_touch_folder_is_not_listed() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let settings = SpaceSettings {
        never_touch: vec![home.path().join(".bun")],
        ..SpaceSettings::default()
    };

    let found = scan(
        &request(&home, settings),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();

    assert!(!found
        .entries
        .iter()
        .any(|entry| entry.kind == EntryKind::Catalog(CatalogId::Bun)));
}

#[test]
fn a_raised_stop_flag_gives_no_result() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let found = scan(
        &request(&home, SpaceSettings::default()),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(true)),
        |_| {},
    );
    assert!(found.is_none());
}

#[test]
fn each_entry_carries_the_answer_of_the_in_use_check_and_its_last_use() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let held = Fake {
        folder: ncrs_space::FolderUse::Held(vec![ncrs_space::Holder {
            pid: 7,
            name: "editor".to_owned(),
        }]),
        ..Fake::quiet()
    };
    let no_look = Fake {
        folder: ncrs_space::FolderUse::Unknown(ncrs_space::UnknownWhy::TimedOut),
        ..Fake::quiet()
    };
    let blind = Fake {
        processes: None,
        ..Fake::quiet()
    };
    let facts_with = |probes: &Fake| {
        let found = scan(
            &request(&home, SpaceSettings::default()),
            probes,
            &Arc::new(AtomicBool::new(false)),
            |_| {},
        )
        .unwrap();
        bun_entry(&found).facts.clone()
    };

    let free = facts_with(&Fake::quiet());
    assert_eq!(free.use_check, ncrs_space::UseCheck::Free);
    assert!(free.last_used.is_some());

    let tool = facts_with(&Fake::running("bun"));
    assert!(
        matches!(&tool.use_check, ncrs_space::UseCheck::Held(holders) if holders[0].name == "bun")
    );

    assert!(matches!(
        facts_with(&held).use_check,
        ncrs_space::UseCheck::Held(_)
    ));
    assert!(matches!(
        facts_with(&no_look).use_check,
        ncrs_space::UseCheck::Unknown(ncrs_space::UnknownWhy::TimedOut)
    ));
    assert_eq!(
        facts_with(&blind).use_check,
        ncrs_space::UseCheck::NotChecked
    );
}

#[test]
fn the_scan_lists_the_named_folders_of_your_own_as_decide_entries() {
    let home = TempDir::new().unwrap();
    write(&home.path().join(".claude-work/projects/p/log.jsonl"), 300);
    write(&home.path().join("Backups/disk/a"), 400);
    let mut settings = SpaceSettings::default();
    settings.never_touch.clear();

    let found = scan(
        &request(&home, settings),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();

    let kinds: Vec<_> = found
        .entries
        .iter()
        .filter_map(|entry| match &entry.kind {
            EntryKind::Decide(kind) => Some(kind.clone()),
            EntryKind::Catalog(_) | EntryKind::Worktree(_) => None,
        })
        .collect();
    assert!(kinds.contains(&ncrs_space::decide::DecideKind::SessionLogs));
    assert!(kinds.contains(&ncrs_space::decide::DecideKind::Backups));
    assert!(found.worktree_roots.is_empty());
}

#[test]
fn the_progress_knows_its_total_up_front_and_ends_on_it() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let mut reports = Vec::new();

    let found = scan(
        &request(&home, SpaceSettings::default()),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(false)),
        |progress| reports.push(progress),
    )
    .unwrap();

    let first = reports.first().unwrap();
    let last = reports.last().unwrap();
    assert!(reports.iter().all(|report| report.total == first.total));
    assert!(reports.iter().all(|report| report.done <= report.total));
    assert!(reports
        .windows(2)
        .all(|pair| matches!(pair, [before, after] if before.done <= after.done && before.bytes <= after.bytes)));
    assert_eq!(last.done, last.total);
    assert!(last.bytes >= 500);
    let measured = &bun_entry(&found).path;
    assert!(reports
        .iter()
        .any(|report| report.current.as_ref() == Some(measured)));
}

#[test]
fn a_stop_during_the_measure_ends_it_with_nothing() {
    let home = TempDir::new().unwrap();
    bun_cache(&home);
    let stop = Arc::new(AtomicBool::new(false));

    let found = scan(
        &request(&home, SpaceSettings::default()),
        &Fake::quiet(),
        &stop,
        |_| stop.store(true, std::sync::atomic::Ordering::Relaxed),
    );

    assert!(found.is_none());
}

#[test]
fn the_walk_over_home_reports_each_folder_of_the_first_level_and_ends_on_the_total() {
    let home = TempDir::new().unwrap();
    write(&home.path().join("Movies/film.bin"), 100);
    write(&home.path().join("work/proj/a.txt"), 10);
    let mut reports = Vec::new();

    scan(
        &request(&home, SpaceSettings::default()),
        &Fake::quiet(),
        &Arc::new(AtomicBool::new(false)),
        |progress| reports.push(progress),
    )
    .unwrap();

    for folder in ["Movies", "work"] {
        let path = home.path().join(folder);
        assert!(
            reports
                .iter()
                .any(|report| report.current.as_ref() == Some(&path)),
            "{folder} is shown as the current folder"
        );
    }
    let last = reports.last().unwrap();
    assert_eq!(last.done, last.total);
}

#[test]
fn a_folder_measured_before_is_not_read_again_by_the_walk_over_home() {
    use ncrs_space::decide::{decide_entries_reporting, DecideKind};
    let home = TempDir::new().unwrap();
    let third = 300 * 1024 * 1024;
    write(&home.path().join("work/proj/a.txt"), 10);
    let other = home.path().join("work/other/disk.bin");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::File::create(&other)
        .unwrap()
        .set_len(third)
        .unwrap();
    let proj = home.path().join("work/proj");
    let known = std::collections::HashMap::from([(
        proj,
        ncrs_core::FolderSize {
            bytes: third,
            partial: false,
        },
    )]);
    let mut settings = SpaceSettings::default();
    settings.never_touch.clear();

    let entries = decide_entries_reporting(
        home.path(),
        &settings,
        &known,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    // Only the known size makes `work` big, and the known folder itself is not offered twice.
    let big: Vec<_> = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Decide(DecideKind::BigFolder))
        .collect();
    assert_eq!(big.len(), 1);
    assert_eq!(big[0].path, home.path().join("work"));
    assert!(big[0].size.bytes >= 2 * third);
}
