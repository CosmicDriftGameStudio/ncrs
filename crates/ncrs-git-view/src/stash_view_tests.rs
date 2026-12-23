//! A stash opens like a comparison: a file list of its own and the diff of the file,
//! and it stays open through the refreshes until the stash is gone.

use ncrs_git::{ChangeKind, ChangeLists, StashEntry};

use crate::actions::{Notice, Operation};
use crate::job::{Done, Finished, Job};
use crate::snapshot::Snapshot;
use crate::state::{Area, SidebarItem, State, Subject};
use crate::tests::{changed, opened, send};
use crate::Message;

const STASH: &str = "s1";

fn snapshot_with_stashes(shas: &[&str]) -> Snapshot {
    Snapshot {
        changes: ChangeLists::default(),
        selected: None,
        diff: None,
        preview: None,
        stashes: shas
            .iter()
            .map(|sha| StashEntry {
                sha: (*sha).to_owned(),
                message: "On main: work".to_owned(),
            })
            .collect(),
        integration: None,
    }
}

fn load_actions(state: &mut State, shas: &[&str]) {
    let (generation, _) = state.loads.actions.begin();
    send(
        state,
        Message::ActionsLoaded(generation, Box::new(Ok(snapshot_with_stashes(shas)))),
    );
}

fn with_stash() -> State {
    let mut state = opened(&["c1"], 0);
    load_actions(&mut state, &[STASH]);
    state
}

fn stash_row(state: &State) -> usize {
    state
        .sidebar_items()
        .iter()
        .position(|item| *item == SidebarItem::Stash(0))
        .expect("the stash is listed")
}

fn untracked(path: &str) -> ncrs_git::ChangedFile {
    ncrs_git::ChangedFile {
        kind: ChangeKind::Added,
        untracked: true,
        ..changed(path)
    }
}

/// Answers the file list the way the backend would, for the load that just started.
fn open_stash(state: &mut State, started_after: u64) {
    assert!(
        !state.loads.diff.is_current(started_after),
        "a load started"
    );
    let generation = (started_after..started_after + 5)
        .find(|generation| state.loads.diff.is_current(*generation))
        .expect("the load that just started is current");
    send(
        state,
        Message::CompareLoaded(
            generation,
            Subject::Stash(STASH.to_owned()),
            Box::new(Ok(vec![changed("a.txt"), untracked("u.txt")])),
        ),
    );
}

#[test]
fn a_click_on_a_stash_opens_its_files_untracked_ones_included() {
    let mut state = with_stash();
    let (before, _) = state.loads.diff.begin();
    let row = stash_row(&state);
    send(&mut state, Message::SidebarPressed(row));
    open_stash(&mut state, before);

    let shown = state.diff.as_ref().expect("the stash is open");
    assert_eq!(shown.subject, Subject::Stash(STASH.to_owned()));
    let paths: Vec<&str> = shown.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "u.txt"]);
    assert!(shown.files[1].untracked);
    assert!(state.diff_has_own_list());
}

#[test]
fn enter_on_the_stash_row_starts_the_same_load() {
    let mut state = with_stash();
    state.area = Area::Sidebar;
    state.sidebar_cursor = stash_row(&state);
    let (before, _) = state.loads.diff.begin();
    send(&mut state, Message::Enter);
    open_stash(&mut state, before);
    assert_eq!(
        state.diff.as_ref().map(|shown| shown.subject.clone()),
        Some(Subject::Stash(STASH.to_owned()))
    );
}

#[test]
fn the_stash_stays_open_through_a_refresh_and_closes_when_it_is_gone() {
    let mut state = with_stash();
    let (before, _) = state.loads.diff.begin();
    let row = stash_row(&state);
    send(&mut state, Message::SidebarPressed(row));
    open_stash(&mut state, before);

    load_actions(&mut state, &[STASH]);
    assert!(state.diff.is_some(), "a refresh keeps the stash open");

    load_actions(&mut state, &[]);
    assert!(state.diff.is_none(), "a dropped stash closes");
}

#[test]
fn a_discard_that_could_not_be_put_back_leaves_its_undo_in_the_toolbar() {
    let mut state = with_stash();
    state.actions.busy = Some(Operation::Discard);
    let undo = ncrs_git::UndoRecord {
        summary: ncrs_git::UndoSummary::Discard { files: 1 },
        description: "Discard 1 file(s)".to_owned(),
        action: ncrs_git::UndoAction::RestoreFiles { saved: Vec::new() },
    };
    send(
        &mut state,
        Message::JobDone(Box::new(Finished {
            root: std::path::PathBuf::from("/repo"),
            job: Job::DiscardAll,
            result: Err(ncrs_git::ActionError::DiscardNotRestored {
                cause: Box::new(ncrs_git::ActionError::Io("denied".to_owned())),
                files: vec!["a.txt".to_owned()],
                conflicts: Vec::new(),
                kept_in: None,
                undo: Some(Box::new(undo.clone())),
            }),
        })),
    );
    assert_eq!(state.actions.undo, Some(undo));
    assert!(matches!(
        state.actions.notice,
        Some(Notice::DiscardNotRestored { .. })
    ));
}

#[test]
fn a_stash_applied_with_conflicts_shows_a_notice() {
    let mut state = with_stash();
    state.actions.busy = Some(Operation::Stash);
    send(
        &mut state,
        Message::JobDone(Box::new(Finished {
            root: std::path::PathBuf::from("/repo"),
            job: Job::StashApply("abc".into()),
            result: Ok(Done::StashConflicts(2)),
        })),
    );
    assert_eq!(
        state.actions.notice,
        Some(Notice::StashConflicts { count: 2 })
    );
    assert!(state.actions.busy.is_none());
}

#[test]
fn the_answer_of_a_job_from_another_repository_is_thrown_away() {
    let mut state = with_stash();
    state.close();
    state.root = Some(std::path::PathBuf::from("/other"));
    state.actions.busy = Some(Operation::Stash);
    send(
        &mut state,
        Message::JobDone(Box::new(Finished {
            root: std::path::PathBuf::from("/repo"),
            job: Job::StashApply("abc".into()),
            result: Ok(Done::StashConflicts(2)),
        })),
    );
    assert_eq!(state.actions.notice, None);
    assert_eq!(
        state.actions.busy,
        Some(Operation::Stash),
        "the job running in this tab is still busy"
    );
}

#[test]
fn a_file_of_a_stash_is_taken_from_the_stash_commit() {
    let mut state = with_stash();
    let (before, _) = state.loads.diff.begin();
    let row = stash_row(&state);
    send(&mut state, Message::SidebarPressed(row));
    open_stash(&mut state, before);
    let (_, at) = crate::file_views::current_file(&state).expect("a file is selected");
    assert_eq!(at.as_deref(), Some(STASH));
}
