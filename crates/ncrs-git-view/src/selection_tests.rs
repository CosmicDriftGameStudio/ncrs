//! The arrows in the file list under an open diff, the chosen commit that stays
//! in view, the range of commits and the marked branches.

use iced::keyboard::Modifiers;
use ncrs_git::{
    BranchInfo, DeletedBranches, RecreatedBranch, UndoAction, UndoRecord, UndoSummary, EMPTY_TREE,
};
use ncrs_i18n::Language;

use crate::actions::{Dialog, MenuAction, MenuTarget, Notice, Operation, Question};
use crate::file_views::BlameState;
use crate::job::{Done, Finished, Job};
use crate::state::{Area, CommitRow, SideRow, SidebarItem, State, Subject};
use crate::tests::{
    changed, filter, log_read, on_commit, on_side, opened, press, send, show_detail,
};
use crate::{update, Ctx, Message};
use ncrs_ui_kit::page::list_page::PageMessage;

fn send_with_shift(state: &mut State, message: Message) {
    let ctx = Ctx {
        modifiers: Modifiers::SHIFT,
        ..Ctx::new(Language::English)
    };
    let _ = update(state, message, &ctx);
}

/// The generation of the detail read that is running.
fn detail_generation(state: &State) -> u64 {
    (0..100)
        .find(|generation| state.loads.detail.is_current(*generation))
        .expect("a detail read is running")
}

fn with_diff_open() -> State {
    let mut state = opened(&["c1", "c2"], 0);
    show_detail(&mut state, "c1", &["a.txt", "b.txt", "c.txt"]);
    state.focus.go_to(Area::Files);
    press(&mut state, "enter");
    state
}

#[test]
fn arrows_in_the_file_list_move_the_cursor_and_the_diff_follows() {
    let mut state = with_diff_open();
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));

    press(&mut state, "down");
    assert_eq!(state.file_place(), 1);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
    assert!(state
        .diff
        .as_ref()
        .is_some_and(|shown| shown.diff.is_none()));

    press(&mut state, "up up");
    assert_eq!(state.file_place(), 0);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));
}

#[test]
fn arrows_in_the_commit_list_scroll_the_diff_and_leave_the_files_alone() {
    let mut state = with_diff_open();
    state.focus.go_to(Area::Commits);
    press(&mut state, "down");
    assert_eq!(state.file_place(), 0);
    assert_eq!(state.commit_place(), 0);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));
}

#[test]
fn arrows_step_through_the_list_of_a_comparison_that_has_its_own() {
    let mut state = opened(&["c1", "c2"], 0);
    show_detail(&mut state, "c1", &["a.txt"]);
    state.focus.go_to(Area::Files);
    let (generation, _) = state.loads.diff.begin();
    let subject = Subject::Compare {
        from: "c2".to_owned(),
        to: None,
    };
    send(
        &mut state,
        Message::CompareLoaded(
            generation,
            subject,
            Box::new(Ok(vec![changed("x.txt"), changed("y.txt")])),
        ),
    );
    assert!(state.diff_has_own_list());
    press(&mut state, "down");
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
    press(&mut state, "down");
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
}

#[test]
fn closing_the_diff_leaves_the_commit_cursor_where_it_was() {
    let mut state = opened(&["c1", "c2", "c3"], 0);
    on_commit(&mut state, 2);
    show_detail(&mut state, "c3", &["a.txt"]);
    state.focus.go_to(Area::Files);
    press(&mut state, "enter");
    assert!(state.diff.is_some());
    press(&mut state, "esc");
    assert!(state.diff.is_none());
    assert_eq!(state.commit_place(), 2);
}

/// Commits c1 (newest) to c4 (root), each the child of the next.
pub fn chain() -> State {
    let mut state = opened(&["c1", "c2", "c3", "c4"], 0);
    if let Some(log) = state.log.as_mut() {
        for (index, commit) in log.commits.iter_mut().enumerate() {
            commit.parents = (index + 1 < 4)
                .then(|| format!("c{}", index + 2))
                .into_iter()
                .collect();
        }
    }
    on_commit(&mut state, 0);
    state
}

