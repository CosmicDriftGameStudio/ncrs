//! The clean-up dialog of the Git tab, driven through `update`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::path::PathBuf;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::TabShortcut as _;
use ncrs_git::{
    ActionError, CleanupBranch, CleanupList, CleanupReason, CleanupReport, CleanupResult,
    CleanupRow, CleanupTarget, CleanupWorktree,
};
use ncrs_git_view::actions::{Dialog, Operation};
use ncrs_git_view::cleanup::{CleanupDialog, CleanupMessage, Line, Phase, Pick};
use ncrs_git_view::job::{Done, Finished, Job};
use ncrs_git_view::{git_view_key, update, Action, Ctx, GitKeys, KeyContext, Message, State};
use ncrs_i18n::Language;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};

fn branch(name: &str) -> CleanupBranch {
    CleanupBranch {
        name: name.to_owned(),
        sha: "0123456789abcdef".to_owned(),
        reason: CleanupReason::InDefault,
        upstream: Some(format!("origin/{name}")),
        tip_time: 0,
        remote_tip: Some("fedcba9876543210".to_owned()),
    }
}

fn list() -> CleanupList {
    CleanupList {
        branches: vec![branch("fix/a"), branch("fix/b")],
        worktrees: vec![CleanupWorktree {
            path: PathBuf::from("/repo-wt/fix-c"),
            branch: branch("fix/c"),
            ignored_files: Vec::new(),
        }],
        kept: Vec::new(),
    }
}

fn ctx() -> Ctx {
    Ctx::new(Language::English)
}

fn tab() -> State {
    State {
        root: Some(PathBuf::from("/repo")),
        ..State::default()
    }
}

fn finish(state: &mut State, job: Job, result: Result<Done, ActionError>) -> Option<Action> {
    update(
        state,
        Message::JobDone(Box::new(Finished {
            root: PathBuf::from("/repo"),
            job,
            result,
        })),
        &ctx(),
    )
    .1
}

fn open_and_scan(state: &mut State) {
    let _ = update(state, Message::Cleanup(CleanupMessage::Open), &ctx());
    let _ = finish(
        state,
        Job::FetchForCleanup,
        Ok(Done::CleanupScan {
            list: list(),
            fetch_error: None,
        }),
    );
}

fn dialog(state: &State) -> &CleanupDialog {
    match &state.actions.dialog {
        Some(Dialog::Cleanup(dialog)) => dialog,
        other => panic!("no clean-up dialog: {other:?}"),
    }
}

#[test]
fn opening_fetches_first_and_a_second_open_does_nothing() {
    let mut state = tab();
    let _ = update(&mut state, Message::Cleanup(CleanupMessage::Open), &ctx());
    assert_eq!(dialog(&state).phase, Phase::Fetching);
    assert_eq!(state.actions.busy, Some(Operation::Fetch));
    let _ = update(&mut state, Message::Cleanup(CleanupMessage::Open), &ctx());
    assert_eq!(dialog(&state).phase, Phase::Fetching);
}

#[test]
fn the_list_comes_with_everything_ticked_and_the_remote_off() {
    let mut state = tab();
    open_and_scan(&mut state);
    let shown = dialog(&state);
    assert_eq!(shown.phase, Phase::Ready);
    let plan = shown.plan();
    assert_eq!((plan.branches.len(), plan.worktrees.len()), (2, 1));
    assert!(!plan.delete_remote);
    let mut with_remote = shown.clone();
    with_remote.press(Line::Remote);
    assert_eq!(
        shown.remote_count(),
        with_remote.plan().remote_branches().count()
    );
    assert_eq!(state.actions.busy, None);
}

#[test]
fn a_worktree_with_ignored_files_is_not_ticked() {
    let mut state = tab();
    let _ = update(&mut state, Message::Cleanup(CleanupMessage::Open), &ctx());
    let mut offered = list();
    offered.worktrees[0].ignored_files = vec![".env".to_owned()];
    let _ = finish(
        &mut state,
        Job::FetchForCleanup,
        Ok(Done::CleanupScan {
            list: offered,
            fetch_error: None,
        }),
    );
    let plan = dialog(&state).plan();
    assert!(plan.worktrees.is_empty());
    assert_eq!(plan.branches.len(), 2);

    let everything = git_view_key(
        &GitKeys::default(),
        &Key::Character("a".into()),
        Modifiers::COMMAND,
        state.key_context(),
        false,
    );
    let _ = update(&mut state, everything.expect("a key of the list"), &ctx());
    assert_eq!(
        dialog(&state).plan(),
        plan,
        "only its own box ticks the worktree, and the remote box is not part of the list"
    );
}

