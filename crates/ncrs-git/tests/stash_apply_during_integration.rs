//! A stash apply must not touch a merge that still waits for its conflicts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod git_cli;

use git_cli::{read, repo, write};
use ncrs_git::{ActionError, IntegrateOutcome, Integration};

#[test]
fn stash_apply_during_an_open_merge_changes_nothing() {
    let repo = repo();
    repo.commit_file("a.txt", "base\n", "base");
    write(repo.path(), "a.txt", "stashed\n");
    let stash = repo
        .git
        .stash_push("work", false)
        .unwrap()
        .expect("stashed");
    repo.git.create_branch("feature", "main", true).unwrap();
    repo.commit_file("a.txt", "feature\n", "feature side");
    repo.git.checkout("main").unwrap();
    repo.commit_file("a.txt", "main\n", "main side");
    assert!(matches!(
        repo.git.merge("feature").unwrap(),
        IntegrateOutcome::Conflicts(_)
    ));
    let conflicted_text = read(repo.path(), "a.txt");

    let result = repo.git.stash_apply(&stash.sha);
    assert!(matches!(
        result,
        Err(ActionError::UnresolvedConflicts { count: 1 })
    ));
    assert_eq!(repo.git.integration_in_progress(), Some(Integration::Merge));
    assert_eq!(repo.git.conflicts().unwrap().len(), 1);
    assert_eq!(read(repo.path(), "a.txt"), conflicted_text);
    assert_eq!(repo.git.stashes().unwrap().len(), 1);
}