#[test]
fn shift_down_twice_sums_the_three_commits() {
    let mut state = chain();
    press(&mut state, "shift+down shift+down");
    assert_eq!(state.commit_place(), 2);
    let expected = Subject::Compare {
        from: "c4".to_owned(),
        to: Some("c1".to_owned()),
    };
    assert_eq!(crate::range_select::subject(&state), Some(expected.clone()));
    assert!(state.detail.is_none(), "the sum is read first");

    let generation = detail_generation(&state);
    send(
        &mut state,
        Message::RangeLoaded(
            generation,
            expected.clone(),
            Box::new(Ok(vec![changed("a.txt"), changed("b.txt")])),
        ),
    );
    let detail = state.detail.as_ref().expect("the sum is shown");
    assert_eq!(detail.subject, expected);
    assert!(detail.info.is_none());
    assert_eq!(detail.files.len(), 2);

    press(&mut state, "enter enter");
    assert_eq!(
        state.diff.as_ref().map(|shown| shown.subject.clone()),
        Some(expected),
        "Enter on a file opens the diff of the sum"
    );
}

#[test]
fn a_range_down_to_the_root_commit_starts_at_the_empty_tree() {
    let mut state = chain();
    state.commit_anchor = state.row_at(0);
    on_commit(&mut state, 3);
    assert_eq!(
        crate::range_select::subject(&state),
        Some(Subject::Compare {
            from: EMPTY_TREE.to_owned(),
            to: Some("c1".to_owned()),
        })
    );
}

#[test]
fn a_plain_arrow_or_escape_ends_the_range_and_a_shift_click_extends_it() {
    let mut state = chain();
    press(&mut state, "shift+down");
    assert!(crate::range_select::is_active(&state));
    press(&mut state, "down");
    assert!(!crate::range_select::is_active(&state));
    assert_eq!(state.commit_place(), 2);

    on_commit(&mut state, 0);
    let third = CommitRow::Commit("c3".to_owned());
    send_with_shift(&mut state, Message::Commits(PageMessage::Pressed(third)));
    assert_eq!(crate::range_select::rows(&state), Some(0..=2));

    press(&mut state, "esc");
    assert!(!crate::range_select::is_active(&state));
    assert!(state.is_open(), "the first Esc only ends the range");
}

#[test]
fn a_range_with_the_working_copy_sums_up_to_the_working_copy() {
    let mut state = opened(&["c1", "c2", "c3"], 1);
    on_commit(&mut state, 0);
    if let Some(log) = state.log.as_mut() {
        log.commits[0].parents = vec!["c2".to_owned()];
        log.commits[1].parents = vec!["c3".to_owned()];
        log.head = Some("c1".to_owned());
    }
    press(&mut state, "shift+down shift+down");
    assert_eq!(
        crate::range_select::subject(&state),
        Some(Subject::Compare {
            from: "c3".to_owned(),
            to: None,
        })
    );
    let ends = crate::range_select::ends(&state).expect("a range");
    assert_eq!((ends.commits, ends.with_working), (2, true));
}

fn with_branches(names: &[&str]) -> State {
    let mut state = opened(&["c1"], 0);
    if let Some(overview) = state.overview.as_mut() {
        overview.local = names
            .iter()
            .map(|name| BranchInfo {
                name: (*name).to_owned(),
                is_current: *name == "main",
                ..BranchInfo::default()
            })
            .collect();
    }
    state
}

fn mark(state: &mut State, index: usize) {
    on_side(state, SidebarItem::Local(index));
    press(state, "space");
}

fn tips_record() -> UndoRecord {
    let branch = |name: &str| RecreatedBranch {
        name: name.to_owned(),
        sha: format!("{name}-tip"),
        upstream: None,
    };
    UndoRecord {
        summary: UndoSummary::DeleteBranches { count: 2 },
        description: String::new(),
        action: UndoAction::RecreateBranches(vec![branch("a"), branch("b")]),
    }
}

#[test]
fn marked_branches_are_asked_for_together_and_the_checked_out_one_is_named_as_skipped() {
    let mut state = with_branches(&["main", "a", "b"]);
    for index in 0..3 {
        mark(&mut state, index);
    }
    let branches = crate::branch_marks::all_stops(&state);
    assert_eq!(state.sidebar.list().ticked(&branches).count(), 3);
    send(&mut state, Message::MenuPressed(MenuAction::Delete));
    assert_eq!(
        state.actions.dialog,
        Some(Dialog::ask(Question::DeleteBranches {
            names: vec!["a".to_owned(), "b".to_owned()],
            skipped: vec!["main".to_owned()],
        }))
    );
}

