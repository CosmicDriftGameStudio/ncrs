//! The arrows in the file list under an open diff, the chosen commit that stays
//! in view, the range of commits and the marked branches.

use iced::keyboard::Modifiers;
use ncrs_git::{
    BranchInfo, DeletedBranches, RecreatedBranch, UndoAction, UndoRecord, UndoSummary, EMPTY_TREE,
};
use ncrs_i18n::Language;

use crate::actions::{Dialog, MenuAction, Notice, Operation, Question};
use crate::job::{Done, Finished, Job};
use crate::state::{Area, SidebarItem, State, Subject};
use crate::tests::{changed, opened, send, show_detail};
use crate::{update, Ctx, Message};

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
    state.area = Area::Detail;
    send(&mut state, Message::Enter);
    state
}

#[test]
fn arrows_in_the_file_list_move_the_cursor_and_the_diff_follows() {
    let mut state = with_diff_open();
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));

    send(&mut state, Message::Down);
    assert_eq!(state.file_cursor, 1);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
    assert!(state
        .diff
        .as_ref()
        .is_some_and(|shown| shown.diff.is_none()));

    send(&mut state, Message::Up);
    send(&mut state, Message::Up);
    assert_eq!(state.file_cursor, 0);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));
}

#[test]
fn arrows_in_the_commit_list_scroll_the_diff_and_leave_the_files_alone() {
    let mut state = with_diff_open();
    state.area = Area::Commits;
    send(&mut state, Message::Down);
    assert_eq!(state.file_cursor, 0);
    assert_eq!(state.commit_cursor, 0);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));
}

#[test]
fn arrows_step_through_the_list_of_a_comparison_that_has_its_own() {
    let mut state = opened(&["c1", "c2"], 0);
    show_detail(&mut state, "c1", &["a.txt"]);
    state.area = Area::Detail;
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
    send(&mut state, Message::Down);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
    send(&mut state, Message::Down);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
}

#[test]
fn closing_the_diff_leaves_the_commit_cursor_where_it_was() {
    let mut state = opened(&["c1", "c2", "c3"], 0);
    state.area = Area::Commits;
    state.commit_cursor = 2;
    show_detail(&mut state, "c3", &["a.txt"]);
    state.area = Area::Detail;
    send(&mut state, Message::Enter);
    assert!(state.diff.is_some());
    send(&mut state, Message::Escape);
    assert!(state.diff.is_none());
    assert_eq!(state.commit_cursor, 2);
}

/// Commits c1 (newest) to c4 (root), each the child of the next.
fn chain() -> State {
    let mut state = opened(&["c1", "c2", "c3", "c4"], 0);
    if let Some(log) = state.log.as_mut() {
        for (index, commit) in log.commits.iter_mut().enumerate() {
            commit.parents = (index + 1 < 4)
                .then(|| format!("c{}", index + 2))
                .into_iter()
                .collect();
        }
    }
    state.area = Area::Commits;
    state.commit_cursor = 0;
    state
}

#[test]
fn shift_down_twice_sums_the_three_commits() {
    let mut state = chain();
    send(&mut state, Message::Extend(1));
    send(&mut state, Message::Extend(1));
    assert_eq!(state.commit_cursor, 2);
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

    send(&mut state, Message::Enter);
    send(&mut state, Message::Enter);
    assert_eq!(
        state.diff.as_ref().map(|shown| shown.subject.clone()),
        Some(expected),
        "Enter on a file opens the diff of the sum"
    );
}

#[test]
fn a_range_down_to_the_root_commit_starts_at_the_empty_tree() {
    let mut state = chain();
    state.commit_anchor = Some(0);
    state.commit_cursor = 3;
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
    send(&mut state, Message::Extend(1));
    assert!(crate::range_select::is_active(&state));
    send(&mut state, Message::Down);
    assert!(!crate::range_select::is_active(&state));
    assert_eq!(state.commit_cursor, 2);

    state.commit_cursor = 0;
    send_with_shift(&mut state, Message::CommitPressed(2));
    assert_eq!(crate::range_select::rows(&state), Some(0..=2));

    send(&mut state, Message::Escape);
    assert!(!crate::range_select::is_active(&state));
    assert!(state.is_open(), "the first Esc only ends the range");
}

#[test]
fn a_range_with_the_working_copy_sums_up_to_the_working_copy() {
    let mut state = opened(&["c1", "c2", "c3"], 1);
    state.area = Area::Commits;
    state.commit_cursor = 0;
    if let Some(log) = state.log.as_mut() {
        log.commits[0].parents = vec!["c2".to_owned()];
        log.commits[1].parents = vec!["c3".to_owned()];
        log.head = Some("c1".to_owned());
    }
    send(&mut state, Message::Extend(1));
    send(&mut state, Message::Extend(1));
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
    let row = state
        .sidebar_items()
        .iter()
        .position(|item| *item == SidebarItem::Local(index))
        .expect("the branch is listed");
    state.area = Area::Sidebar;
    state.sidebar_cursor = row;
    send(state, Message::MarkBranch);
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
    assert_eq!(state.marked_branches.len(), 3);
    send(&mut state, Message::MenuPressed(MenuAction::Delete));
    assert_eq!(
        state.actions.dialog,
        Some(Dialog::Ask(Question::DeleteBranches {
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
    assert!(state.marked_branches.is_empty());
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
    state.area = Area::Sidebar;
    state.sidebar_cursor = state
        .sidebar_items()
        .iter()
        .position(|item| *item == SidebarItem::Local(1))
        .expect("the branch is listed");
    send(&mut state, Message::MenuPressed(MenuAction::Delete));
    assert_eq!(
        state.actions.dialog,
        Some(Dialog::Ask(Question::DeleteBranch {
            name: "a".to_owned()
        }))
    );
}

#[test]
fn a_filter_or_rows_off_one_line_of_history_keep_the_single_commit() {
    let mut state = chain();
    state.filter = "fix".to_owned();
    send(&mut state, Message::Extend(1));
    send(&mut state, Message::Extend(1));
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
    send(&mut other, Message::Extend(1));
    assert!(crate::range_select::is_blocked(&other));
    assert_eq!(crate::range_select::subject(&other), None);
    assert!(!crate::range_select::is_active(&other));
}

#[test]
fn the_working_copy_joins_a_range_only_on_top_of_head() {
    let mut state = opened(&["c1", "c2"], 1);
    state.area = Area::Commits;
    if let Some(log) = state.log.as_mut() {
        log.commits[0].parents = vec!["c2".to_owned()];
        log.head = Some("c2".to_owned());
    }
    send(&mut state, Message::Extend(1));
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
