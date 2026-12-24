//! The pane of the local changes: which key goes where, and the diff it opens.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use ncrs_git::ChangeLists;
use ncrs_ui_kit::page::keys::PageKey;

use crate::actions::{ChangeSide, WipFocus};
use crate::keys::KeyContext;
use crate::panes::Split;
use crate::snapshot::resolve_selection;
use crate::state::{Area, State};
use crate::tests::{area, bar, changed, character, on_commit, opened, press, pressed, send, PLAIN};
use std::path::PathBuf;

use crate::{Action, GitKeys, Message};

fn with_local_changes(unstaged: &[&str], staged: &[&str]) -> State {
    let mut state = opened(&["aaaaaaa"], unstaged.len() + staged.len());
    let lists = ChangeLists {
        unstaged: unstaged.iter().map(|path| changed(path)).collect(),
        staged: staged.iter().map(|path| changed(path)).collect(),
    };
    state.actions.local = Some(crate::actions::LocalChanges {
        // Reading the changes always chooses a file.
        selected: resolve_selection(&lists, None),
        unstaged: lists.unstaged,
        staged: lists.staged,
        ..crate::actions::LocalChanges::default()
    });
    if state.has_working_row() {
        on_commit(&mut state, 0);
    }
    state.focus.go_to(Area::Wip(WipFocus::Unstaged));
    state
}

/// Tab, also from a text field, where the app asks [`crate::commit_field_key`].
fn next(state: &mut State, back: bool) {
    send(state, Message::Key(PageKey::NextStop { back }));
}

#[test]
fn the_working_row_stays_in_the_log_while_there_are_actions() {
    let state = with_local_changes(&["a.txt"], &[]);
    assert!(state.has_working_row());
    assert!(state.changes_shown());
    let clean = with_local_changes(&[], &[]);
    assert!(!clean.has_working_row());
}

#[test]
fn the_title_key_ends_a_range_so_the_title_field_shows() {
    let mut state = with_local_changes(&["a.txt"], &[]);
    state.focus.go_to(Area::Commits);
    press(&mut state, "shift+down");
    assert!(state.commit_anchor.is_some());
    send(&mut state, Message::FocusCommitTitle);
    assert_eq!(state.commit_anchor, None);
    assert_eq!(area(&state), Area::Wip(WipFocus::Title));
}

#[test]
fn the_pane_keys_belong_to_the_detail_area_only() {
    let none = Modifiers::empty();
    let detail = KeyContext {
        area: Some(Area::Wip(WipFocus::Unstaged)),
        ..PLAIN
    };
    let commits = PLAIN;
    assert_eq!(
        pressed(Key::Named(Named::Space), none, detail),
        Some(Message::ToggleStageSelected)
    );
    assert_eq!(
        pressed(Key::Named(Named::Space), none, commits),
        Some(Message::MarkCommit)
    );
    assert_eq!(
        pressed(Key::Named(Named::ArrowUp), Modifiers::COMMAND, detail),
        Some(Message::PreviousFile)
    );
    assert_eq!(
        pressed(Key::Named(Named::ArrowUp), Modifiers::COMMAND, commits),
        None
    );
}

#[test]
fn the_commit_fields_hand_the_commit_keys_and_tab_to_the_tab() {
    let keys = GitKeys::default();
    let enter = Key::Named(Named::Enter);
    assert_eq!(
        crate::commit_field_key(&keys, &enter, Modifiers::COMMAND),
        Some(Message::Commit)
    );
    assert_eq!(
        crate::commit_field_key(&keys, &enter, Modifiers::COMMAND | Modifiers::ALT),
        Some(Message::CommitAndPush)
    );
    assert_eq!(
        crate::commit_field_key(&keys, &character("l"), Modifiers::COMMAND),
        Some(Message::FocusCommitTitle)
    );
    assert_eq!(
        crate::commit_field_key(&keys, &Key::Named(Named::Tab), Modifiers::SHIFT),
        Some(Message::Key(PageKey::NextStop { back: true }))
    );
    assert_eq!(
        crate::commit_field_key(&keys, &character("x"), Modifiers::empty()),
        None
    );
}

#[test]
fn the_arrows_walk_the_unstaged_files_then_the_staged_ones() {
    use crate::actions::ChangeSide;
    let mut state = with_local_changes(&["a.txt", "b.txt"], &["c.txt"]);
    press(&mut state, "down down");
    let local = state.actions.local.as_ref().unwrap();
    assert_eq!(local.selected, Some((ChangeSide::Staged, 0)));
    press(&mut state, "down");
    assert_eq!(
        state.actions.local.as_ref().unwrap().selected,
        Some((ChangeSide::Staged, 0))
    );
}

#[test]
fn a_click_on_a_changed_file_opens_its_diff() {
    use crate::actions::ChangeSide;
    let mut state = with_local_changes(&["a.txt"], &["c.txt"]);
    state.focus.go_to(Area::Commits);
    send(&mut state, Message::SelectChange(ChangeSide::Staged, 0));
    let local = state.actions.local.as_ref().unwrap();
    assert_eq!(local.selected, Some((ChangeSide::Staged, 0)));
    assert!(local.diff_open);
    assert_eq!(area(&state), Area::Wip(WipFocus::Staged));
    assert_eq!(
        crate::file_views::middle(&state),
        crate::file_views::Middle::LocalDiff
    );
}