#[test]
fn unmerged_branches_come_back_as_one_notice_and_the_undo_keeps_every_tip() {
    let mut state = with_branches(&["main", "a", "b", "c"]);
    for index in 1..4 {
        mark(&mut state, index);
    }
    send(&mut state, Message::MenuPressed(MenuAction::Delete));
    send(&mut state, Message::ConfirmDialog);
    assert_eq!(state.actions.busy, Some(Operation::Branch));

    let record = tips_record();
    send(
        &mut state,
        Message::JobDone(Box::new(Finished {
            root: std::path::PathBuf::from("/repo"),
            job: Job::DeleteBranches {
                names: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
                force: false,
                earlier: None,
            },
            result: Ok(Done::BranchesDeleted(DeletedBranches {
                undo: Some(record.clone()),
                unmerged: vec!["c".to_owned()],
                failure: None,
            })),
        })),
    );
    assert_eq!(state.actions.undo, Some(record.clone()));
    assert!(!crate::branch_marks::any(&state));
    assert_eq!(
        state.actions.notice,
        Some(Notice::BranchesNotMerged {
            branches: vec!["c".to_owned()],
            earlier: Some(record),
            failure: None,
        })
    );

    send(&mut state, Message::DeleteBranchAnyway);
    assert_eq!(state.actions.busy, Some(Operation::Branch));
}

#[test]
fn a_failure_beside_unmerged_branches_keeps_the_offer_to_delete_them_anyway() {
    let mut state = with_branches(&["main", "a", "b", "c"]);
    for index in 1..4 {
        mark(&mut state, index);
    }
    send(&mut state, Message::MenuPressed(MenuAction::Delete));
    send(&mut state, Message::ConfirmDialog);

    let broken = ncrs_git::ActionError::Other {
        git_output: "cannot lock ref".to_owned(),
    };
    let failure_text = broken.to_string();
    send(
        &mut state,
        Message::JobDone(Box::new(Finished {
            root: std::path::PathBuf::from("/repo"),
            job: Job::DeleteBranches {
                names: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
                force: false,
                earlier: None,
            },
            result: Ok(Done::BranchesDeleted(DeletedBranches {
                undo: None,
                unmerged: vec!["c".to_owned()],
                failure: Some(broken),
            })),
        })),
    );
    assert_eq!(
        state.actions.notice,
        Some(Notice::BranchesNotMerged {
            branches: vec!["c".to_owned()],
            earlier: None,
            failure: Some(failure_text),
        })
    );
}

#[test]
fn without_marks_the_delete_asks_about_the_one_branch() {
    let mut state = with_branches(&["main", "a"]);
    on_side(&mut state, SidebarItem::Local(1));
    send(&mut state, Message::MenuPressed(MenuAction::Delete));
    assert_eq!(
        state.actions.dialog,
        Some(Dialog::ask(Question::DeleteBranch {
            name: "a".to_owned()
        }))
    );
}

#[test]
fn a_filter_or_rows_off_one_line_of_history_keep_the_single_commit() {
    let mut state = chain();
    filter(&mut state, "fix");
    press(&mut state, "enter shift+down shift+down");
    assert!(crate::range_select::is_blocked(&state));
    assert_eq!(crate::range_select::subject(&state), None);
    assert_eq!(
        state.detail.as_ref().map(|detail| detail.subject.clone()),
        None,
        "the detail is the one of the commit under the cursor"
    );

    let mut other = chain();
    if let Some(log) = other.log.as_mut() {
        // c2 is on another branch: c1 does not descend from it.
        log.commits[0].parents = vec!["c9".to_owned()];
    }
    press(&mut other, "shift+down");
    assert!(crate::range_select::is_blocked(&other));
    assert_eq!(crate::range_select::subject(&other), None);
    assert!(!crate::range_select::is_active(&other));
}

#[test]
fn the_working_copy_joins_a_range_only_on_top_of_head() {
    let mut state = opened(&["c1", "c2"], 1);
    state.focus.go_to(Area::Commits);
    if let Some(log) = state.log.as_mut() {
        log.commits[0].parents = vec!["c2".to_owned()];
        log.head = Some("c2".to_owned());
    }
    press(&mut state, "shift+down");
    assert!(
        crate::range_select::is_blocked(&state),
        "c1 is not what the local changes sit on"
    );
}

