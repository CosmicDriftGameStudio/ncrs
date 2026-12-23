//! The keys of the list, as the file panes and the space tab answer them.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{
    bar, done, fixture, found_here, read, repo, row, shown, summary, ui, with_worktree, Fixture,
};
use iced::keyboard::key::Named;
use iced::Size;
use ncrs_git::askpass::{AskRequest, PromptKind};
use ncrs_repos::{
    Action, BulkAction, CleanupMessage, Done, Executed, GroupKey, Outcome, Reading, RepoStop,
    Scope, Split, Ui,
};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::theme::size;

const NAMES: [&str; 5] = ["alpha", "bravo", "charlie", "delta", "echo"];
const FETCH_MENU_ENTRY: usize = 1;
const REMOVE_MENU_ENTRY: usize = 12;

fn at(fixture: &Fixture) -> RepoStop {
    let stops = fixture.state.stops();
    fixture
        .state
        .page
        .list()
        .cursor(&stops)
        .unwrap()
        .key
        .clone()
}

fn finish_the_run(fixture: &mut Fixture, name: &str) {
    fixture.send(done(Done::StepDone(
        repo(name),
        Box::new(Executed {
            outcome: Outcome::AlreadyCurrent,
            ran: Vec::new(),
            after: None,
        }),
    )));
}

fn ask_login(fixture: &mut Fixture, prompt: &str, kind: PromptKind) {
    let job = fixture.state.job;
    fixture.send(done(Done::CredentialAsked(AskRequest {
        id: 1,
        job,
        prompt: prompt.to_owned(),
        kind,
    })));
}

#[test]
fn escape_takes_one_layer_for_each_press_and_closes_the_tab_last() {
    let mut fixture = fixture(&["alpha"], 0);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    finish_the_run(&mut fixture, "alpha");
    fixture.press("/");
    fixture.page(PageMessage::Typed("al".to_owned()));
    assert!(fixture.press("esc").is_empty());
    assert_eq!(
        (fixture.state.filter_focused(), fixture.state.filter()),
        (false, "al")
    );
    fixture.press("menu");
    assert!(fixture.press("esc").is_empty());
    assert_eq!(
        (fixture.state.menu_open(), fixture.state.filter()),
        (false, "al")
    );
    assert!(fixture.press("esc").is_empty());
    assert_eq!(fixture.state.filter(), "");
    assert!(fixture.state.run().is_some());
    assert!(fixture.press("esc").is_empty());
    assert!(fixture.state.run().is_none());
    assert_eq!(fixture.press("esc"), [Action::Closed]);
}

#[test]
fn tab_out_of_the_filter_goes_to_the_next_area() {
    let mut fixture = fixture(&NAMES, 1);
    fixture.press("/ tab");
    assert_eq!(fixture.state.key_mode(), KeyMode::List);
    assert_eq!(bar(&fixture.state), None);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    fixture.press("/ tab");
    assert_eq!(fixture.state.key_mode(), KeyMode::List);
    assert_eq!(bar(&fixture.state), Some(Split::Cleanup));
}

#[test]
fn escape_closes_the_clean_up_pane_after_the_filter_and_before_the_tab() {
    let mut fixture = fixture(&NAMES, 1);
    fixture.page(PageMessage::Typed("al".to_owned()));
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    assert!(fixture.press("esc").is_empty());
    assert_eq!(fixture.state.filter(), "");
    assert!(fixture.state.cleanup.is_some());
    assert!(fixture.press("esc").is_empty());
    assert!(fixture.state.cleanup.is_none());
    assert_eq!(fixture.press("esc"), [Action::Closed]);
}