#[test]
fn space_unticks_and_only_what_is_ticked_goes_into_the_plan() {
    let mut state = tab();
    open_and_scan(&mut state);
    // The worktree comes first, then the branches.
    press(&mut state, Named::ArrowDown);
    press(&mut state, Named::Space);
    assert!(!dialog(&state).is_ticked(Line::Item(Pick::Branch("fix/a".to_owned()))));
    let plan = dialog(&state).plan();
    assert_eq!(plan.branches.len(), 1);
    assert_eq!(plan.worktrees.len(), 1);
    assert!(!plan.delete_remote);
}

#[test]
fn confirming_starts_the_deletion_but_never_with_nothing_ticked() {
    let mut state = tab();
    open_and_scan(&mut state);
    for pick in dialog(&state).picks() {
        let _ = update(
            &mut state,
            Message::Cleanup(CleanupMessage::Press(Line::Item(pick))),
            &ctx(),
        );
    }
    let _ = update(
        &mut state,
        Message::Cleanup(CleanupMessage::Confirm),
        &ctx(),
    );
    assert_eq!(dialog(&state).phase, Phase::Ready);
    assert_eq!(state.actions.busy, None);
    press(&mut state, Named::Space);
    let _ = update(
        &mut state,
        Message::Cleanup(CleanupMessage::Confirm),
        &ctx(),
    );
    let _ = update(&mut state, Message::ConfirmDialog, &ctx());
    assert_eq!(dialog(&state).phase, Phase::Deleting);
    assert_eq!(state.actions.busy, Some(Operation::Branch));
}

#[test]
fn the_remote_checkbox_is_on_the_last_line_and_end_reaches_it() {
    let mut state = tab();
    open_and_scan(&mut state);
    press(&mut state, Named::End);
    assert_eq!(dialog(&state).line_at_cursor(), Some(Line::Remote));
    press(&mut state, Named::Space);
    assert!(dialog(&state).plan().delete_remote);
    press(&mut state, Named::Home);
    let worktree = Pick::Worktree(PathBuf::from("/repo-wt/fix-c"));
    assert_eq!(dialog(&state).line_at_cursor(), Some(Line::Item(worktree)));
}

#[test]
fn a_finished_deletion_reports_each_row_and_hands_the_folders_to_the_app() {
    let mut state = tab();
    open_and_scan(&mut state);
    let _ = update(
        &mut state,
        Message::Cleanup(CleanupMessage::Confirm),
        &ctx(),
    );
    let _ = update(&mut state, Message::ConfirmDialog, &ctx());
    let plan = dialog(&state).plan();
    let report = CleanupReport {
        rows: vec![
            CleanupRow {
                target: CleanupTarget::Worktree(PathBuf::from("/repo-wt/fix-c")),
                result: Ok(()),
            },
            CleanupRow {
                target: CleanupTarget::Branch("fix/a".to_owned()),
                result: Err(ActionError::Other {
                    git_output: "busy".to_owned(),
                }),
            },
            CleanupRow {
                target: CleanupTarget::Branch("fix/b".to_owned()),
                result: Ok(()),
            },
        ],
        undo: None,
    };
    let action = finish(&mut state, Job::CleanUp(plan), Ok(Done::Cleaned(report)));
    assert_eq!(
        action,
        Some(Action::WorktreesRemoved(vec![PathBuf::from(
            "/repo-wt/fix-c"
        )]))
    );
    let shown = dialog(&state);
    assert_eq!(shown.phase, Phase::Done);
    let counts = shown.result_counts();
    assert_eq!((counts.deleted, counts.failed), (2, 1));
    assert!(matches!(
        shown.result_of(&Pick::Branch("fix/a".to_owned())),
        Some(CleanupResult::Failed(_))
    ));
    // Enter on the finished dialog closes it.
    let _ = update(
        &mut state,
        Message::Cleanup(CleanupMessage::Confirm),
        &ctx(),
    );
    assert!(state.actions.dialog.is_none());
}

#[test]
fn a_scan_that_fails_closes_the_dialog() {
    let mut state = tab();
    let _ = update(&mut state, Message::Cleanup(CleanupMessage::Open), &ctx());
    let _ = finish(
        &mut state,
        Job::FetchForCleanup,
        Err(ActionError::Io("no".to_owned())),
    );
    assert!(state.actions.dialog.is_none());
}

