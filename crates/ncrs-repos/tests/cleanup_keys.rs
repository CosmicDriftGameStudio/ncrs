//! The keys of the clean-up pane: Enter asks, and only the answer deletes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{bar, done, fixture, repo, ui, Fixture};
use ncrs_git::{CleanupBranch, CleanupList, CleanupReason, CleanupWorktree};
use ncrs_repos::{
    Area, Cleanup, CleanupDone, CleanupMessage, Done, Line, Message, Phase, Scan, Split, Ui,
};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::kit::Check;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::theme::size;

const NAMES: [&str; 2] = ["alpha", "bravo"];

fn branch(name: &str) -> CleanupBranch {
    CleanupBranch {
        name: name.to_owned(),
        sha: "abc".to_owned(),
        reason: CleanupReason::InDefault,
        upstream: None,
        tip_time: 0,
        remote_tip: None,
    }
}

fn worktree(name: &str, ignored_files: &[&str]) -> CleanupWorktree {
    CleanupWorktree {
        path: repo(name),
        branch: branch(name),
        ignored_files: ignored_files.iter().map(|&file| file.to_owned()).collect(),
    }
}

fn pane(fixture: &Fixture) -> &Cleanup {
    fixture.state.cleanup.as_ref().unwrap()
}

fn cursor(fixture: &Fixture) -> Line {
    let stops = pane(fixture).stops();
    let stop = pane(fixture).page.list().cursor(&stops);
    stop.unwrap().key.clone()
}

fn scanned(fixture: &mut Fixture, name: &str, branches: &[&str], worktrees: Vec<CleanupWorktree>) {
    let scan = Scan {
        list: CleanupList {
            branches: branches.iter().map(|&merged| branch(merged)).collect(),
            worktrees,
            kept: Vec::new(),
        },
        default_branch: Some("main".to_owned()),
        fetch_error: None,
    };
    let generation = fixture.state.cleanup_generation;
    fixture.send(done(Done::Cleanup(CleanupDone::Scanned(
        generation,
        repo(name),
        Box::new(Ok(scan)),
    ))));
}

/// Two branches in alpha; in bravo one branch and a worktree with ignored files, which only a
/// hand may tick.
fn ready() -> Fixture {
    let mut fixture = fixture(&NAMES, 2);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    scanned(&mut fixture, "alpha", &["one", "two"], Vec::new());
    scanned(
        &mut fixture,
        "bravo",
        &["three"],
        vec![worktree("bravo-wt", &["notes.txt"])],
    );
    assert_eq!(
        pane(&fixture).phase,
        Phase::Ready,
        "every repository is read"
    );
    fixture
}

#[test]
fn enter_asks_from_any_line_and_enter_again_deletes_nothing() {
    for way in ["", "down", "end"] {
        let mut fixture = ready();
        fixture.press(way);
        fixture.press("enter");
        assert_eq!(
            pane(&fixture).question.unwrap().focus(),
            ConfirmFocus::Cancel
        );
        assert_eq!(fixture.state.key_mode(), KeyMode::Question);
        fixture.press("enter");
        assert!(pane(&fixture).question.is_none());
        assert_eq!(pane(&fixture).phase, Phase::Ready, "{way}");
        assert_eq!(pane(&fixture).ticked(), (3, 2));
    }
}

#[test]
fn tab_or_an_arrow_and_enter_delete() {
    for way in ["tab", "right"] {
        let mut fixture = ready();
        fixture.press("enter");
        fixture.press(way);
        fixture.press("enter");
        assert_eq!(pane(&fixture).phase, Phase::Deleting, "{way}");
        assert_eq!(pane(&fixture).plans.len(), 2);
    }
}

#[test]
fn escape_closes_only_the_question_and_keeps_the_ticks() {
    let mut fixture = ready();
    fixture.press("down space enter esc");
    assert!(pane(&fixture).question.is_none());
    assert_eq!(pane(&fixture).ticked(), (2, 2));
}

#[test]
fn the_button_asks_too() {
    let mut fixture = ready();
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Ask)));
    assert!(pane(&fixture).question.is_some());
    assert_eq!(pane(&fixture).phase, Phase::Ready);
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Answered(true))));
    assert_eq!(pane(&fixture).phase, Phase::Deleting);
}

#[test]
fn with_nothing_ticked_there_is_no_question() {
    let mut fixture = ready();
    fixture.press("space down down down space enter");
    assert_eq!(pane(&fixture).ticked().0, 0);
    assert!(pane(&fixture).question.is_none());
}

#[test]
fn mark_all_and_shift_leave_a_worktree_with_ignored_files_to_the_hand() {
    let mut fixture = ready();
    fixture.press("cmd+a");
    let mut items = pane(&fixture).items(&repo("bravo")).into_iter();
    let by_hand = items.find(|item| !item.ignored_files.is_empty()).unwrap();
    assert!(!pane(&fixture).is_ticked(&by_hand));
    fixture.press("home shift+end");
    assert!(!pane(&fixture).is_ticked(&by_hand));
    fixture.send(Message::Pane(PageMessage::Ticked(Line::Group(repo(
        "bravo",
    )))));
    assert!(!pane(&fixture).is_ticked(&by_hand));
    fixture.send(Message::Pane(PageMessage::Ticked(Line::Item(
        by_hand.pick.clone(),
    ))));
    assert!(pane(&fixture).is_ticked(&by_hand));
}