#[test]
fn a_run_that_is_going_keeps_the_tab_open() {
    let mut fixture = fixture(&NAMES, 1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    assert!(fixture.press("esc esc").is_empty());
    assert!(fixture.state.run().is_some());
}

#[test]
fn the_arrows_stop_on_heads_and_left_and_right_fold_them() {
    let mut fixture = fixture(&NAMES, 2);
    fixture.click("bravo");
    fixture.press("down");
    assert_eq!(at(&fixture), found_here());
    fixture.press("left");
    assert_eq!(shown(&fixture.state), [repo("alpha"), repo("bravo")]);
    fixture.press("right");
    assert_eq!(shown(&fixture.state).len(), NAMES.len());
    fixture.press("down down left");
    assert_eq!(at(&fixture), found_here(), "left on a row goes to its head");
    assert_eq!(shown(&fixture.state).len(), NAMES.len());
    assert!(fixture.press("enter").is_empty());
    assert_eq!(shown(&fixture.state), [repo("alpha"), repo("bravo")]);
}

#[test]
fn space_on_a_head_ticks_its_whole_group_folded_or_not() {
    let mut fixture = fixture(&NAMES, 2);
    fixture.click("bravo");
    fixture.press("down space");
    let found = [repo("charlie"), repo("delta"), repo("echo")];
    assert_eq!(fixture.state.marked_repos(), found);
    fixture.press("left space");
    assert!(fixture.state.marked_repos().is_empty());
    fixture.press("space");
    assert_eq!(fixture.state.marked_repos(), found);
}

#[test]
fn right_on_an_open_head_and_on_a_repository_with_worktrees_changes_nothing() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.reading(
        "alpha",
        read(with_worktree(summary(0, 0, 0), "alpha-wt", "topic")),
    );
    let before = shown(&fixture.state);
    assert!(before.contains(&repo("alpha-wt")));
    fixture.press("up right");
    assert_eq!(
        (at(&fixture), shown(&fixture.state)),
        (found_here(), before.clone())
    );
    fixture.press("down right");
    assert_eq!(
        (at(&fixture), shown(&fixture.state)),
        (row("alpha"), before)
    );
}

#[test]
fn the_cursor_stays_at_its_place_when_its_row_goes() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.click("charlie");
    fixture.send(ui(Ui::RowRemoved(repo("charlie"))));
    assert_eq!(at(&fixture), row("delta"));
    fixture.press("down");
    assert_eq!(at(&fixture), row("echo"));
    fixture.send(ui(Ui::RowRemoved(repo("echo"))));
    assert_eq!(at(&fixture), row("delta"));
}

#[test]
fn the_cursor_keeps_its_row_through_a_reload_and_an_empty_list() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.click("delta");
    fixture.press("cmd+r");
    fixture.send(done(Done::Tick));
    fixture.reading("alpha", read(summary(1, 0, 0)));
    assert_eq!(at(&fixture), row("delta"));

    fixture.reading("alpha", read(summary(0, 0, 0)));
    fixture.send(ui(Ui::OnlyNeedingActionToggled));
    assert!(shown(&fixture.state).is_empty());
    fixture.send(ui(Ui::OnlyNeedingActionToggled));
    assert_eq!(at(&fixture), row("delta"));
}

#[test]
fn a_repository_that_becomes_a_favourite_keeps_the_cursor() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.click("delta");
    fixture.press("*");
    assert_eq!(fixture.state.groups()[0].key, GroupKey::Favourites);
    assert_eq!(at(&fixture), row("delta"));
}

#[test]
fn up_and_down_move_the_list_while_the_filter_keeps_the_keys() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.press("/ down down");
    assert_eq!(at(&fixture), row("charlie"));
    assert_eq!(fixture.state.key_mode(), KeyMode::Field);
}

#[test]
fn command_f_searches_like_the_slash() {
    for chord in ["/", "cmd+f"] {
        let mut fixture = fixture(&NAMES, 0);
        fixture.press(chord);
        assert!(fixture.state.filter_focused(), "{chord}");
    }
}

#[test]
fn a_page_key_goes_as_far_as_the_list_is_high() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.page(PageMessage::Sized(Size::new(900.0, 4.0 * size::REPO_ROW)));
    fixture.press("pagedown");
    assert_eq!(at(&fixture), row("delta"));
}

