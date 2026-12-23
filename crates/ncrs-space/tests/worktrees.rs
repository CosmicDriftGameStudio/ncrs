//! Merged worktrees: which are listed, and that removing one goes through git.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use common::Fake;
use std::collections::HashSet;

use ncrs_space::{
    judge_worktrees, remove_worktrees_reporting, worktree_roots, InUsePolicy, KeptWhy,
    KeptWorktree, MeasuredWorktree, ProcessSource, RunLog, Skip, UnknownUse, WorktreeSpace,
};
use tempfile::TempDir;

fn git(folder: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(folder)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A repository on `main` with a linked worktree on `feat` whose commit is merged.
fn merged() -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new().unwrap();
    let repo = dunce::canonicalize(dir.path()).unwrap().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    let linked = repo.parent().unwrap().join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feat",
            linked.to_str().unwrap(),
        ],
    );
    std::fs::write(linked.join("b.txt"), "b\n").unwrap();
    git(&linked, &["add", "."]);
    git(&linked, &["commit", "-q", "-m", "work"]);
    git(&repo, &["merge", "-q", "--no-ff", "-m", "merge", "feat"]);
    (dir, repo, linked)
}

fn stop() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

struct Scanned {
    merged: Vec<WorktreeSpace>,
    kept: Vec<KeptWorktree>,
}

/// Judges and then measures, as the space scan does.
fn scan_reporting_worktrees(
    repos: &[PathBuf],
    stop: &Arc<AtomicBool>,
    report_every: Duration,
    on_running: &mut impl FnMut(u64),
) -> Scanned {
    let mut counted = 0;
    let mut found = Scanned {
        merged: Vec::new(),
        kept: Vec::new(),
    };
    for judged in judge_worktrees(repos, stop) {
        let measured = judged
            .measure(stop, report_every, counted, &|_| None, on_running)
            .unwrap();
        counted += measured.bytes();
        match measured {
            MeasuredWorktree::Merged(worktree) => found.merged.push(worktree),
            MeasuredWorktree::Kept(kept) => found.kept.push(kept),
        }
    }
    found
}

fn scan_worktrees(repos: &[PathBuf], stop: &Arc<AtomicBool>) -> Scanned {
    scan_reporting_worktrees(repos, stop, Duration::MAX, &mut |_| {})
}

fn merged_worktrees(repos: &[PathBuf], stop: &Arc<AtomicBool>) -> Vec<WorktreeSpace> {
    scan_worktrees(repos, stop).merged
}

fn remove_worktrees(
    worktrees: &[WorktreeSpace],
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
    stop: &Arc<AtomicBool>,
) -> RunLog {
    remove_worktrees_reporting(
        worktrees,
        probes,
        unknown,
        InUsePolicy::Respect,
        stop,
        |_| {},
    )
}

#[test]
fn a_clean_merged_linked_worktree_is_listed_once_with_its_size() {
    let (_dir, repo, linked) = merged();

    let found = merged_worktrees(&[repo.clone(), linked.clone()], &stop());

    assert_eq!(
        found.len(),
        1,
        "the repo and its worktree listed twice count once"
    );
    assert_eq!(found[0].branch, "feat");
    assert_eq!(found[0].repo, repo);
    assert_eq!(
        std::fs::canonicalize(&found[0].path).unwrap(),
        std::fs::canonicalize(&linked).unwrap()
    );
    assert!(found[0].size.bytes > 0);
}

#[test]
fn a_merged_worktree_with_a_dirty_file_is_not_listed() {
    let (_dir, repo, linked) = merged();
    std::fs::write(linked.join("scratch.txt"), "x\n").unwrap();
    assert!(merged_worktrees(&[repo], &stop()).is_empty());
}

#[test]
fn an_unmerged_worktree_is_not_listed() {
    let (_dir, repo, linked) = merged();
    std::fs::write(linked.join("c.txt"), "c\n").unwrap();
    git(&linked, &["add", "."]);
    git(&linked, &["commit", "-q", "-m", "more"]);
    assert!(merged_worktrees(&[repo], &stop()).is_empty());
}

#[test]
fn removing_goes_through_git_and_takes_the_branch_with_it() {
    let (_dir, repo, linked) = merged();
    let found = merged_worktrees(std::slice::from_ref(&repo), &stop());

    let log = remove_worktrees(&found, &Fake::quiet(), UnknownUse::Skip, &stop_flag(false));

    assert_eq!(log.rows[0].outcome, Ok(found[0].size.bytes));
    assert!(!linked.exists());
    let branches = Command::new("git")
        .args(["branch"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&branches.stdout).contains("feat"));
}

#[test]
fn a_worktree_that_gained_a_file_after_the_scan_stays() {
    let (_dir, repo, linked) = merged();
    let found = merged_worktrees(&[repo], &stop());
    std::fs::write(linked.join("late.txt"), "late\n").unwrap();

    let log = remove_worktrees(&found, &Fake::quiet(), UnknownUse::Skip, &stop_flag(false));

    assert_eq!(log.rows[0].outcome, Err(Skip::Changed));
    assert!(linked.join("late.txt").exists());
}

