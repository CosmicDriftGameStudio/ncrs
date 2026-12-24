//! What Hermes says about folders a run left alone, and what the list keeps of a run's
//! deletions: the worktree counts of the group head shrink with the deleted worktrees.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use common::{catalog, ctx, log_of, now, path, scan_of, send, small_scan, tab, worktree, GB};
use ncrs_core::FolderSize;
use ncrs_i18n::Language;
use ncrs_space::{
    CatalogId, Holder, KeptWhy, KeptWorktree, LogRow, Skip, WorktreeCount, WorktreeRoot,
};
use ncrs_space_view::{skipped_lines, Done, Finished, Message, Ui};

fn skipped_row(folder: &str, bytes: u64, skip: Skip) -> LogRow {
    LogRow {
        path: path(folder),
        size: bytes,
        outcome: Err(skip),
        last_used: None,
        use_checked: false,
        at: now(),
    }
}

fn deleted_row(folder: &str, bytes: u64) -> LogRow {
    LogRow {
        path: path(folder),
        size: bytes,
        outcome: Ok(bytes),
        last_used: None,
        use_checked: true,
        at: now(),
    }
}

#[test]
fn skipped_folders_of_one_kind_and_reason_are_one_line_with_a_count() {
    let ctx = ctx();
    let scan = scan_of(
        vec![
            catalog("/Users/marc/code/a/target", CatalogId::CargoTarget, GB),
            catalog("/Users/marc/code/b/target", CatalogId::CargoTarget, GB),
            catalog("/Users/marc/code/c/target", CatalogId::CargoTarget, GB),
            catalog("/Users/marc/.yarn/cache", CatalogId::Yarn, GB),
            worktree("/Users/marc/code/ncrs/.wt/old-a", "feat/old-a", GB),
            worktree("/Users/marc/code/ncrs/.wt/old-b", "feat/old-b", GB),
        ],
        true,
    );
    let (state, _) = tab(scan, &ctx);
    let cargo = || {
        Skip::ToolRunning(Holder {
            pid: 1,
            name: "cargo".to_owned(),
        })
    };
    let log = log_of(vec![
        skipped_row("/Users/marc/code/a/target", GB, cargo()),
        skipped_row("/Users/marc/code/b/target", GB, cargo()),
        skipped_row("/Users/marc/code/c/target", GB, cargo()),
        skipped_row("/Users/marc/.yarn/cache", GB, cargo()),
        skipped_row("/Users/marc/code/ncrs/.wt/old-a", GB, Skip::UseUnknown),
        skipped_row("/Users/marc/code/ncrs/.wt/old-b", GB, Skip::UseUnknown),
    ]);

    let lines = skipped_lines(state.rows(), &log, Language::German);

    assert_eq!(
        lines,
        vec![
            "3 Rust-Builds habe ich stehen lassen, weil cargo gerade läuft.".to_owned(),
            "cache habe ich stehen lassen, weil cargo gerade läuft.".to_owned(),
            "2 Worktrees habe ich stehen lassen: Benutzung nicht prüfbar.".to_owned(),
        ]
    );
}

