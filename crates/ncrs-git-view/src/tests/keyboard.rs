//! The page with the keyboard alone, key by key as the app hands them over.

use std::path::PathBuf;

use ncrs_git::{BranchInfo, Integration, Log, RefsOverview};

use super::{
    area, changed, commit, filter, log_read, on_commit, on_side, open_file, opened, press, send,
    show_detail,
};
use crate::actions::{
    ChangeSide, Conflict, Dialog, LocalChanges, MenuAction, MenuTarget, MergeInProgress, Question,
    WipFocus,
};
use crate::selection_tests::chain;
use crate::stash_view_tests::load_actions;
use crate::state::{Area, CommitRow, Section, SideRow, SidebarItem, State};
use crate::{Action, Message};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;

fn overview(names: &[&str]) -> RefsOverview {
    let local = names.iter().map(|name| BranchInfo {
        name: (*name).to_owned(),
        is_current: *name == "main",
        ..BranchInfo::default()
    });
    let mut read = opened(&[], 0).overview.unwrap_or_default();
    read.local = local.collect();
    read.remote = vec!["origin/main".to_owned()];
    read
}

fn refs_read(state: &mut State, read: RefsOverview) {
    let (generation, _) = state.loads.refs.begin();
    send(state, Message::RefsLoaded(generation, Box::new(Ok(read))));
}

fn with_branches(names: &[&str]) -> State {
    let mut state = opened(&["aaaaaaa"], 0);
    refs_read(&mut state, overview(names));
    state
}

fn merge() -> MergeInProgress {
    let conflict = |path: &str| Conflict {
        path: path.to_owned(),
        places: 1,
        edited: false,
        resolved: false,
    };
    MergeInProgress {
        kind: Integration::Merge,
        from: "feature".to_owned(),
        into: "main".to_owned(),
        conflicts: vec![conflict("a.txt"), conflict("b.txt")],
        selected: 0,
        preview: Vec::new(),
    }
}

/// The commit under the cursor.
fn chosen(state: &State) -> Option<&str> {
    state.commit_under_cursor().map(|commit| commit.id.as_str())
}

fn menu_cursor(state: &State) -> usize {
    state.commits.menu().expect("a menu is open").cursor()
}

#[test]
fn end_goes_to_the_oldest_commit_and_reads_more_and_home_goes_back() {
    let mut state = opened(&[], 0);
    let (generation, _) = state.loads.log.begin();
    let log = Log {
        commits: ["c1", "c2", "c3", "c4"].map(commit).to_vec(),
        has_more: true,
        lane_count: 1,
        ..Log::default()
    };
    send(
        &mut state,
        Message::LogLoaded(generation, Box::new(Ok(log))),
    );
    let limit = state.limit;
    press(&mut state, "end");
    assert_eq!(chosen(&state), Some("c4"));
    assert!(state.limit > limit, "the next commits are asked for");
    assert!(!state.loads.log.is_current(generation), "a read started");
    press(&mut state, "home");
    assert_eq!(chosen(&state), Some("c1"));
}

#[test]
fn ten_thousand_commits_are_walked_row_by_row_also_after_a_reload_of_the_same_length() {
    let numbered: Vec<String> = (0..10_000).map(|n| format!("c{n:04}")).collect();
    let ids: Vec<&str> = numbered.iter().map(String::as_str).collect();
    let mut state = opened(&ids, 0);
    press(&mut state, "end");
    assert_eq!(chosen(&state), Some("c9999"));
    press(&mut state, "up up");
    assert_eq!(chosen(&state), Some("c9997"));
    press(&mut state, "home down");
    assert_eq!(chosen(&state), Some("c0001"));

    let reversed: Vec<&str> = ids.iter().rev().copied().collect();
    log_read(&mut state, &reversed);
    assert_eq!(
        chosen(&state),
        Some("c0001"),
        "the cursor stays on its commit"
    );
    press(&mut state, "down");
    assert_eq!(chosen(&state), Some("c0000"));
    press(&mut state, "home");
    assert_eq!(chosen(&state), Some("c9999"));

    let mut with_changes = opened(&ids, 1);
    press(&mut with_changes, "home");
    assert!(with_changes.working_row_chosen());
    press(&mut with_changes, "down down");
    assert_eq!(chosen(&with_changes), Some("c0001"));
}

