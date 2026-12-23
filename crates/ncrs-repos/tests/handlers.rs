//! The list: groups, filter, marks, favourites, unreachable repos, learning.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{done, fixture, found_here, read, repo, shown, summary, ui, ROOT};
use ncrs_repos::{
    open, update, Action, AtCursor, Done, GroupKey, Message, Origin, Reading, ScanResult, Store,
    Ui, REFRESH_EVERY,
};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;
use std::path::PathBuf;

const NAMES: [&str; 5] = ["alpha", "bravo", "charlie", "delta", "echo"];

fn names_in(state: &ncrs_repos::State) -> Vec<String> {
    shown(state)
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn favourites_stand_first_and_the_rest_under_their_source() {
    let fixture = fixture(&NAMES, 2);
    let groups = fixture.state.groups();
    let keys: Vec<&GroupKey> = groups.iter().map(|group| &group.key).collect();
    assert_eq!(
        keys,
        [
            &GroupKey::Favourites,
            &GroupKey::FoundIn(PathBuf::from(ROOT))
        ]
    );
    assert_eq!(groups[0].count, 2);
    assert_eq!(groups[1].count, 3);
}

#[test]
fn the_filter_narrows_the_list_by_name() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.page(PageMessage::Typed("rav".to_owned()));
    assert_eq!(names_in(&fixture.state), ["bravo"]);
}

#[test]
fn the_cursor_is_scrolled_to_when_escape_brings_the_whole_list_back() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.page(PageMessage::Typed("ech".to_owned()));
    fixture.press("enter");
    fixture.click("echo");
    let escape = Message::Page(PageMessage::Key(PageKey::Escape));
    let tab = &mut *fixture;
    let (task, asked) = update(&mut tab.state, escape, &tab.ctx);
    assert_eq!((tab.state.filter(), asked.len()), ("", 0));
    assert_eq!(task.units(), 1);
}

#[test]
fn the_folder_of_a_worktree_is_no_repository_of_its_own_and_leaves_with_it() {
    let mut fixture = fixture(&NAMES, 0);
    let mut linked = summary(0, 0, 4);
    linked.main_worktree = Some(repo("alpha"));
    fixture.reading("bravo", read(linked));
    assert_eq!(fixture.state.counts(), (4, 0, 0));
    fixture.reading("bravo", Reading::Gone);
    assert_eq!(fixture.state.counts().0, 5);
    fixture.send(done(Done::WorktreeRemoved(repo("bravo"))));
    assert_eq!(fixture.state.counts().0, 4);
    let file = fixture.ctx.file.clone().unwrap();
    assert!(!Store::read(&file).unwrap().contains(&repo("bravo")));
}

#[test]
fn a_worktree_below_its_repository_is_no_target_and_no_favourite() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.press("cmd+a");
    fixture.send(ui(Ui::FavouriteClicked(repo("bravo"))));
    let mut linked = summary(0, 0, 0);
    linked.main_worktree = Some(repo("alpha"));
    fixture.reading("bravo", read(linked));
    assert!(!fixture.state.marked_repos().contains(&repo("bravo")));
    fixture.page(PageMessage::AllTicked);
    assert!(fixture.state.marked_repos().is_empty());
    assert_ne!(fixture.state.targets().1, [repo("bravo")]);
}

#[test]
fn the_box_of_the_list_takes_the_folded_groups_along() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.page(PageMessage::Folded(found_here()));
    fixture.page(PageMessage::AllTicked);
    assert_eq!(fixture.state.marked_repos().len(), NAMES.len());
    fixture.page(PageMessage::AllTicked);
    assert!(fixture.state.marked_repos().is_empty());
}

#[test]
fn the_word_about_a_wrong_folder_goes_with_the_next_press() {
    let mut fixture = fixture(&NAMES, 0);
    let folder = fixture.dir.path().to_path_buf();
    fixture.send(ui(Ui::RepoPicked(folder)));
    assert!(fixture.state.failure().is_some());
    fixture.press("down");
    assert_eq!(fixture.state.failure(), None);
}