#[test]
fn a_worktree_in_use_stays() {
    let (_dir, repo, linked) = merged();
    let found = merged_worktrees(&[repo], &stop());
    let probes = Fake {
        folder: ncrs_space::FolderUse::Held(vec![ncrs_space::Holder {
            pid: 1,
            name: "editor".to_owned(),
        }]),
        ..Fake::quiet()
    };

    let log = remove_worktrees(&found, &probes, UnknownUse::Skip, &stop_flag(false));

    assert!(matches!(log.rows[0].outcome, Err(Skip::FolderOpen(_))));
    assert!(linked.exists());
}

#[test]
fn an_unmerged_worktree_is_counted_as_open_and_a_dirty_one_as_changes() {
    let (_dir, repo, linked) = merged();
    std::fs::write(linked.join("c.txt"), "c\n").unwrap();
    git(&linked, &["add", "."]);
    git(&linked, &["commit", "-q", "-m", "more"]);

    let found = scan_worktrees(std::slice::from_ref(&repo), &stop());

    assert!(found.merged.is_empty());
    assert_eq!(found.kept.len(), 1);
    assert_eq!(found.kept[0].why, KeptWhy::Open);
    assert_eq!(found.kept[0].branch.as_deref(), Some("feat"));
    assert!(found.kept[0].size.bytes > 0);

    let (_dir2, repo2, linked2) = merged();
    std::fs::write(linked2.join("scratch.txt"), "x\n").unwrap();
    let dirty = scan_worktrees(&[repo2], &stop());
    assert_eq!(dirty.kept.len(), 1);
    assert_eq!(dirty.kept[0].why, KeptWhy::Changes);
}

#[test]
fn the_roots_count_merged_kept_and_in_use_per_folder() {
    let (_dir, repo, linked) = merged();
    let found = scan_worktrees(&[repo], &stop());
    assert_eq!(found.merged.len(), 1);

    let free = worktree_roots(&found.merged, &HashSet::new(), &found.kept);
    assert_eq!(free.len(), 1);
    assert_eq!(free[0].folder, linked.parent().unwrap());
    assert_eq!(free[0].total.count, 1);
    assert_eq!(free[0].merged.count, 1);
    assert_eq!(free[0].kept.count, 0);

    let held: HashSet<PathBuf> = [found.merged[0].path.clone()].into();
    let busy = worktree_roots(&found.merged, &held, &found.kept);
    assert_eq!(busy[0].merged.count, 0);
    assert_eq!(busy[0].kept.count, 1);
    assert_eq!(busy[0].kept_because(KeptWhy::InUse).count, 1);
    assert_eq!(busy[0].kept_because(KeptWhy::Open).count, 0);
    assert_eq!(busy[0].total.bytes, found.merged[0].size.bytes);
}

#[test]
fn a_removed_worktree_log_row_says_the_check_answered() {
    let (_dir, repo, _linked) = merged();
    let found = merged_worktrees(&[repo], &stop());

    let log = remove_worktrees(&found, &Fake::quiet(), UnknownUse::Skip, &stop_flag(false));

    assert!(log.rows[0].use_checked);
}

fn ignore_env_files(repo: &Path) {
    std::fs::write(repo.join(".git/info/exclude"), ".env\n").unwrap();
}

#[test]
fn a_merged_worktree_with_an_ignored_file_stays_and_is_counted_as_ignored_files() {
    let (_dir, repo, linked) = merged();
    ignore_env_files(&repo);
    std::fs::write(linked.join(".env"), "SECRET=1\n").unwrap();

    assert!(merged_worktrees(std::slice::from_ref(&repo), &stop()).is_empty());
    let scan = scan_worktrees(&[repo], &stop());

    assert!(scan.merged.is_empty());
    assert_eq!(scan.kept.len(), 1);
    assert_eq!(scan.kept[0].why, KeptWhy::IgnoredFiles);
}

#[test]
fn a_worktree_that_gained_an_ignored_file_after_the_scan_stays() {
    let (_dir, repo, linked) = merged();
    ignore_env_files(&repo);
    let found = merged_worktrees(&[repo], &stop());
    std::fs::write(linked.join(".env"), "SECRET=1\n").unwrap();

    let log = remove_worktrees(&found, &Fake::quiet(), UnknownUse::Skip, &stop_flag(false));

    assert_eq!(log.rows[0].outcome, Err(Skip::Changed));
    assert!(linked.join(".env").exists());
}

#[test]
fn a_set_stop_flag_removes_no_worktree() {
    let (_dir, repo, linked) = merged();
    let found = merged_worktrees(&[repo], &stop());

    let log = remove_worktrees(&found, &Fake::quiet(), UnknownUse::Skip, &stop_flag(true));

    assert!(log.rows.is_empty());
    assert!(linked.exists());
}

