//! A run leaves the list as it is, and the switch that hides the worktrees.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{done, fixture, read, repo, shown, summary, ui, with_worktree, Fixture};
use ncrs_config::repos::ReposSettings;
use ncrs_repos::{Action, BulkAction, Done, Outcome, RepoStop, Ui};
use ncrs_ui_kit::page::list_page::PageMessage;

const NAMES: [&str; 4] = ["alpha", "bravo", "charlie", "delta"];

fn with_worktrees() -> Fixture {
    let mut fixture = fixture(&NAMES, 0);
    fixture.reading(
        "bravo",
        read(with_worktree(summary(0, 0, 0), "bravo-wt", "feature")),
    );
    fixture
}

#[test]
fn a_run_on_one_row_leaves_the_list_as_it_is_and_the_result_lies_at_the_row() {
    let mut fixture = with_worktrees();
    fixture.click("charlie");
    let before = shown(&fixture.state);
    let groups_before = fixture.state.groups().len();

    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    assert_eq!(shown(&fixture.state), before);
    assert_eq!(fixture.state.groups().len(), groups_before);

    fixture.send(done(Done::StepDone(
        repo("charlie"),
        Box::new(ncrs_repos::Executed {
            outcome: Outcome::AlreadyCurrent,
            ran: Vec::new(),
            after: None,
        }),
    )));
    assert_eq!(shown(&fixture.state), before);
    let run = fixture.state.run().unwrap();
    assert_eq!(run.result(&repo("charlie")), Some(&Outcome::AlreadyCurrent));
    assert_eq!(run.result(&repo("alpha")), None);
}

fn remembers(fixture: &Fixture, show_worktrees: bool) -> Vec<Action> {
    vec![Action::SettingsChanged(ReposSettings {
        show_worktrees,
        ..fixture.ctx.settings.clone()
    })]
}

#[test]
fn switching_the_worktrees_off_drops_their_rows_and_moves_the_cursor_to_the_repo() {
    let mut fixture = with_worktrees();
    let worktree_rows = |shown: &Fixture| {
        shown
            .state
            .groups()
            .iter()
            .flat_map(|group| group.rows.iter())
            .filter(|row| row.path != row.owner)
            .count()
    };
    assert_eq!(worktree_rows(&fixture), 1);
    let worktree = shown(&fixture.state)
        .into_iter()
        .find(|path| *path != repo("bravo") && path.to_string_lossy().contains("bravo-wt"))
        .unwrap();
    fixture.page(PageMessage::Pressed(RepoStop::Row(worktree)));

    let switched_off = fixture.send(ui(Ui::ShowWorktreesToggled));

    assert_eq!(switched_off, remembers(&fixture, false));
    assert_eq!(worktree_rows(&fixture), 0);
    assert_eq!(shown(&fixture.state).len(), NAMES.len());
    assert_eq!(fixture.state.cursor(), Some(repo("bravo")));

    let switched_on = fixture.send(ui(Ui::ShowWorktreesToggled));
    assert_eq!(switched_on, remembers(&fixture, true));
    assert_eq!(worktree_rows(&fixture), 1);
}

#[test]
fn the_tab_opens_with_the_remembered_switch() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.ctx.settings.show_worktrees = false;
    let (state, _task) = ncrs_repos::open(&fixture.ctx);
    assert!(!state.show_worktrees());
}

/// The index of the push entry in the row menu: the sixth.
const PUSH_MENU_ENTRY: usize = 5;

fn worktree_row_of_bravo(fixture: &Fixture) -> std::path::PathBuf {
    shown(&fixture.state)
        .into_iter()
        .find(|path| *path != repo("bravo") && path.to_string_lossy().contains("bravo-wt"))
        .unwrap()
}

#[test]
fn the_menu_of_a_worktree_row_cannot_push_but_that_of_its_repo_can() {
    let mut fixture = with_worktrees();
    let worktree = worktree_row_of_bravo(&fixture);

    fixture.page(PageMessage::MenuAt(RepoStop::Row(worktree)));
    fixture.page(PageMessage::MenuPressed(PUSH_MENU_ENTRY));
    assert!(fixture.state.run().is_none());

    fixture.pick("bravo", PUSH_MENU_ENTRY);
    assert!(fixture.state.run().is_some());
}

#[test]
fn a_push_with_the_cursor_on_a_worktree_row_starts_no_run() {
    let mut fixture = with_worktrees();
    let worktree = worktree_row_of_bravo(&fixture);
    fixture.page(PageMessage::Pressed(RepoStop::Row(worktree)));

    fixture.send(ui(Ui::Bulk(BulkAction::Push)));
    assert!(fixture.state.run().is_none());

    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    assert!(fixture.state.run().is_some());
}
