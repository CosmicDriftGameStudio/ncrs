//! The clean-up pane: open, read, tick, confirm, results, and what is stale.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{bar, done, fixture, repo, ui, Fixture};
use ncrs_git::{
    ActionError, CleanupBranch, CleanupList, CleanupReason, CleanupReport, CleanupResult,
    CleanupRow, CleanupTarget, KeepReason, Kept, UndoAction, UndoRecord, UndoSummary,
};
use ncrs_repos::{
    update, CleanupDone, CleanupMessage, Done, Line, Phase, RepoState, Scan, Split, Ui,
};

const NAMES: [&str; 2] = ["alpha", "bravo"];

/// The place of the clean-up entry in the menu of a row.
const CLEANUP_MENU_ENTRY: usize = 6;

fn branch(name: &str) -> CleanupBranch {
    CleanupBranch {
        name: name.to_owned(),
        sha: "abc".to_owned(),
        reason: CleanupReason::InDefault,
        upstream: Some(format!("origin/{name}")),
        tip_time: 0,
        remote_tip: Some("def".to_owned()),
    }
}

fn scan(names: &[&str]) -> Scan {
    Scan {
        list: CleanupList {
            branches: names.iter().map(|name| branch(name)).collect(),
            worktrees: Vec::new(),
            kept: vec![Kept {
                name: "wip".to_owned(),
                is_worktree: false,
                why: KeepReason::NotMerged,
            }],
        },
        default_branch: Some("main".to_owned()),
        fetch_error: None,
    }
}

fn pane(fixture: &Fixture) -> &ncrs_repos::Cleanup {
    fixture.state.cleanup.as_ref().unwrap()
}

fn cursor(fixture: &Fixture) -> Option<Line> {
    let stops = pane(fixture).stops();
    let stop = pane(fixture).page.list().cursor(&stops);
    stop.map(|under| under.key.clone())
}

fn scanned(fixture: &mut Fixture, name: &str, result: Result<Scan, String>) {
    let generation = fixture.state.cleanup_generation;
    fixture.send(done(Done::Cleanup(CleanupDone::Scanned(
        generation,
        repo(name),
        Box::new(result),
    ))));
}

/// Opens the pane and answers both reads, so it is `Ready`.
fn ready() -> Fixture {
    let mut fixture = fixture(&NAMES, 2);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    scanned(&mut fixture, "alpha", Ok(scan(&["one", "two"])));
    scanned(&mut fixture, "bravo", Ok(scan(&["three"])));
    fixture
}

fn done_report(names: &[&str]) -> CleanupReport {
    CleanupReport {
        rows: names
            .iter()
            .map(|name| CleanupRow {
                target: CleanupTarget::Branch((*name).to_owned()),
                result: Ok(()),
            })
            .collect(),
        undo: None,
    }
}

#[test]
fn open_reads_the_repositories_then_lists_what_they_offer() {
    let mut fixture = fixture(&NAMES, 2);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    assert_eq!(pane(&fixture).phase, Phase::Reading);
    scanned(&mut fixture, "alpha", Ok(scan(&["one"])));
    assert_eq!(pane(&fixture).phase, Phase::Reading);
    scanned(&mut fixture, "bravo", Ok(scan(&["two"])));
    assert_eq!(pane(&fixture).phase, Phase::Ready);
    assert_eq!(pane(&fixture).stops().len(), 4);
}

#[test]
fn space_ticks_a_row_and_a_group() {
    let mut fixture = ready();
    fixture.press("down");
    fixture.press("space");
    let is_first_ticked = |tab: &Fixture| {
        let items = pane(tab).items(&repo("alpha"));
        pane(tab).is_ticked(&items[0])
    };
    assert!(!is_first_ticked(&fixture));
    assert_eq!(pane(&fixture).ticked().0, 2);

    fixture.press("up");
    fixture.press("space");
    assert!(is_first_ticked(&fixture));
    fixture.press("space");
    assert_eq!(cursor(&fixture), Some(Line::Group(repo("alpha"))));
    assert_eq!(pane(&fixture).ticked().0, 1);
}

#[test]
fn the_answer_runs_the_plans_and_escape_closes_the_pane() {
    let mut fixture = ready();
    fixture.press("enter tab enter");
    assert_eq!(pane(&fixture).phase, Phase::Deleting);
    assert_eq!(pane(&fixture).plans.len(), 2);
    fixture.press("esc");
    assert!(fixture.state.cleanup.is_some(), "no close while deleting");

    let mut unconfirmed = ready();
    unconfirmed.press("esc");
    assert!(unconfirmed.state.cleanup.is_none());
}