#[test]
fn a_reload_keeps_the_commit_under_the_cursor() {
    let mut state = opened(&["c1", "c2", "c3"], 1);
    press(&mut state, "down down");
    assert_eq!(chosen(&state), Some("c2"));
    log_read(&mut state, &["c0", "c1", "c2", "c3"]);
    assert_eq!(chosen(&state), Some("c2"), "a new commit came on top");
    let clean = opened(&[], 0).overview.expect("refs are loaded");
    refs_read(&mut state, clean);
    assert!(!state.has_working_row());
    assert_eq!(chosen(&state), Some("c2"), "the working copy row went away");
}

#[test]
fn the_filter_gives_the_arrows_and_enter_to_the_list_and_escape_undoes_one_step() {
    let mut state = opened(&["c1", "c2", "c3"], 0);
    show_detail(&mut state, "c1", &["a.txt"]);
    press(&mut state, "/");
    assert_eq!(state.mode(), KeyMode::Field);
    filter(&mut state, "c");
    log_read(&mut state, &["c1", "c2", "c3"]);
    press(&mut state, "down");
    assert_eq!(chosen(&state), Some("c2"));

    press(&mut state, "enter");
    assert_eq!(state.mode(), KeyMode::List);
    assert_eq!(area(&state), Area::Commits, "Enter opens nothing");
    assert!(state.diff.is_none());

    let (generation, _) = state.loads.log.begin();
    assert_eq!(press(&mut state, "esc"), []);
    assert_eq!(state.commits.filter(), "");
    assert!(
        !state.loads.log.is_current(generation),
        "everything is read again"
    );
    assert_eq!(press(&mut state, "esc"), [Action::Close]);
}

#[test]
fn the_find_key_reaches_the_filter_from_the_left_list() {
    let mut state = with_branches(&["main"]);
    on_side(&mut state, SidebarItem::Local(0));
    press(&mut state, "cmd+f");
    assert_eq!(state.mode(), KeyMode::Field);
    assert_eq!(area(&state), Area::Commits);
}

#[test]
fn a_menu_stays_on_its_branch_when_another_one_goes() {
    let mut state = with_branches(&["main", "a", "b"]);
    on_side(&mut state, SidebarItem::Local(2));
    press(&mut state, "menu");
    let of_b = Some(MenuTarget::LocalBranch("b".to_owned()));
    assert_eq!(state.actions.menu, of_b);
    refs_read(&mut state, overview(&["main", "b"]));
    assert_eq!(state.actions.menu, of_b);
    // The last entry deletes.
    press(&mut state, "up enter");
    assert_eq!(
        state.actions.dialog,
        Some(Dialog::ask(Question::DeleteBranch {
            name: "b".to_owned()
        }))
    );
}

#[test]
fn a_menu_shuts_when_its_branch_is_gone() {
    let mut state = with_branches(&["main", "a", "b"]);
    on_side(&mut state, SidebarItem::Local(2));
    press(&mut state, "menu");
    refs_read(&mut state, overview(&["main", "a"]));
    assert_eq!(state.actions.menu, None);
    assert_eq!(state.mode(), KeyMode::List);
}

/// The menu key opens and shuts the menu of the row, and its entries go round.
fn walk_the_menu(state: &mut State, kind: &str) {
    press(state, "menu");
    let first = menu_cursor(state);
    assert!(state.actions.menu.is_some(), "{kind}");
    press(state, "up");
    let last = menu_cursor(state);
    let enabled =
        |entry: &&ncrs_ui_kit::page::list_page::MenuItem<Message>| entry.message.is_some();
    let groups = state.commits.menu().expect("still open").groups();
    let entries = groups.iter().flatten().filter(enabled).count();
    assert_eq!(last > first, entries > 1, "{kind}");
    press(state, "down");
    assert_eq!(menu_cursor(state), first, "{kind}");
    press(state, "menu");
    assert_eq!(state.actions.menu, None, "{kind}");
    assert_eq!(state.mode(), KeyMode::List, "{kind}");
}