#[test]
fn left_goes_to_the_head_of_the_repository_and_folds_it_next() {
    let mut fixture = ready();
    fixture.press("down down left");
    assert_eq!(cursor(&fixture), Line::Group(repo("alpha")));
    assert!(pane(&fixture).is_open(&repo("alpha")));
    fixture.press("left");
    assert!(!pane(&fixture).is_open(&repo("alpha")));
    fixture.press("right");
    assert!(pane(&fixture).is_open(&repo("alpha")));
}

#[test]
fn a_folded_repository_is_deleted_from_as_well() {
    let mut fixture = ready();
    fixture.press("left enter tab enter");
    assert_eq!(pane(&fixture).plans.len(), 2);
}

#[test]
fn the_boxes_rest_while_the_pane_reads_and_while_it_deletes() {
    let mut reading = fixture(&NAMES, 2);
    reading.send(ui(Ui::Cleanup(CleanupMessage::Open)));
    scanned(&mut reading, "alpha", &["one", "two"], Vec::new());
    let mut deleting = ready();
    deleting.press("enter tab enter");
    for mut busy in [reading, deleting] {
        let phase = pane(&busy).phase;
        let before = pane(&busy).ticked();
        busy.press("space cmd+a down space shift+down enter");
        let first = cursor(&busy);
        busy.send(Message::Pane(PageMessage::Ticked(first)));
        assert_eq!((pane(&busy).phase, pane(&busy).ticked()), (phase, before));
        assert!(pane(&busy).question.is_none());
    }
}

#[test]
fn the_box_of_a_repository_shows_all_some_or_none() {
    let mut fixture = ready();
    assert_eq!(pane(&fixture).group_check(&repo("alpha")), Check::On);
    fixture.press("down space");
    assert_eq!(pane(&fixture).group_check(&repo("alpha")), Check::Mixed);
    fixture.press("down space");
    assert_eq!(pane(&fixture).group_check(&repo("alpha")), Check::Off);
}

#[test]
fn find_in_the_pane_goes_to_the_filter_of_the_list() {
    for chord in ["/", "cmd+f"] {
        let mut fixture = ready();
        fixture.press(chord);
        assert!(fixture.state.filter_focused());
        fixture.press("enter");
        assert!(fixture.state.has_keys(Area::List));
        assert!(pane(&fixture).question.is_none());
    }
}

#[test]
fn the_mouse_in_the_pane_takes_the_keys_from_the_filter() {
    let mut fixture = ready();
    fixture.press("/");
    let first = cursor(&fixture);
    fixture.send(Message::Pane(PageMessage::Pressed(first)));
    assert_eq!(fixture.state.key_mode(), KeyMode::List);
    assert!(fixture.state.has_keys(Area::Cleanup));
    fixture.press("/");
    fixture.send(ui(Ui::Cleanup(CleanupMessage::Ask)));
    fixture.press("esc");
    assert_eq!(fixture.state.key_mode(), KeyMode::List);
}

#[test]
fn a_page_in_the_pane_skips_no_row_with_a_second_line() {
    let mut fixture = ready();
    let height = 3.0 * size::CHECK_ROW_TWO_LINES;
    let sized = PageMessage::Sized(iced::Size::new(400.0, height));
    fixture.send(Message::Pane(sized));
    let before = pane(&fixture)
        .stops()
        .iter()
        .position(|stop| stop.key == cursor(&fixture));
    fixture.press("pagedown");
    let after = pane(&fixture)
        .stops()
        .iter()
        .position(|stop| stop.key == cursor(&fixture));
    assert_eq!(after.unwrap() - before.unwrap(), 2);
}

#[test]
fn a_notice_goes_with_the_next_click() {
    let mut fixture = ready();
    let first = cursor(&fixture);
    for click in [
        PageMessage::Ticked(first.clone()),
        PageMessage::Folded(first),
    ] {
        fixture.state.notice = Some("not a repository".to_owned());
        fixture.send(Message::Pane(click));
        assert_eq!(fixture.state.notice, None);
    }
}

#[test]
fn a_shortcut_for_the_row_of_the_list_rests_while_the_pane_has_the_keys() {
    let mut fixture = ready();
    assert!(fixture.press("* cmd+alt+f").is_empty());
    assert!(fixture.state.store().is_favourite(&repo("alpha")));
}

#[test]
fn tab_goes_through_list_bar_and_pane() {
    let mut fixture = ready();
    fixture.press("tab");
    assert!(fixture.state.has_keys(Area::List));
    fixture.press("tab");
    assert_eq!(bar(&fixture.state), Some(Split::Cleanup));
    fixture.press("tab");
    assert!(fixture.state.has_keys(Area::Cleanup));
}