fn stop_flag(set: bool) -> std::sync::Arc<AtomicBool> {
    std::sync::Arc::new(AtomicBool::new(set))
}

#[test]
fn a_removed_worktree_log_row_says_the_check_did_not_answer_after_a_confirm_without_processes() {
    let (_dir, repo, _linked) = merged();
    let found = merged_worktrees(&[repo], &stop());
    let probes = Fake {
        processes: None,
        folder: ncrs_space::FolderUse::Free,
    };

    let log = remove_worktrees(
        &found,
        &probes,
        UnknownUse::AllowAfterConfirm,
        &stop_flag(false),
    );

    log.rows[0].outcome.as_ref().unwrap();
    assert!(!log.rows[0].use_checked);
}

#[cfg(feature = "sandbox")]
#[test]
fn the_app_store_build_offers_no_worktrees() {
    let (_dir, repo, _linked) = merged();
    let home = TempDir::new().unwrap();
    let found = ncrs_space::scan(
        &ncrs_space::ScanRequest {
            os: ncrs_space::Os::current(),
            home: home.path().to_path_buf(),
            repos: vec![repo],
            settings: ncrs_space::SpaceSettings {
                show_worktrees: true,
                ..ncrs_space::SpaceSettings::default()
            },
        },
        &Fake::quiet(),
        &stop(),
        |_| {},
    )
    .unwrap();
    assert!(found.worktree_roots.is_empty());
    assert!(found
        .entries
        .iter()
        .all(|entry| !matches!(entry.kind, ncrs_space::EntryKind::Worktree(_))));
}

#[test]
fn measuring_the_worktrees_reports_growing_bytes() {
    let (_dir, repo, linked) = merged();
    std::fs::write(linked.join("big.bin"), vec![b'x'; 64 * 1024]).unwrap();
    let mut reported: Vec<u64> = Vec::new();

    let found = scan_reporting_worktrees(
        std::slice::from_ref(&repo),
        &stop(),
        Duration::ZERO,
        &mut |bytes| reported.push(bytes),
    );

    assert!(!reported.is_empty());
    assert!(reported.is_sorted());
    let total: u64 = found
        .merged
        .iter()
        .map(|worktree| worktree.size.bytes)
        .chain(found.kept.iter().map(|kept| kept.size.bytes))
        .sum();
    assert!(reported.iter().all(|bytes| *bytes <= total));
}

#[test]
fn a_raised_stop_ends_the_worktree_scan_at_once_with_nothing() {
    let (_dir, repo, _linked) = merged();
    let raised = Arc::new(AtomicBool::new(true));

    let found = scan_worktrees(&[repo], &raised);

    assert!(found.merged.is_empty());
    assert!(found.kept.is_empty());
}

#[test]
fn the_catalog_is_reported_before_the_worktrees_and_the_reports_are_the_result() {
    let (_dir, repo, linked) = merged();
    let home = TempDir::new().unwrap();
    common::write(&home.path().join(".bun/install/cache/a"), 300);
    let mut reported: Vec<ncrs_space::Entry> = Vec::new();

    let found = ncrs_space::scan_reporting(
        &ncrs_space::ScanRequest {
            os: ncrs_space::Os::current(),
            home: home.path().to_path_buf(),
            repos: vec![repo],
            settings: ncrs_space::SpaceSettings {
                show_worktrees: true,
                ..ncrs_space::SpaceSettings::default()
            },
        },
        &Fake::quiet(),
        &stop(),
        |_| {},
        |entry| reported.push(entry.clone()),
    )
    .unwrap();

    let catalog = reported
        .iter()
        .position(|entry| matches!(entry.kind, ncrs_space::EntryKind::Catalog(_)))
        .unwrap();
    let worktree = reported
        .iter()
        .position(|entry| entry.path == linked)
        .unwrap();
    assert!(catalog < worktree);
    let mut result = found.entries.clone();
    result.sort_by_key(|entry| entry.path.clone());
    reported.sort_by_key(|entry| entry.path.clone());
    assert_eq!(reported, result);
}

#[test]
fn a_removed_worktree_whose_branch_git_keeps_is_reported() {
    let (_dir, repo, linked) = merged();
    let found = merged_worktrees(std::slice::from_ref(&repo), &stop());
    // A held ref lock makes git refuse the branch delete but not the folder removal.
    std::fs::write(repo.join(".git/refs/heads/feat.lock"), "").unwrap();

    let log = remove_worktrees(&found, &Fake::quiet(), UnknownUse::Skip, &stop_flag(false));

    assert!(!linked.exists());
    assert_eq!(log.rows[0].outcome, Ok(found[0].size.bytes));
    assert_eq!(log.branch_kept, std::slice::from_ref(&linked));
}
