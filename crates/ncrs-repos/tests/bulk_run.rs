//! A bulk action over the favourites or the marked repos: the queue, the
//! result, the retry and what is locked while it runs.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{done, fixture, read, repo, row, shown, summary, ui, Fixture};
use ncrs_repos::{update, Action, BulkAction, CleanupMessage, Done, Outcome, Scope, Ui};
use ncrs_ui_kit::git_state::RunOutcome;
use ncrs_ui_kit::page::list_page::PageMessage;

const NAMES: [&str; 6] = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"];

fn behind_fixture(favourites: usize) -> Fixture {
    let mut fixture = fixture(&NAMES, favourites);
    for name in NAMES {
        fixture.reading(name, read(summary(2, 0, 0)));
    }
    fixture
}

fn finish(fixture: &mut Fixture, name: &str, outcome: Outcome) {
    fixture.step_done(
        repo(name),
        ncrs_repos::Executed {
            outcome,
            ran: Vec::new(),
            after: None,
        },
    );
}

/// The place of the fetch entry in the menu of a row.
const FETCH_MENU_ENTRY: usize = 1;

#[test]
fn the_action_runs_on_the_favourites_when_nothing_is_marked() {
    let mut fixture = behind_fixture(3);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let run = fixture.state.run().unwrap();
    assert_eq!(run.scope(), Scope::Favourites(3));
    assert_eq!(run.targets().len(), 3);
}

#[test]
fn marked_repos_win_over_the_favourites() {
    let mut fixture = behind_fixture(3);
    fixture.tick("echo");
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let run = fixture.state.run().unwrap();
    assert_eq!(run.scope(), Scope::Marked(1));
    assert_eq!(run.targets(), [repo("echo")]);
}

#[test]
fn without_marks_and_favourites_the_row_of_the_cursor_is_meant() {
    let mut fixture = behind_fixture(0);
    fixture.click("delta");
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let run = fixture.state.run().unwrap();
    assert_eq!(run.scope(), Scope::Row);
    assert_eq!(run.targets(), [repo("delta")]);
}

#[test]
fn the_menu_of_a_row_means_that_row_or_the_marks_it_is_one_of() {
    for (row, scope) in [("delta", Scope::Row), ("echo", Scope::Marked(2))] {
        let mut opened = behind_fixture(3);
        opened.tick("echo");
        opened.tick("foxtrot");
        opened.pick(row, FETCH_MENU_ENTRY);
        assert_eq!(opened.state.run().unwrap().scope(), scope, "{row}");
    }
}

#[test]
fn no_more_than_the_concurrency_run_at_once_and_the_queue_moves_up() {
    let mut fixture = behind_fixture(6);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let run = fixture.state.run().unwrap();
    assert_eq!((run.running(), run.waiting()), (2, 4));
    finish(&mut fixture, "alpha", Outcome::Updated { behind: 2 });
    let second = fixture.state.run().unwrap();
    assert_eq!((second.running(), second.waiting()), (2, 3));
    assert!(!second.is_finished());
}

#[test]
fn the_banner_counts_what_came_of_each_repo() {
    let mut fixture = behind_fixture(4);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    finish(&mut fixture, "alpha", Outcome::Updated { behind: 2 });
    finish(&mut fixture, "bravo", Outcome::AlreadyCurrent);
    finish(
        &mut fixture,
        "charlie",
        Outcome::Failed {
            last_line: "fatal".to_owned(),
        },
    );
    finish(&mut fixture, "delta", Outcome::Behind { behind: 1 });
    let run = fixture.state.run().unwrap();
    assert!(run.is_finished());
    let summary = run.summary();
    assert_eq!(summary.total(), 4);
    assert_eq!(summary.count(RunOutcome::Updated), 1);
    assert_eq!(
        summary.count(RunOutcome::Behind),
        1,
        "nothing was taken over"
    );
    assert_eq!(summary.count(RunOutcome::Failed), 1);
}

#[test]
fn a_second_action_is_ignored_while_the_first_runs() {
    let mut fixture = behind_fixture(3);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    fixture.send(ui(Ui::Bulk(BulkAction::Both)));
    assert_eq!(fixture.state.run().unwrap().action(), BulkAction::Fetch);
}

#[test]
fn retry_runs_only_the_repos_that_failed() {
    let mut fixture = behind_fixture(3);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    finish(&mut fixture, "alpha", Outcome::Updated { behind: 2 });
    finish(
        &mut fixture,
        "bravo",
        Outcome::Failed {
            last_line: "fatal".to_owned(),
        },
    );
    finish(&mut fixture, "charlie", Outcome::AlreadyCurrent);
    fixture.send(ui(Ui::RetryFailed));
    let run = fixture.state.run().unwrap();
    assert_eq!(run.running(), 1);
    assert!(run
        .result(&repo("bravo"))
        .is_some_and(|result| matches!(result, Outcome::Running)));
    assert_eq!(run.targets().len(), 3);
}