#[test]
fn a_failed_row_stays_visible_next_to_the_deleted_ones() {
    let mut fixture = ready();
    fixture.press("enter tab enter");
    let generation = fixture.state.cleanup_generation;
    let mut report = done_report(&["one"]);
    report.rows.push(CleanupRow {
        target: CleanupTarget::Branch("two".to_owned()),
        result: Err(ActionError::Other {
            git_output: "two changed since the scan".to_owned(),
        }),
    });
    fixture.send(done(Done::Cleanup(CleanupDone::Deleted(
        generation,
        repo("alpha"),
        Box::new(Ok(report)),
    ))));
    fixture.send(done(Done::Cleanup(CleanupDone::Deleted(
        generation,
        repo("bravo"),
        Box::new(Ok(done_report(&["three"]))),
    ))));
    let pane = pane(&fixture);
    assert_eq!(pane.phase, Phase::Done);
    let items = pane.items(&repo("alpha"));
    assert_eq!(pane.result_of(&items[0]), Some(CleanupResult::Deleted));
    assert!(matches!(
        pane.result_of(&items[1]),
        Some(CleanupResult::Failed(_))
    ));
    let counts = pane.result_counts();
    assert_eq!((counts.deleted, counts.failed), (2, 1));
}

#[test]
fn a_locked_sandbox_opens_nothing() {
    let mut fixture = fixture(&NAMES, 2);
    fixture.ctx.actions_available = false;
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    assert!(fixture.state.cleanup.is_none());
}

#[test]
fn a_failed_read_shows_as_failed_and_does_not_block_the_rest() {
    let mut fixture = fixture(&NAMES, 2);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    scanned(&mut fixture, "alpha", Err("no network".to_owned()));
    scanned(&mut fixture, "bravo", Ok(scan(&["two"])));
    assert_eq!(pane(&fixture).phase, Phase::Ready);
    assert!(matches!(
        pane(&fixture).repos.get(&repo("alpha")),
        Some(RepoState::Failed(_))
    ));
}

#[test]
fn a_read_that_arrives_after_the_delete_began_changes_nothing() {
    let mut fixture = fixture(&NAMES, 2);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    scanned(&mut fixture, "alpha", Ok(scan(&["one"])));
    scanned(&mut fixture, "bravo", Ok(scan(&["two"])));
    fixture.press("enter tab enter");
    let plans = pane(&fixture).plans.clone();
    scanned(&mut fixture, "alpha", Ok(scan(&["one", "surprise"])));
    assert_eq!(pane(&fixture).plans, plans);
    assert_eq!(pane(&fixture).items(&repo("alpha")).len(), 1);
}

#[test]
fn a_result_of_an_earlier_opening_is_dropped() {
    let mut fixture = ready();
    fixture.press("enter tab enter");
    let old = fixture.state.cleanup_generation;
    let _ = old;
    // Close is refused while deleting, so finish, close and open again.
    fixture.send(done(Done::Cleanup(CleanupDone::Deleted(
        old,
        repo("alpha"),
        Box::new(Ok(done_report(&["one", "two"]))),
    ))));
    fixture.send(done(Done::Cleanup(CleanupDone::Deleted(
        old,
        repo("bravo"),
        Box::new(Ok(done_report(&["three"]))),
    ))));
    fixture.press("esc");
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    assert_eq!(fixture.state.cleanup_generation, old + 1);

    fixture.send(done(Done::Cleanup(CleanupDone::Scanned(
        old,
        repo("alpha"),
        Box::new(Ok(scan(&["stale"]))),
    ))));
    fixture.send(done(Done::Cleanup(CleanupDone::Deleted(
        old,
        repo("alpha"),
        Box::new(Ok(done_report(&["stale"]))),
    ))));
    fixture.send(done(Done::Cleanup(CleanupDone::Undone(
        old,
        vec![(repo("alpha"), Ok(()))],
    ))));
    let pane = pane(&fixture);
    assert_eq!(pane.phase, Phase::Reading);
    assert!(pane.reports.is_empty());
    assert!(pane.scan(&repo("alpha")).is_none());
}