#[test]
fn it_does_not_open_where_the_actions_are_off() {
    let mut state = tab();
    state.actions.unavailable = Some(ncrs_git_view::actions::Unavailable::Sandbox);
    let _ = update(&mut state, Message::Cleanup(CleanupMessage::Open), &ctx());
    assert!(state.actions.dialog.is_none());
}

/// The keys of a page whose list has them.
fn list_keys() -> KeyContext {
    State::default().key_context()
}

#[test]
fn while_the_dialog_is_open_its_keys_apply() {
    let keys = GitKeys::default();
    let open = KeyContext {
        cleanup_open: true,
        ..list_keys()
    };
    let press = |named: Named, modifiers: Modifiers| {
        git_view_key(&keys, &Key::Named(named), modifiers, open, false)
    };
    let none = Modifiers::empty();
    assert_eq!(
        press(Named::ArrowDown, none),
        Some(Message::Key(PageKey::Move(Step::Down)))
    );
    assert_eq!(
        press(Named::Space, none),
        Some(Message::Key(PageKey::Space))
    );
    assert_eq!(
        press(Named::ArrowLeft, none),
        Some(Message::Key(PageKey::Side {
            right: false,
            coarse: false
        }))
    );
    assert_eq!(
        press(Named::Enter, none),
        Some(Message::Key(PageKey::Enter))
    );
    assert_eq!(press(Named::F3, none), None);
}

#[test]
fn the_clean_up_key_is_alt_command_a_and_can_be_rebound() {
    use ncrs_git_view::shortcuts::Shortcut;
    assert_eq!(Shortcut::CleanUp.name(), "cleanup");
    let keys = ncrs_git_view::GitKeys::defaults_for(cfg!(target_os = "macos"));
    let chord = keys.chords(Shortcut::CleanUp)[0].clone();
    assert_eq!(chord.0, Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(chord.1, Key::Character("a".into()));
}

/// A press as the app hands it to the tab.
fn press(state: &mut State, named: Named) {
    let found = git_view_key(
        &GitKeys::default(),
        &Key::Named(named),
        Modifiers::empty(),
        state.key_context(),
        false,
    );
    if let Some(message) = found {
        let _ = update(state, message, &ctx());
    }
}

#[test]
fn enter_alone_deletes_nothing_and_tab_then_enter_deletes() {
    let mut state = tab();
    open_and_scan(&mut state);
    let ticked = dialog(&state).plan();

    press(&mut state, Named::Enter);
    assert!(matches!(dialog(&state).phase, Phase::Asking(_)));
    press(&mut state, Named::Enter);
    assert_eq!(dialog(&state).phase, Phase::Ready);
    assert_eq!(state.actions.busy, None);

    press(&mut state, Named::Enter);
    press(&mut state, Named::Escape);
    assert_eq!(dialog(&state).phase, Phase::Ready);
    assert_eq!(dialog(&state).plan(), ticked);
    assert_eq!(state.actions.busy, None);

    press(&mut state, Named::Enter);
    press(&mut state, Named::Tab);
    state.actions.busy = Some(Operation::Fetch);
    press(&mut state, Named::Enter);
    assert!(
        matches!(dialog(&state).phase, Phase::Asking(_)),
        "another job runs, so nothing would delete"
    );
    state.actions.busy = None;
    press(&mut state, Named::Enter);
    assert_eq!(dialog(&state).phase, Phase::Deleting);
    assert_eq!(state.actions.busy, Some(Operation::Branch));

    press(&mut state, Named::Escape);
    assert_eq!(
        dialog(&state).phase,
        Phase::Deleting,
        "the result is still to come"
    );
}

#[test]
fn a_dialog_with_a_field_the_picker_and_a_commit_field_take_text_a_question_does_not() {
    let nothing = list_keys;
    let dialog = KeyContext {
        mode: KeyMode::Text,
        ..nothing()
    };
    for open in [
        dialog,
        KeyContext {
            mode: KeyMode::Field,
            ..nothing()
        },
        KeyContext {
            picker_open: true,
            ..nothing()
        },
        KeyContext {
            commit_field: true,
            ..nothing()
        },
    ] {
        assert!(open.takes_text(), "{open:?}");
        assert!(!open.takes_menu_key(), "{open:?}");
    }
    for closed in [
        nothing(),
        KeyContext {
            mode: KeyMode::Question,
            ..nothing()
        },
        KeyContext {
            cleanup_open: true,
            ..nothing()
        },
    ] {
        assert!(!closed.takes_text(), "{closed:?}");
    }
}