#[test]
fn escape_closes_a_finished_run_but_not_a_running_one() {
    let mut fixture = behind_fixture(1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    fixture.press("esc");
    assert!(fixture.state.run().is_some());
    finish(&mut fixture, "alpha", Outcome::AlreadyCurrent);
    fixture.press("esc");
    assert!(fixture.state.run().is_none());
}

#[test]
fn only_problems_keeps_the_repos_that_went_wrong() {
    let mut fixture = behind_fixture(3);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    finish(&mut fixture, "alpha", Outcome::Updated { behind: 2 });
    assert!(!fixture.state.run().unwrap().has_problems());
    finish(
        &mut fixture,
        "bravo",
        Outcome::Failed {
            last_line: "fatal".to_owned(),
        },
    );
    finish(&mut fixture, "charlie", Outcome::AlreadyCurrent);
    assert!(fixture.state.run().unwrap().has_problems());
    fixture.send(ui(Ui::OnlyProblemsToggled));
    let shown: Vec<_> = shown(&fixture.state);
    assert_eq!(shown, [repo("bravo")]);
}

#[test]
fn trying_again_shows_the_whole_list_and_not_an_empty_one() {
    let mut fixture = behind_fixture(1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let failed = Outcome::Failed {
        last_line: "fatal".to_owned(),
    };
    finish(&mut fixture, "alpha", failed);
    fixture.send(ui(Ui::OnlyProblemsToggled));
    fixture.send(ui(Ui::RetryFailed));
    assert!(shown(&fixture.state).len() > 1);
}

#[test]
fn nothing_is_tried_again_while_the_clean_up_is_open() {
    let mut fixture = behind_fixture(1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let failed = Outcome::Failed {
        last_line: "fatal".to_owned(),
    };
    finish(&mut fixture, "alpha", failed);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    assert!(fixture.state.cleanup.is_some());
    fixture.send(ui(Ui::RetryFailed));
    assert_eq!(fixture.state.run().unwrap().running(), 0);
}

#[test]
fn a_result_of_the_run_of_a_closed_tab_does_not_count() {
    let mut fixture = behind_fixture(1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    finish(&mut fixture, "bravo", Outcome::AlreadyCurrent);
    let run = fixture.state.run().unwrap();
    assert_eq!((run.running(), run.done()), (1, 0));
    assert_eq!(run.result(&repo("bravo")), None);

    let executed = ncrs_repos::Executed {
        outcome: Outcome::AlreadyCurrent,
        ran: Vec::new(),
        after: Some(read(summary(0, 0, 0))),
    };
    let closed_tab = fixture.state.job + 1;
    let step = Done::StepDone(closed_tab, repo("alpha"), Box::new(executed));
    fixture.send(done(step));
    let still = fixture.state.run().unwrap();
    assert_eq!((still.running(), still.done()), (1, 0));
    assert_eq!(still.result(&repo("alpha")), Some(&Outcome::Running));
    let known = fixture.state.readings[&repo("alpha")].summary().unwrap();
    assert_eq!(known.behind, 0, "what it read counts");
}

#[test]
fn the_others_come_back_when_the_last_problem_leaves_the_list() {
    let mut fixture = behind_fixture(2);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let last_line = "fatal".to_owned();
    finish(&mut fixture, "alpha", Outcome::Failed { last_line });
    finish(&mut fixture, "bravo", Outcome::AlreadyCurrent);
    fixture.send(ui(Ui::OnlyProblemsToggled));
    assert_eq!(fixture.state.open_groups().len(), 1);
    fixture.send(ui(Ui::RowRemoved(repo("alpha"))));
    assert!(!fixture.state.open_groups().is_empty());
}

#[test]
fn a_run_right_after_the_opening_reads_what_was_not_read_yet() {
    let mut fixture = behind_fixture(1);
    fixture.state.readings.clear();
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let run = fixture.state.run().unwrap();
    assert_eq!(run.result(&repo("alpha")), Some(&Outcome::Running));
}

#[test]
fn the_git_tab_hears_of_a_repository_that_was_read_again() {
    let mut fixture = behind_fixture(1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    let executed = ncrs_repos::Executed {
        outcome: Outcome::AlreadyCurrent,
        ran: Vec::new(),
        after: Some(read(summary(0, 0, 0))),
    };
    let tab = &mut *fixture;
    let step = done(Done::StepDone(
        tab.state.job,
        repo("alpha"),
        Box::new(executed),
    ));
    let (_, actions) = update(&mut tab.state, step, &tab.ctx);
    assert_eq!(actions, [Action::RepoChanged(repo("alpha"))]);
}

#[test]
fn the_menu_of_a_row_offers_no_second_run() {
    let mut fixture = behind_fixture(1);
    let fetch = ui(Ui::BulkOn(BulkAction::Fetch, repo("alpha")));
    let can_fetch = |shown: &mut Fixture| {
        shown.page(PageMessage::MenuAt(row("alpha")));
        let menu = shown.state.page.menu().unwrap();
        let mut items = menu.groups().iter().flatten();
        items.any(|item| item.message.as_ref() == Some(&fetch))
    };
    assert!(can_fetch(&mut fixture));
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    assert!(!can_fetch(&mut fixture));
}

#[test]
fn a_run_writes_one_log_line_per_finished_repo() {
    let mut fixture = behind_fixture(2);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    finish(
        &mut fixture,
        "alpha",
        Outcome::Failed {
            last_line: "fatal: no route".to_owned(),
        },
    );
    let log = fixture.state.run().unwrap().log();
    let last = log.lines(None).last().unwrap();
    assert_eq!(last.repo, "alpha");
    assert_eq!(last.result, "fatal: no route");
}

#[test]
fn nothing_runs_in_the_sandbox() {
    let mut fixture = behind_fixture(3);
    fixture.ctx.actions_available = false;
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    assert!(fixture.state.run().is_none());
}