#[test]
fn home_end_and_the_menu_key_work_in_the_menu() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.reading("alpha", Reading::Gone);
    fixture.click("alpha");
    fixture.press("menu");
    let cursor = |tab: &Fixture| tab.state.page.menu().unwrap().cursor();
    let first = cursor(&fixture);
    fixture.press("end");
    assert_eq!(cursor(&fixture), REMOVE_MENU_ENTRY);
    fixture.press("home");
    assert_eq!(cursor(&fixture), first);
    fixture.press("menu");
    assert!(!fixture.state.menu_open());
}

#[test]
fn a_menu_entry_is_checked_again_when_it_is_picked() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.reading("alpha", Reading::Gone);
    fixture.page(PageMessage::MenuAt(row("alpha")));
    fixture.reading("alpha", read(summary(0, 0, 0)));
    fixture.page(PageMessage::MenuPressed(REMOVE_MENU_ENTRY));
    assert!(fixture.state.store().contains(&repo("alpha")));

    fixture.page(PageMessage::MenuAt(row("alpha")));
    fixture.ctx.actions_available = false;
    fixture.page(PageMessage::MenuPressed(FETCH_MENU_ENTRY));
    assert!(fixture.state.run().is_none());
}

#[test]
fn the_box_of_the_list_drops_the_marks_of_hidden_rows_when_it_unticks() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.tick("alpha");
    fixture.tick("echo");
    fixture.page(PageMessage::Typed("al".to_owned()));
    fixture.page(PageMessage::AllTicked);
    assert!(fixture.state.marked_repos().is_empty());

    fixture.tick("alpha");
    fixture.page(PageMessage::Typed("br".to_owned()));
    fixture.page(PageMessage::AllTicked);
    assert_eq!(fixture.state.marked_repos(), [repo("alpha"), repo("bravo")]);
}

#[test]
fn a_mark_outlives_what_hides_its_row_and_goes_with_the_repository() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.tick("alpha");
    fixture.tick("bravo");
    fixture.page(PageMessage::Typed("echo".to_owned()));
    fixture.page(PageMessage::Folded(found_here()));
    fixture.reading("alpha", Reading::Gone);
    assert_eq!(fixture.state.marked_repos(), [repo("alpha"), repo("bravo")]);
    fixture.send(ui(Ui::RowRemoved(repo("alpha"))));
    fixture.send(done(Done::Learn(repo("alpha"))));
    assert_eq!(fixture.state.marked_repos(), [repo("bravo")]);
}

#[test]
fn the_shortcuts_of_the_tab_rest_while_a_bar_has_the_keys_and_find_leaves_it() {
    let mut fixture = fixture(&NAMES, 1);
    fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
    fixture.press("tab");
    assert_eq!(bar(&fixture.state), Some(Split::Log));
    assert!(fixture.press("* cmd+alt+f").is_empty());
    assert!(fixture.state.store().is_favourite(&repo("alpha")));
    fixture.press("/");
    assert_eq!(bar(&fixture.state), None);
    assert!(fixture.state.filter_focused());
}

#[test]
fn without_marks_an_action_means_the_favourites_and_without_them_the_row() {
    let mut starred = fixture(&NAMES, 2);
    starred.click("echo");
    assert_eq!(
        starred.state.targets(),
        (Scope::Favourites(2), vec![repo("alpha"), repo("bravo")])
    );
    let mut plain = fixture(&NAMES, 0);
    plain.click("echo");
    assert_eq!(plain.state.targets(), (Scope::Row, vec![repo("echo")]));
}

#[test]
fn a_login_dialog_takes_text_and_holds_the_keys_of_the_list() {
    let mut fixture = fixture(&NAMES, 0);
    ask_login(
        &mut fixture,
        "Username for 'https://example.invalid': ",
        PromptKind::Text,
    );
    assert_eq!(fixture.state.key_mode(), KeyMode::Text);
    assert!(fixture.state.takes_text());
    for key in [Named::ArrowDown, Named::Space, Named::Enter] {
        assert!(fixture.leaves_to_the_field(key), "{key:?}");
    }
}