#[test]
fn only_repos_that_need_an_action_stay_when_asked() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.reading("charlie", read(summary(3, 0, 0)));
    fixture.send(ui(Ui::OnlyNeedingActionToggled));
    assert_eq!(names_in(&fixture.state), ["charlie"]);
}

#[test]
fn mark_moves_with_the_cursor_and_mark_all_takes_every_repo() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.press("space");
    assert_eq!(fixture.state.marked_repos(), [repo("alpha")]);
    fixture.press("down");
    fixture.press("space");
    assert_eq!(fixture.state.marked_repos().len(), 2);
    fixture.press("cmd+a");
    assert_eq!(fixture.state.marked_repos().len(), NAMES.len());
    fixture.page(PageMessage::AllTicked);
    assert!(fixture.state.marked_repos().is_empty());
}

#[test]
fn shift_down_extends_the_marks_over_the_rows_passed() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.press("shift+down");
    fixture.press("shift+down");
    assert!(fixture.state.marked_repos().len() >= 2);
}

#[test]
fn a_worktree_row_is_never_marked() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.tick("alpha-feature");
    assert!(!fixture.state.is_marked(&repo("alpha-feature")));
    assert!(fixture.state.marked_repos().is_empty());
}

#[test]
fn the_star_key_toggles_the_favourite_and_writes_it_down() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.send(ui(Ui::AtCursor(AtCursor::Favourite)));
    let file = fixture.ctx.file.clone().unwrap();
    assert!(Store::read(&file).unwrap().is_favourite(&repo("alpha")));
    fixture.send(ui(Ui::AtCursor(AtCursor::Favourite)));
    assert!(!Store::read(&file).unwrap().is_favourite(&repo("alpha")));
}

#[test]
fn a_folder_that_is_gone_moves_to_its_own_group_and_can_be_removed() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.reading("bravo", Reading::Gone);
    let groups = fixture.state.groups();
    assert!(groups
        .iter()
        .any(|group| group.key == GroupKey::Unreachable));
    fixture.send(ui(Ui::RowRemoved(repo("bravo"))));
    assert!(!fixture.state.store().contains(&repo("bravo")));
    let file = fixture.ctx.file.clone().unwrap();
    assert!(!Store::read(&file).unwrap().contains(&repo("bravo")));
}

#[test]
fn the_remove_key_only_removes_a_repo_that_is_unreachable() {
    let mut fixture = fixture(&["alpha"], 0);
    fixture.send(ui(Ui::AtCursor(AtCursor::Remove)));
    assert!(fixture.state.store().contains(&repo("alpha")));
    fixture.reading("alpha", Reading::Gone);
    fixture.send(ui(Ui::AtCursor(AtCursor::Remove)));
    assert!(!fixture.state.store().contains(&repo("alpha")));
}

#[test]
fn a_repo_opened_in_a_panel_is_learned_when_the_setting_is_on() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.send(done(Done::Learn(repo("zulu"))));
    let entry = fixture.state.store().entry(&repo("zulu")).unwrap().clone();
    assert_eq!(entry.origin, Origin::Learned);
    fixture.ctx.settings.learn_from_panel = false;
    fixture.send(done(Done::Learn(repo("yankee"))));
    assert!(!fixture.state.store().contains(&repo("yankee")));
}

#[test]
fn a_known_repo_is_not_learned_twice() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.send(done(Done::Learn(repo("alpha"))));
    assert_eq!(fixture.state.store().repos.len(), NAMES.len());
}

#[test]
fn enter_opens_the_repo_under_the_cursor_in_a_git_tab() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.press("down");
    assert_eq!(fixture.press("enter"), [Action::OpenGitTab(repo("bravo"))]);
}