#[test]
fn the_menu_key_works_the_same_in_every_list() {
    let mut state = with_branches(&["main", "a"]);
    state.actions.stash_ids = vec!["s1".to_owned()];
    state.actions.stashes = vec![crate::actions::StashEntry {
        message: "work".to_owned(),
        origin: "main".to_owned(),
    }];
    for head in [
        SideRow::Section(Section::Remotes),
        SideRow::Remote("origin".to_owned()),
    ] {
        state.set_head_open(head, true);
    }
    for (item, kind) in [
        (SidebarItem::Local(1), "branch"),
        (SidebarItem::Remote(0), "remote branch"),
        (SidebarItem::Worktree(1), "worktree"),
        (SidebarItem::Stash(0), "stash"),
    ] {
        on_side(&mut state, item);
        walk_the_menu(&mut state, kind);
    }
    on_commit(&mut state, 0);
    walk_the_menu(&mut state, "commit");
    show_detail(&mut state, "aaaaaaa", &["a.txt"]);
    state.focus.go_to(Area::Files);
    walk_the_menu(&mut state, "file");
    state.actions.merge = Some(merge());
    walk_the_menu(&mut state, "conflict");
}

#[test]
fn the_menu_keeps_the_range_it_was_opened_in() {
    let mut state = chain();
    press(&mut state, "shift+down shift+down");
    let range = crate::range_select::subject(&state);
    assert!(range.is_some());
    press(&mut state, "menu");
    assert_eq!(state.mode(), KeyMode::Menu);
    assert_eq!(crate::range_select::subject(&state), range);
}

#[test]
fn space_on_the_head_and_cmd_a_mark_every_branch_and_the_checked_out_one_is_never_deleted() {
    for (item, chord) in [
        (SidebarItem::Header(Section::Local), "space"),
        (SidebarItem::Local(1), "cmd+a"),
    ] {
        let mut state = with_branches(&["main", "a", "b"]);
        on_side(&mut state, item);
        press(&mut state, chord);
        let branches = crate::branch_marks::all_stops(&state);
        let marked = state.sidebar.list().ticked(&branches).count();
        assert_eq!(marked, 3, "{chord}");
        send(&mut state, Message::MenuPressed(MenuAction::Delete));
        assert_eq!(
            state.actions.dialog,
            Some(Dialog::ask(Question::DeleteBranches {
                names: vec!["a".to_owned(), "b".to_owned()],
                skipped: vec!["main".to_owned()],
            })),
            "{chord}"
        );
    }
}

#[test]
fn a_fold_is_reported_once() {
    let mut state = with_branches(&["main"]);
    on_side(&mut state, SidebarItem::Header(Section::Local));
    let asked = press(&mut state, "left");
    assert_eq!(
        asked,
        [Action::FoldsChanged {
            root: PathBuf::from("/repo"),
            folded: state.folded_keys(),
        }]
    );
    assert_eq!(press(&mut state, "left"), [], "it is shut already");
}

#[test]
fn in_a_merge_the_arrows_choose_the_conflict_and_its_text_is_read() {
    for at in [Area::Commits, Area::Files] {
        let mut state = opened(&["c1"], 0);
        state.actions.merge = Some(merge());
        state.focus.go_to(at);
        let (generation, _) = state.loads.actions.begin();
        press(&mut state, "down");
        let selected = state.actions.merge.as_ref().map(|merge| merge.selected);
        assert_eq!(selected, Some(1), "{at:?}");
        assert!(!state.loads.actions.is_current(generation), "{at:?}");
    }
}

#[test]
fn the_keys_stay_at_the_right_when_it_turns_from_files_into_changes_and_back() {
    let mut state = opened(&["c1"], 1);
    state.actions.local = Some(LocalChanges {
        unstaged: vec![changed("a.txt")],
        ..LocalChanges::default()
    });
    on_commit(&mut state, 1);
    state.focus.go_to(Area::Files);
    assert_eq!(area(&state), Area::Files);

    // The commit goes, so the working copy is what is left to choose.
    log_read(&mut state, &[]);
    assert_eq!(state.commits.list().key(), Some(&CommitRow::Working));
    assert_eq!(area(&state), Area::Wip(WipFocus::Unstaged));

    // The next read finds no change any more.
    load_actions(&mut state, &[]);
    assert_eq!(area(&state), Area::Files);
}

fn local_changes() -> LocalChanges {
    LocalChanges {
        unstaged: vec![changed("x.txt"), changed("y.txt"), changed("z.txt")],
        selected: Some((ChangeSide::Unstaged, 0)),
        ..LocalChanges::default()
    }
}