#[test]
fn closing_the_result_takes_the_removed_worktrees_out_of_the_group_head_too() {
    let ctx = ctx();
    let mut scan = (*small_scan()).clone();
    let count = WorktreeCount {
        count: 3,
        bytes: 15 * GB,
    };
    scan.worktree_roots.push(WorktreeRoot {
        folder: path("/Users/marc/code/ncrs/.wt"),
        total: count,
        merged: count,
        kept: WorktreeCount::default(),
        kept_list: Vec::new(),
    });
    let (mut state, _) = tab(Arc::new(scan), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    let run = state.running().unwrap().run;
    let log = log_of(vec![
        deleted_row("/Users/marc/.cargo-target", 40 * GB),
        deleted_row("/Users/marc/code/ncrs/.wt/old-a", 11 * GB),
    ]);
    send(
        &mut state,
        Message::Done(Done::RunFinished(Finished {
            run,
            log,
            free_after: Some(129 * GB),
            log_error: None,
        })),
        &ctx,
    );

    send(&mut state, Message::Ui(Ui::CloseResult), &ctx);

    let root = &state.scan().unwrap().worktree_roots[0];
    assert_eq!((root.total.count, root.total.bytes), (2, 4 * GB));
    assert_eq!(root.merged.count, 2);
}

#[test]
fn a_removed_worktree_that_was_in_use_counts_off_the_kept_side_of_its_group_head() {
    let ctx = ctx();
    let mut scan = (*small_scan()).clone();
    scan.worktree_roots.push(WorktreeRoot {
        folder: path("/Users/marc/code/ncrs/.wt"),
        total: WorktreeCount {
            count: 3,
            bytes: 15 * GB,
        },
        merged: WorktreeCount {
            count: 2,
            bytes: 4 * GB,
        },
        kept: WorktreeCount {
            count: 1,
            bytes: 11 * GB,
        },
        kept_list: vec![KeptWorktree {
            repo: path("/Users/marc/code/ncrs"),
            path: path("/Users/marc/code/ncrs/.wt/old-a"),
            branch: Some("feat/old-a".to_owned()),
            size: FolderSize {
                bytes: 11 * GB,
                partial: false,
            },
            modified: None,
            why: KeptWhy::InUse,
        }],
    });
    let (mut state, _) = tab(Arc::new(scan), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    let run = state.running().unwrap().run;
    send(
        &mut state,
        Message::Done(Done::RunFinished(Finished {
            run,
            log: log_of(vec![deleted_row(
                "/Users/marc/code/ncrs/.wt/old-a",
                11 * GB,
            )]),
            free_after: None,
            log_error: None,
        })),
        &ctx,
    );

    send(&mut state, Message::Ui(Ui::CloseResult), &ctx);

    let root = &state.scan().unwrap().worktree_roots[0];
    assert_eq!((root.total.count, root.total.bytes), (2, 4 * GB));
    assert_eq!((root.merged.count, root.merged.bytes), (2, 4 * GB));
    assert_eq!((root.kept.count, root.kept.bytes), (0, 0));
    assert!(root.kept_list.is_empty());
}

#[test]
fn a_removed_worktree_counts_off_the_root_of_its_own_folder_not_an_enclosing_one() {
    let ctx = ctx();
    let mut scan = (*scan_of(
        vec![worktree(
            "/Users/marc/code/ncrs/.wt/team/old-b",
            "feat/old-b",
            4 * GB,
        )],
        true,
    ))
    .clone();
    let root = |folder: &str, count: usize, bytes: u64| {
        let counted = WorktreeCount { count, bytes };
        WorktreeRoot {
            folder: path(folder),
            total: counted,
            merged: counted,
            kept: WorktreeCount::default(),
            kept_list: Vec::new(),
        }
    };
    scan.worktree_roots = vec![
        root("/Users/marc/code/ncrs/.wt", 5, 20 * GB),
        root("/Users/marc/code/ncrs/.wt/team", 2, 8 * GB),
    ];
    let (mut state, _) = tab(Arc::new(scan), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    let run = state.running().unwrap().run;
    send(
        &mut state,
        Message::Done(Done::RunFinished(Finished {
            run,
            log: log_of(vec![deleted_row(
                "/Users/marc/code/ncrs/.wt/team/old-b",
                4 * GB,
            )]),
            free_after: None,
            log_error: None,
        })),
        &ctx,
    );

    send(&mut state, Message::Ui(Ui::CloseResult), &ctx);

    let roots = &state.scan().unwrap().worktree_roots;
    assert_eq!(
        (roots[0].total.count, roots[0].total.bytes),
        (5, 20 * GB),
        "the enclosing folder keeps its count"
    );
    assert_eq!((roots[1].total.count, roots[1].total.bytes), (1, 4 * GB));
}