#[test]
fn the_pictures_of_a_binary_change_reach_the_local_changes() {
    use crate::actions::LocalChanges;
    use crate::image_preview::ImagePreview;
    use crate::snapshot::Snapshot;

    let preview = ImagePreview {
        source: 1,
        before: None,
        after: Some(iced::widget::image::Handle::from_rgba(
            1,
            1,
            vec![0, 0, 0, 255],
        )),
    };
    let snapshot = Snapshot {
        changes: ncrs_git::ChangeLists::default(),
        selected: None,
        diff: None,
        preview: Some(preview.clone()),
        stashes: Vec::new(),
        integration: None,
    };
    let mut local = LocalChanges::default();
    local.take(&snapshot);
    assert_eq!(local.preview, Some(preview.clone()));

    let decoded_again = ImagePreview {
        after: Some(iced::widget::image::Handle::from_rgba(
            1,
            1,
            vec![0, 0, 0, 255],
        )),
        ..preview.clone()
    };
    let reread = Snapshot {
        preview: Some(decoded_again.clone()),
        ..snapshot.clone()
    };
    local.take(&reread);
    assert_eq!(
        local.preview,
        Some(preview),
        "the same picture keeps its handle through a refresh"
    );

    let changed_file = Snapshot {
        preview: Some(ImagePreview {
            source: 2,
            ..decoded_again.clone()
        }),
        ..snapshot
    };
    local.take(&changed_file);
    assert_eq!(local.preview.map(|shown| shown.source), Some(2));
}

fn right_click_on_file(state: &mut State, path: &str) {
    send(state, Message::Files(PageMessage::MenuAt(path.to_owned())));
}

fn menu_of_b_in_c1() -> MenuTarget {
    MenuTarget::File {
        path: "b.txt".to_owned(),
        at: Some("c1".to_owned()),
    }
}

#[test]
fn a_right_click_beside_an_open_diff_gets_the_menu_of_the_clicked_file() {
    let mut state = with_diff_open();
    right_click_on_file(&mut state, "b.txt");
    assert!(state.commits.menu().is_some());
    assert_eq!(state.actions.menu, Some(menu_of_b_in_c1()));
}

#[test]
fn a_right_click_beside_an_open_blame_gets_the_menu_of_the_clicked_file() {
    let mut state = with_diff_open();
    state.diff = None;
    state.blame = Some(BlameState {
        path: "a.txt".to_owned(),
        at: None,
        blame: None,
        cursor: 0,
        scroll: 0.0,
    });
    right_click_on_file(&mut state, "b.txt");
    assert!(state.commits.menu().is_some());
    assert_eq!(state.actions.menu, Some(menu_of_b_in_c1()));
}

#[test]
fn the_branch_keys_leave_a_row_alone_whose_cursor_is_not_shown() {
    let mut state = with_branches(&["main", "a"]);
    on_side(&mut state, SidebarItem::Local(1));
    state.focus.go_to(Area::Commits);
    press(&mut state, "cmd+shift+x");
    press(&mut state, "cmd+backspace");
    assert_eq!(state.actions.busy, None);
    assert_eq!(state.actions.dialog, None);
}

#[test]
fn the_branch_keys_take_the_row_drawn_as_the_cursor_before_it_ever_moved() {
    let mut state = with_branches(&["a", "main"]);
    state.focus.go_to(Area::Sidebar);
    let stops = state.sidebar_stops();
    let drawn = state.sidebar.list().cursor(&stops).unwrap().key.clone();
    assert_eq!(drawn, SideRow::Local("a".to_owned()));
    press(&mut state, "cmd+backspace");
    assert!(state.actions.dialog.is_some());
}

#[test]
fn the_menu_of_a_branch_stays_open_without_a_commit_in_the_list() {
    let mut state = with_branches(&["main", "a"]);
    log_read(&mut state, &[]);
    assert_eq!(state.row_count(), 0);
    let row = SideRow::Local("a".to_owned());
    send(&mut state, Message::Sidebar(PageMessage::MenuAt(row)));
    send(
        &mut state,
        Message::Commits(PageMessage::MenuMeasured(None)),
    );
    assert!(state.commits.menu().is_some());
    assert_eq!(
        state.actions.menu,
        Some(MenuTarget::LocalBranch("a".to_owned()))
    );
}

#[test]
fn an_arrow_held_on_the_last_commit_asks_for_more_only_once() {
    let mut state = opened(&["c1", "c2"], 0);
    if let Some(log) = state.log.as_mut() {
        log.has_more = true;
    }
    on_commit(&mut state, 0);
    let first = state.limit;
    press(&mut state, "down");
    let asked = state.limit;
    assert!(asked > first, "reaching the last row reads on");
    press(&mut state, "down down");
    assert_eq!(state.limit, asked);
}