/// How many tasks another press of undo starts.
fn undo_starts(fixture: &mut Fixture) -> usize {
    let tab = &mut **fixture;
    let undo = ui(Ui::Cleanup(CleanupMessage::Undo));
    update(&mut tab.state, undo, &tab.ctx).0.units()
}

/// Both repositories lost a branch that undo can bring back.
fn deleted() -> Fixture {
    deleted_with(&done_report(&["one"]))
}

fn deleted_with(report: &CleanupReport) -> Fixture {
    let mut fixture = ready();
    fixture.press("enter tab enter");
    let generation = fixture.state.cleanup_generation;
    for name in NAMES {
        fixture.send(done(Done::Cleanup(CleanupDone::Deleted(
            generation,
            repo(name),
            Box::new(Ok(CleanupReport {
                undo: Some(UndoRecord {
                    summary: UndoSummary::CleanUp { branches: 1 },
                    description: String::new(),
                    action: UndoAction::RecreateBranches(Vec::new()),
                }),
                ..report.clone()
            })),
        ))));
    }
    fixture
}

fn undone(fixture: &mut Fixture, result: Result<(), String>) {
    let generation = fixture.state.cleanup_generation;
    let results = NAMES.map(|name| (repo(name), result.clone())).to_vec();
    fixture.send(done(Done::Cleanup(CleanupDone::Undone(
        generation, results,
    ))));
}

#[test]
fn undo_takes_a_deletion_back_after_its_pane_was_closed() {
    let mut fixture = deleted();
    fixture.press("esc");
    assert!(fixture.state.cleanup.is_none());
    assert!(fixture.state.can_undo_cleanup());

    assert_eq!(undo_starts(&mut fixture), 1);
    assert_eq!(pane(&fixture).undos.len(), NAMES.len());
    undone(&mut fixture, Ok(()));
    assert_eq!(pane(&fixture).undone.as_ref().unwrap().branches, 2);
    assert!(!fixture.state.can_undo_cleanup());
}

#[test]
fn undo_leaves_a_deleted_worktree_and_what_failed_in_the_result() {
    let mut report = done_report(&["one", "two"]);
    report.rows[1].result = Err(ActionError::Other {
        git_output: "not merged".to_owned(),
    });
    report.rows.push(CleanupRow {
        target: CleanupTarget::Worktree(repo("alpha-wt")),
        result: Ok(()),
    });
    let mut fixture = deleted_with(&report);
    assert_eq!(undo_starts(&mut fixture), 1);
    undone(&mut fixture, Ok(()));
    let result = pane(&fixture).reports[&repo("alpha")].as_ref().unwrap();
    let left: Vec<_> = result.rows.iter().map(|row| &row.target).collect();
    assert_eq!(
        left,
        [
            &CleanupTarget::Branch("two".to_owned()),
            &CleanupTarget::Worktree(repo("alpha-wt"))
        ]
    );
}

#[test]
fn an_undo_that_runs_is_not_started_again() {
    let mut fixture = deleted();
    assert_eq!(undo_starts(&mut fixture), 1);
    assert_eq!(undo_starts(&mut fixture), 0, "the pane is open");
    fixture.press("esc");
    assert_eq!(undo_starts(&mut fixture), 0, "the pane was closed");

    undone(&mut fixture, Err("the disk is gone".to_owned()));
    assert_eq!(undo_starts(&mut fixture), 1, "it failed, so once more");
    fixture.press("esc");
    undone(&mut fixture, Ok(()));
    assert_eq!(undo_starts(&mut fixture), 0, "all is back");
}

#[test]
fn the_menu_opens_the_pane_for_its_row_without_marks_or_favourites() {
    let mut fixture = fixture(&["alpha", "bravo"], 0);
    fixture.pick("bravo", CLEANUP_MENU_ENTRY);
    let opened = pane(&fixture);
    assert_eq!(opened.scope, ncrs_repos::Scope::Row);
    assert_eq!(opened.order, [repo("bravo")]);
}

#[test]
fn enter_does_not_confirm_the_delete_while_a_bar_has_the_keys() {
    let mut fixture = ready();
    fixture.press("tab tab enter");
    assert_eq!(bar(&fixture.state), Some(Split::Cleanup));
    assert!(pane(&fixture).question.is_none());
    assert_eq!(pane(&fixture).phase, Phase::Ready);
}