#[test]
fn an_unreachable_repo_does_not_open() {
    let mut fixture = fixture(&["alpha"], 0);
    fixture.reading("alpha", Reading::Gone);
    assert!(fixture.press("enter").is_empty());
}

#[test]
fn open_in_tabs_takes_the_marked_repos() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.tick("bravo");
    fixture.tick("delta");
    assert_eq!(
        fixture.send(ui(Ui::OpenInTabs)),
        [Action::OpenGitTabs(vec![repo("bravo"), repo("delta")])]
    );
}

#[test]
fn a_folded_group_hides_its_rows_and_keeps_its_count() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.page(PageMessage::Folded(found_here()));
    let group = fixture.state.groups().remove(0);
    assert_eq!(group.count, NAMES.len());
    assert!(group.rows.is_empty());
}

#[test]
fn a_list_that_cannot_be_read_is_named_once_and_stays_as_it_is() {
    let mut fixture = fixture(&["alpha"], 0);
    let file = fixture.ctx.file.clone().unwrap();
    let text = "version = 99\n";
    std::fs::write(&file, text).unwrap();
    let (state, _task) = open(&fixture.ctx);
    fixture.state = state;
    assert!(fixture.state.failure().is_some());

    fixture.state.failure = None;
    fixture.send(done(Done::Learn(repo("zulu"))));
    assert!(fixture.state.store().contains(&repo("zulu")));
    assert_eq!(fixture.state.failure(), None);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn showing_the_tab_reads_again_only_what_is_old() {
    let mut fixture = fixture(&["alpha"], 0);
    let opened = fixture.state.refreshed_at;
    assert_eq!(opened, Some(fixture.ctx.now));
    fixture.ctx.now += REFRESH_EVERY / 2;
    fixture.send(done(Done::Shown));
    assert_eq!(fixture.state.refreshed_at, opened);
    fixture.ctx.now += REFRESH_EVERY / 2;
    fixture.send(done(Done::Shown));
    assert_eq!(fixture.state.refreshed_at, Some(fixture.ctx.now));
}

#[test]
fn enter_in_the_filter_goes_to_the_list_and_opens_nothing() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.page(PageMessage::Typed("rav".to_owned()));
    assert!(fixture.state.filter_focused());
    assert!(fixture.press("enter").is_empty());
    assert!(!fixture.state.filter_focused());
    assert_eq!(fixture.press("enter"), [Action::OpenGitTab(repo("bravo"))]);

    fixture.press("/");
    assert!(fixture.page(PageMessage::Submitted).is_empty());
    assert!(!fixture.state.filter_focused());
}

#[test]
fn a_click_on_a_row_takes_the_keys_from_the_filter() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.press("/");
    fixture.click("charlie");
    assert!(!fixture.state.takes_text());
    assert_eq!(
        fixture.press("enter"),
        [Action::OpenGitTab(repo("charlie"))]
    );
}

#[test]
fn a_search_asked_for_while_one_runs_starts_after_it() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.ctx.settings.sources = vec![fixture.dir.path().to_path_buf()];
    fixture.send(ui(Ui::ScanNow));
    assert!(fixture.state.is_scanning());
    fixture.send(done(Done::Rescan));
    let stopped = ScanResult {
        stopped: true,
        ..ScanResult::default()
    };
    fixture.send(done(Done::Scanned(Box::new(stopped))));
    assert!(fixture.state.is_scanning());
    fixture.send(done(Done::Scanned(Box::default())));
    assert!(!fixture.state.is_scanning());
}

#[test]
fn a_search_of_the_button_stops_for_good_when_pressed_again() {
    let mut fixture = fixture(&NAMES, 0);
    fixture.ctx.settings.sources = vec![fixture.dir.path().to_path_buf()];
    fixture.send(done(Done::Rescan));
    fixture.send(done(Done::Rescan));
    fixture.send(ui(Ui::ScanNow));
    fixture.send(done(Done::Scanned(Box::default())));
    assert!(!fixture.state.is_scanning());
}