#[test]
fn in_a_merge_with_local_changes_the_keys_stay_on_the_conflicts() {
    let mut state = opened(&["c1"], 1);
    state.actions.local = Some(local_changes());
    let mut merging = merge();
    merging.conflicts.push(Conflict {
        path: "c.txt".to_owned(),
        places: 1,
        edited: false,
        resolved: false,
    });
    state.actions.merge = Some(merging);
    on_commit(&mut state, 0);
    state.focus.go_to(Area::Files);
    press(&mut state, "down down");
    let selected = state.actions.merge.as_ref().map(|merge| merge.selected);
    assert_eq!(selected, Some(2));
    assert_eq!(area(&state), Area::Files);
    press(&mut state, "left right");
    assert_eq!(area(&state), Area::Files, "the way back leads there too");

    send(&mut state, Message::NextFile);
    send(&mut state, Message::FocusCommitTitle);
    assert_eq!(area(&state), Area::Files, "the changes are not on the page");
    let chosen = state
        .actions
        .local
        .as_ref()
        .and_then(|local| local.selected);
    assert_eq!(chosen, Some((ChangeSide::Unstaged, 0)));
}

#[test]
fn space_in_a_merge_marks_no_commit_behind_the_conflict() {
    let mut state = opened(&["c1", "c2"], 0);
    on_commit(&mut state, 1);
    state.actions.merge = Some(merge());
    press(&mut state, "space");
    assert_eq!(state.marked_commit, None);
}

#[test]
fn a_press_beside_the_filter_field_takes_the_keys_from_it() {
    let mut state = with_branches(&["main", "a", "b"]);
    let main = state.side_row(SidebarItem::Local(0)).expect("it is listed");
    press(&mut state, "/");
    filter(&mut state, "c");
    let commit = chosen(&state).map(str::to_owned);
    send(&mut state, Message::Sidebar(PageMessage::Pressed(main)));
    assert_eq!(state.mode(), KeyMode::List);
    press(&mut state, "down");
    let below = SideRow::Local("a".to_owned());
    assert_eq!(state.sidebar.list().key(), Some(&below));
    assert_eq!(chosen(&state).map(str::to_owned), commit);
    assert_eq!(state.commits.filter(), "c", "the filter stays");
}

#[test]
fn an_answer_in_the_background_leaves_the_filter_field_its_keys() {
    let mut state = with_branches(&["main"]);
    press(&mut state, "/");
    log_read(&mut state, &["aaaaaaa", "bbbbbbb"]);
    refs_read(&mut state, overview(&["main", "a"]));
    load_actions(&mut state, &[]);
    assert_eq!(state.mode(), KeyMode::Field);
}

#[test]
fn typing_in_the_filter_brings_the_keys_to_the_commits() {
    let mut state = with_branches(&["main"]);
    on_side(&mut state, SidebarItem::Local(0));
    filter(&mut state, "a");
    assert_eq!(area(&state), Area::Commits);
}

#[test]
fn an_arrow_from_the_filter_field_ends_the_range() {
    let mut state = chain();
    press(&mut state, "shift+down / down");
    assert_eq!(state.commit_anchor, None);
    assert_eq!(chosen(&state), Some("c3"));
}

#[test]
fn an_arrow_from_the_filter_field_moves_no_commit_behind_a_diff() {
    let mut state = opened(&["c1", "c2"], 0);
    show_detail(&mut state, "c1", &["a.txt"]);
    open_file(&mut state, "a.txt");
    press(&mut state, "/ down");
    assert_eq!(chosen(&state), Some("c1"));
    assert!(state.diff.is_some());
    assert_eq!(state.mode(), KeyMode::List);
}

#[test]
fn a_new_read_of_the_files_keeps_the_cursor_on_the_file_of_the_diff() {
    let mut state = opened(&["c1"], 0);
    let files = ["a.txt", "b.txt", "c.txt"];
    show_detail(&mut state, "c1", &files);
    open_file(&mut state, "b.txt");
    show_detail(&mut state, "c1", &files);
    assert_eq!(state.file_place(), 1);
    state.focus.go_to(Area::Files);
    press(&mut state, "down");
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(2));
}
