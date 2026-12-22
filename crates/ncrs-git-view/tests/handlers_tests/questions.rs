use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_git_view::{git_view_key, GitKeys};

use super::*;

/// A press as the app hands it to the tab; a key the tab leaves alone does nothing.
async fn press(state: &mut State, named: Named) {
    let found = git_view_key(
        &GitKeys::default(),
        &Key::Named(named),
        Modifiers::empty(),
        state.key_context(),
        false,
    );
    if let Some(message) = found {
        send(state, message).await;
    }
}

/// Opens a question undo cannot take back, three times: Enter alone and Enter after Tab twice
/// leave `left` as it was, Tab and Enter change it.
async fn only_tab_then_enter_does_it(
    state: &mut State,
    target: MenuTarget,
    action: MenuAction,
    left: impl Fn() -> String,
) {
    let before = left();
    for tabs in [0, 2, 1] {
        send(state, Message::OpenMenu(target.clone())).await;
        send(state, Message::MenuPressed(action)).await;
        assert!(state.key_context().question_open, "the menu asks first");
        for _ in 0..tabs {
            press(state, Named::Tab).await;
        }
        assert_eq!(left(), before, "asking and Tab change nothing");
        press(state, Named::Enter).await;
        assert_eq!(state.actions.dialog, None, "Enter closes the question");
        if tabs == 1 {
            assert_ne!(left(), before, "Tab then Enter does it");
        } else {
            assert_eq!(left(), before, "Enter alone leaves it");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn enter_alone_does_not_drop_a_stash() {
    let dir = repo();
    write(dir.path(), "a.txt", &two_hunks());
    sh(dir.path(), &["stash", "push", "-q", "-m", "work"]);
    let mut state = opened(dir.path()).await;
    let stash = state.actions.stash_ids[0].clone();
    only_tab_then_enter_does_it(
        &mut state,
        MenuTarget::Stash(stash),
        MenuAction::StashDrop,
        || sh(dir.path(), &["stash", "list"]),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn enter_alone_does_not_delete_a_branch_on_the_server() {
    let origin = TempDir::new().unwrap();
    sh(origin.path(), &["init", "-q", "--bare", "-b", "main"]);
    let dir = repo();
    let url = origin.path().to_str().unwrap().to_owned();
    sh(dir.path(), &["remote", "add", "origin", &url]);
    sh(dir.path(), &["push", "-q", "-u", "origin", "main"]);
    sh(dir.path(), &["push", "-q", "origin", "main:topic"]);
    sh(dir.path(), &["fetch", "-q", "origin"]);
    let mut state = opened(dir.path()).await;
    let remote = state
        .overview
        .as_ref()
        .unwrap()
        .remote
        .iter()
        .position(|name| name == "origin/topic")
        .unwrap();
    only_tab_then_enter_does_it(
        &mut state,
        MenuTarget::RemoteBranch(remote),
        MenuAction::DeleteOnRemote,
        || sh(origin.path(), &["branch", "--list", "topic"]),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn enter_alone_does_not_remove_a_worktree() {
    let dir = repo();
    let other = TempDir::new().unwrap();
    let path = other.path().join("side");
    sh(
        dir.path(),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            path.to_str().unwrap(),
        ],
    );
    let mut state = opened(dir.path()).await;
    let linked = state
        .overview
        .as_ref()
        .unwrap()
        .worktrees
        .iter()
        .position(|found| found.path.ends_with("side"))
        .unwrap();
    only_tab_then_enter_does_it(
        &mut state,
        MenuTarget::Worktree(linked),
        MenuAction::RemoveWorktree,
        || path.exists().to_string(),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_dialog_with_a_text_field_tab_is_not_taken() {
    let dir = repo();
    sh(dir.path(), &["branch", "topic"]);
    let mut state = opened(dir.path()).await;
    let topic = local_index(&state, "topic");
    send(
        &mut state,
        Message::OpenMenu(MenuTarget::LocalBranch(topic)),
    )
    .await;
    send(&mut state, Message::MenuPressed(MenuAction::Rename)).await;
    let context = state.key_context();
    assert!(context.dialog_open && !context.question_open);
    for modifiers in [Modifiers::empty(), Modifiers::SHIFT] {
        assert_eq!(
            git_view_key(
                &GitKeys::default(),
                &Key::Named(Named::Tab),
                modifiers,
                context,
                false
            ),
            None
        );
    }
}