#[test]
fn tab_walks_the_stops_of_the_pane_before_it_leaves() {
    let mut state = with_local_changes(&["a.txt"], &["b.txt"]);
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::Unstaged));
    press(&mut state, "tab");
    assert_eq!(area(&state), Area::Wip(WipFocus::Staged));
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::CommitBox));
    for stop in [
        WipFocus::Title,
        WipFocus::Body,
        WipFocus::Amend,
        WipFocus::PushAfter,
        WipFocus::Commit,
    ] {
        next(&mut state, false);
        assert_eq!(area(&state), Area::Wip(stop));
        assert_eq!(bar(&state), None);
    }
    next(&mut state, false);
    assert_eq!(area(&state), Area::Sidebar);
    next(&mut state, true);
    assert_eq!(area(&state), Area::Wip(WipFocus::Commit));
}

#[test]
fn escape_leaves_the_field_then_the_diff_then_the_pane_then_the_tab() {
    let mut state = with_local_changes(&["a.txt"], &[]);
    state.focus.go_to(Area::Wip(WipFocus::Title));
    state.actions.local.as_mut().unwrap().diff_open = true;
    press(&mut state, "esc");
    assert_eq!(area(&state), Area::Wip(WipFocus::Unstaged));
    assert!(state.actions.local.as_ref().unwrap().diff_open);
    press(&mut state, "esc");
    assert!(!state.actions.local.as_ref().unwrap().diff_open);
    press(&mut state, "esc");
    assert_eq!(area(&state), Area::Commits);
    assert_eq!(press(&mut state, "esc"), [Action::Close]);
}

#[test]
fn enter_opens_the_diff_of_the_chosen_change_and_f4_asks_for_the_editor() {
    let mut state = with_local_changes(&["a.txt"], &[]);
    state.root = Some(PathBuf::from("/repo"));
    state.actions.local.as_mut().unwrap().selected =
        Some((crate::actions::ChangeSide::Unstaged, 0));
    press(&mut state, "enter");
    assert!(state.actions.local.as_ref().unwrap().diff_open);
    assert_eq!(
        send(
            &mut state,
            Message::ConflictShortcut(crate::actions::ConflictAction::OpenEditor)
        ),
        Some(Action::OpenInEditor(PathBuf::from("/repo/a.txt")))
    );
}

#[test]
fn only_a_file_git_does_not_know_can_be_ignored() {
    use crate::actions::{Dialog, Question};
    let mut state = with_local_changes(&["src/new.log", "known.rs"], &[]);
    state.actions.sync = Some(crate::actions::SyncBar::default());
    state.actions.local.as_mut().unwrap().unstaged[0].untracked = true;
    send(&mut state, Message::IgnoreFile("known.rs".to_owned()));
    assert!(state.actions.dialog.is_none());
    send(&mut state, Message::IgnoreFile("src/new.log".to_owned()));
    let Some(Dialog::Ask(
        Question::Ignore {
            folder, extension, ..
        },
        _,
    )) = &state.actions.dialog
    else {
        panic!("the ignore question is open");
    };
    assert_eq!(folder.as_deref(), Some("src"));
    assert_eq!(extension.as_deref(), Some("log"));
}

fn finished_commit_and_push(error: ncrs_git::ActionError) -> Message {
    Message::JobDone(Box::new(crate::job::Finished {
        root: PathBuf::from("/repo"),
        job: crate::job::Job::CommitAndPush {
            message: ncrs_git::CommitMessage {
                title: "mine".to_owned(),
                body: String::new(),
            },
            amend: false,
        },
        result: Ok(crate::job::Done::CommittedButNotPushed { undo: None, error }),
    }))
}

#[test]
fn a_failed_push_after_commit_and_push_offers_a_retry_of_the_push_only() {
    use ncrs_git::ActionError;
    for error in [
        ActionError::NetworkFailed {
            git_output: "unreachable".to_owned(),
        },
        ActionError::AuthFailed {
            remote: "origin".to_owned(),
            git_output: "denied".to_owned(),
        },
    ] {
        let mut state = with_local_changes(&["a.txt"], &[]);
        send(&mut state, finished_commit_and_push(error));
        assert_eq!(state.actions.retry, Some(crate::job::Job::Push));
        assert!(state.actions.notice.is_some());
    }
}

#[test]
fn hunks_are_not_applied_while_whitespace_is_ignored() {
    let mut state = with_local_changes(&["a.txt"], &[]);
    let local = state.actions.local.as_mut().unwrap();
    local.selected = Some((crate::actions::ChangeSide::Unstaged, 0));
    local.diff = Some(ncrs_git::FileDiff {
        path: "a.txt".to_owned(),
        hunks: vec![ncrs_git::DiffHunk {
            old_start: 1,
            new_start: 1,
            rows: Vec::new(),
            context: String::new(),
        }],
        ..ncrs_git::FileDiff::default()
    });
    local.ignore_whitespace = true;
    for message in [Message::StageHunk(0), Message::DiscardHunk(0)] {
        send(&mut state, message);
        assert!(state.actions.busy.is_none());
    }
}

#[test]
fn an_arrow_leaves_the_shut_list_for_the_first_file_of_the_open_one() {
    let mut state = with_local_changes(&["a.txt", "b.txt"], &["c.txt", "d.txt"]);
    if let Some(local) = state.actions.local.as_mut() {
        local.selected = Some((ChangeSide::Unstaged, 1));
        local.folded.insert(ChangeSide::Unstaged);
    }
    press(&mut state, "down");
    let chosen = state
        .actions
        .local
        .as_ref()
        .and_then(|local| local.selected);
    assert_eq!(chosen, Some((ChangeSide::Staged, 0)));
}
