//! Branches, fetch, pull, push against a local bare "origin".
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod git_cli;

use git_cli::{clone_of, read, repo, with_origin, write};
use ncrs_git::{ActionError, ConflictChoice, IntegrateOutcome};

#[test]
fn create_checkout_rename_and_delete_branches() {
    let repo = repo();
    repo.git.create_branch("side", "main", false).unwrap();
    assert_eq!(repo.git.current_branch().as_deref(), Some("main"));
    repo.git.create_branch("work", "main", true).unwrap();
    assert_eq!(repo.git.current_branch().as_deref(), Some("work"));
    repo.git.checkout("side").unwrap();
    assert_eq!(repo.git.current_branch().as_deref(), Some("side"));
    repo.git.rename_branch("work", "job").unwrap();
    assert_eq!(
        repo.sh(&["branch", "--format=%(refname:short)"]),
        "job\nmain\nside"
    );
    repo.git.checkout("main").unwrap();
    repo.git.delete_branch("job", false).unwrap();
    assert_eq!(
        repo.sh(&["branch", "--format=%(refname:short)"]),
        "main\nside"
    );
}

#[test]
fn deleting_an_unmerged_branch_is_typed_then_forced_and_undoable() {
    let repo = repo();
    repo.git.create_branch("topic", "main", true).unwrap();
    repo.commit_file("t.txt", "t\n", "topic work");
    let tip = repo.sh(&["rev-parse", "topic"]);
    repo.git.checkout("main").unwrap();

    assert_eq!(
        repo.git.delete_branch("topic", false),
        Err(ActionError::BranchNotMerged {
            branch: "topic".to_string()
        })
    );
    let undo = repo.git.delete_branch("topic", true).unwrap();
    assert_eq!(repo.sh(&["branch", "--format=%(refname:short)"]), "main");

    repo.git.undo(&undo).unwrap();
    assert_eq!(repo.sh(&["rev-parse", "topic"]), tip);
}

#[test]
fn remote_branch_becomes_a_tracking_local_branch() {
    let (origin, repo) = with_origin();
    let other = clone_of(&origin);
    other.sh(&["checkout", "-q", "-b", "feature"]);
    other.commit_file("f.txt", "f\n", "feature");
    other.sh(&["push", "-q", "origin", "feature"]);

    repo.git.fetch(Some("origin")).unwrap();
    repo.git.checkout_remote_branch("origin/feature").unwrap();
    assert_eq!(repo.git.current_branch().as_deref(), Some("feature"));
    assert_eq!(
        repo.sh(&["rev-parse", "--abbrev-ref", "@{u}"]),
        "origin/feature"
    );
    assert_eq!(read(repo.path(), "f.txt"), "f\n");
}

#[test]
fn push_branch_sets_upstream_when_missing_and_works_off_checkout() {
    let (origin, repo) = with_origin();
    repo.git.create_branch("side", "main", false).unwrap();
    repo.git.push_branch("side", None).unwrap();
    assert_eq!(repo.sh(&["config", "branch.side.remote"]), "origin");
    assert_eq!(origin_branches(&origin), "main\nside");
    assert_eq!(repo.git.current_branch().as_deref(), Some("main"));
}

fn origin_branches(origin: &tempfile::TempDir) -> String {
    git_cli::sh(origin.path(), &["branch", "--format=%(refname:short)"])
}

#[test]
fn delete_a_branch_on_the_remote() {
    let (origin, repo) = with_origin();
    repo.git.create_branch("gone", "main", false).unwrap();
    repo.git.push_branch("gone", None).unwrap();
    repo.git
        .delete_remote_branch("origin", "gone", None)
        .unwrap();
    assert_eq!(origin_branches(&origin), "main");
}

#[test]
fn deleting_a_branch_on_the_remote_keeps_a_tag_of_the_same_name() {
    let (origin, repo) = with_origin();
    repo.git.create_branch("same", "main", false).unwrap();
    repo.git.push_branch("same", None).unwrap();
    git_cli::sh(origin.path(), &["tag", "same", "main"]);

    repo.git
        .delete_remote_branch("origin", "same", None)
        .unwrap();
    assert_eq!(origin_branches(&origin), "main");
    assert_eq!(git_cli::sh(origin.path(), &["tag"]), "same");
}

#[test]
fn the_shown_tip_of_a_remote_branch_is_the_lease_of_its_delete() {
    let (origin, repo) = with_origin();
    repo.git.create_branch("busy", "main", false).unwrap();
    repo.git.push_branch("busy", None).unwrap();
    let overview = ncrs_git::refs(repo.path(), &std::sync::Arc::default()).unwrap();
    let shown = &overview.remote_tips["origin/busy"];

    let other = clone_of(&origin);
    other.sh(&["checkout", "-q", "busy"]);
    other.commit_file("o.txt", "o\n", "from the other clone");
    other.sh(&["push", "-q", "origin", "busy"]);

    assert_eq!(
        repo.git.delete_remote_branch("origin", "busy", Some(shown)),
        Err(ActionError::LeaseRejected)
    );
    assert_eq!(origin_branches(&origin), "busy\nmain");
}

#[test]
fn push_without_any_remote_says_so() {
    let repo = repo();
    assert!(matches!(
        repo.git.push(),
        Err(ActionError::Other { git_output }) if git_output.contains("no remote")
    ));
}

#[test]
fn push_of_a_stale_branch_is_rejected() {
    let (origin, repo) = with_origin();
    let other = clone_of(&origin);
    other.commit_file("o.txt", "o\n", "from the other clone");
    other.sh(&["push", "-q", "origin", "main"]);

    repo.commit_file("m.txt", "m\n", "local");
    assert_eq!(repo.git.push(), Err(ActionError::Rejected { behind: 0 }));

    repo.git.fetch(None).unwrap();
    assert_eq!(repo.git.push(), Err(ActionError::Rejected { behind: 1 }));
}

#[test]
fn pull_fast_forwards_and_fetch_updates_the_tracking_ref() {
    let (origin, repo) = with_origin();
    let other = clone_of(&origin);
    other.commit_file("o.txt", "o\n", "from the other clone");
    other.sh(&["push", "-q", "origin", "main"]);

    repo.git.fetch(None).unwrap();
    assert_eq!(repo.sh(&["rev-list", "--count", "main..origin/main"]), "1");
    assert_eq!(repo.git.pull(None).unwrap(), IntegrateOutcome::Completed);
    assert_eq!(read(repo.path(), "o.txt"), "o\n");
    repo.git.push().unwrap();
}

#[test]
fn pull_that_conflicts_comes_back_as_conflicts() {
    let (origin, repo) = with_origin();
    let other = clone_of(&origin);
    other.commit_file("a.txt", "one\ntheirs\nthree\n", "theirs");
    other.sh(&["push", "-q", "origin", "main"]);
    repo.commit_file("a.txt", "one\nmine\nthree\n", "mine");

    let IntegrateOutcome::Conflicts(files) = repo.git.pull(None).unwrap() else {
        panic!("expected conflicts");
    };
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "a.txt");
    repo.git
        .resolve_file("a.txt", ConflictChoice::Both)
        .unwrap();
    repo.git.mark_resolved("a.txt").unwrap();
    assert_eq!(
        repo.git.continue_integration().unwrap(),
        IntegrateOutcome::Completed
    );
    assert_eq!(read(repo.path(), "a.txt"), "one\nmine\ntheirs\nthree\n");
}

#[test]
fn fetch_from_a_missing_remote_is_a_typed_failure() {
    let (_origin, repo) = with_origin();
    repo.sh(&["remote", "set-url", "origin", "/definitely/not/here.git"]);
    let error = repo.git.fetch(Some("origin")).unwrap_err();
    assert!(matches!(error, ActionError::Other { .. }), "{error:?}");
}

#[test]
fn switching_to_the_default_branch_uses_origin_head_and_makes_a_missing_local_branch() {
    let (origin, repo) = with_origin();
    repo.git.create_branch("feat", "main", true).unwrap();
    repo.sh(&["push", "-q", "origin", "feat"]);
    git_cli::sh(origin.path(), &["symbolic-ref", "HEAD", "refs/heads/feat"]);

    assert_eq!(
        repo.git.switch_to_default().unwrap(),
        "main",
        "no origin/HEAD here yet: main"
    );
    let clone = clone_of(&origin);
    clone.git.checkout("main").unwrap();
    assert_eq!(clone.git.switch_to_default().unwrap(), "feat");
    assert_eq!(clone.git.current_branch().as_deref(), Some("feat"));

    let fresh = git_cli::TempDir::new().unwrap();
    git_cli::sh(
        fresh.path(),
        &["clone", "-q", origin.path().to_str().unwrap(), "."],
    );
    git_cli::sh(fresh.path(), &["checkout", "-q", "main"]);
    git_cli::sh(fresh.path(), &["branch", "-D", "feat"]);
    let git = ncrs_git::Git::open(fresh.path()).unwrap();
    assert_eq!(git.switch_to_default().unwrap(), "feat");
    assert_eq!(git.current_branch().as_deref(), Some("feat"));
}

#[test]
fn deleting_several_branches_leaves_the_unmerged_and_one_undo_brings_all_back() {
    use ncrs_git::UndoSummary;

    let repo = repo();
    repo.git.create_branch("done-a", "main", false).unwrap();
    repo.git.create_branch("done-b", "main", false).unwrap();
    repo.git.create_branch("topic", "main", true).unwrap();
    repo.commit_file("t.txt", "t\n", "topic work");
    repo.git.checkout("main").unwrap();
    let tips: Vec<String> = ["done-a", "done-b", "topic"]
        .iter()
        .map(|name| repo.sh(&["rev-parse", name]))
        .collect();

    let names: Vec<String> = ["done-a", "topic", "done-b"]
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let first = repo.git.delete_branches(&names, false, None);
    assert_eq!(first.unmerged, ["topic"]);
    assert!(first.failure.is_none());
    assert_eq!(
        repo.sh(&["branch", "--format=%(refname:short)"]),
        "main\ntopic"
    );
    let first_undo = first.undo.unwrap();
    assert_eq!(first_undo.summary, UndoSummary::DeleteBranches { count: 2 });

    let second = repo
        .git
        .delete_branches(&["topic".to_owned()], true, Some(&first_undo));
    assert!(second.unmerged.is_empty());
    let undo = second.undo.unwrap();
    assert_eq!(undo.summary, UndoSummary::DeleteBranches { count: 3 });
    assert_eq!(repo.sh(&["branch", "--format=%(refname:short)"]), "main");

    repo.git.undo(&undo).unwrap();
    for (name, tip) in ["done-a", "done-b", "topic"].iter().zip(&tips) {
        assert_eq!(&repo.sh(&["rev-parse", name]), tip);
    }
}

#[test]
fn a_first_pass_that_deleted_one_branch_is_a_single_branch_undo_that_the_second_pass_extends() {
    use ncrs_git::{RecreatedBranch, UndoAction, UndoSummary};

    let repo = repo();
    repo.git.create_branch("done", "main", false).unwrap();
    repo.git.create_branch("topic", "main", true).unwrap();
    repo.commit_file("t.txt", "t\n", "topic work");
    repo.git.checkout("main").unwrap();
    let tips: Vec<String> = ["done", "topic"]
        .iter()
        .map(|name| repo.sh(&["rev-parse", name]))
        .collect();

    let names = ["done".to_owned(), "topic".to_owned()];
    let first = repo.git.delete_branches(&names, false, None);
    assert_eq!(first.unmerged, ["topic"]);
    let first_undo = first.undo.unwrap();
    assert_eq!(
        first_undo.summary,
        UndoSummary::DeleteBranch {
            name: "done".to_owned()
        }
    );
    assert_eq!(
        first_undo.action,
        UndoAction::RecreateBranches(vec![RecreatedBranch {
            name: "done".to_owned(),
            sha: tips[0].clone(),
            upstream: None,
        }])
    );

    let second = repo
        .git
        .delete_branches(&["topic".to_owned()], true, Some(&first_undo));
    let undo = second.undo.unwrap();
    assert_eq!(undo.summary, UndoSummary::DeleteBranches { count: 2 });
    repo.git.undo(&undo).unwrap();
    for (name, tip) in ["done", "topic"].iter().zip(&tips) {
        assert_eq!(&repo.sh(&["rev-parse", name]), tip);
    }
}

#[test]
fn a_second_pass_also_keeps_the_undo_of_a_single_branch_delete() {
    use ncrs_git::UndoSummary;

    let repo = repo();
    repo.git.create_branch("done", "main", false).unwrap();
    repo.git.create_branch("other", "main", false).unwrap();
    let tips: Vec<String> = ["done", "other"]
        .iter()
        .map(|name| repo.sh(&["rev-parse", name]))
        .collect();

    let single = repo.git.delete_branch("done", false).unwrap();
    let second = repo
        .git
        .delete_branches(&["other".to_owned()], false, Some(&single));
    let undo = second.undo.unwrap();
    assert_eq!(undo.summary, UndoSummary::DeleteBranches { count: 2 });
    repo.git.undo(&undo).unwrap();
    for (name, tip) in ["done", "other"].iter().zip(&tips) {
        assert_eq!(&repo.sh(&["rev-parse", name]), tip);
    }
}

#[test]
fn a_failing_name_is_reported_and_the_other_branches_still_go() {
    let repo = repo();
    repo.git.create_branch("done", "main", false).unwrap();

    let names = ["missing".to_owned(), "done".to_owned()];
    let result = repo.git.delete_branches(&names, false, None);
    assert!(result.failure.is_some());
    assert!(result.unmerged.is_empty());
    assert!(result.undo.is_some());
    assert_eq!(repo.sh(&["branch", "--format=%(refname:short)"]), "main");
}

#[test]
fn undoing_a_branch_delete_brings_its_upstream_back() {
    let (_origin, repo) = with_origin();
    repo.git.create_branch("topic", "main", false).unwrap();
    repo.sh(&["push", "-q", "-u", "origin", "topic"]);
    let upstream = ["rev-parse", "--abbrev-ref", "topic@{upstream}"];

    let single = repo.git.delete_branch("topic", false).unwrap();
    repo.git.undo(&single).unwrap();
    assert_eq!(repo.sh(&upstream), "origin/topic");

    let several = repo.git.delete_branches(&["topic".to_owned()], false, None);
    repo.git.undo(&several.undo.unwrap()).unwrap();
    assert_eq!(repo.sh(&upstream), "origin/topic");
}

#[test]
fn a_switch_that_fails_after_the_stash_puts_the_changes_back() {
    let repo = repo();
    write(repo.path(), "a.txt", "changed\n");
    write(repo.path(), "staged.txt", "staged\n");
    repo.sh(&["add", "--", "staged.txt"]);
    write(repo.path(), "new.txt", "new\n");

    let result = repo.git.stash_and_checkout("work", "nope", false);

    assert!(
        matches!(result, Err(ActionError::SwitchRolledBack { .. })),
        "{result:?}"
    );
    assert_eq!(read(repo.path(), "a.txt"), "changed\n");
    assert_eq!(read(repo.path(), "new.txt"), "new\n");
    assert_eq!(repo.sh(&["diff", "--cached", "--name-only"]), "staged.txt");
    assert_eq!(repo.sh(&["stash", "list"]), "");
}

#[cfg(unix)]
#[test]
fn a_switch_that_reports_failure_after_switching_says_the_changes_are_stashed() {
    use std::os::unix::fs::PermissionsExt as _;

    let repo = repo();
    repo.git.create_branch("side", "main", false).unwrap();
    write(repo.path(), "a.txt", "changed\n");
    let hook = repo.path().join(".git/hooks/post-checkout");
    write(
        repo.path(),
        ".git/hooks/post-checkout",
        "#!/bin/sh\nexit 1\n",
    );
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    let result = repo.git.stash_and_checkout("work", "side", false);

    assert!(
        matches!(&result, Err(ActionError::StashKept { stash, .. }) if stash == "work"),
        "{result:?}"
    );
    assert!(repo.sh(&["stash", "list"]).contains("work"));
}

#[cfg(unix)]
#[test]
fn a_stash_that_fails_while_cleaning_up_says_where_the_changes_are() {
    use std::os::unix::fs::PermissionsExt as _;

    let repo = repo();
    repo.git.create_branch("side", "main", false).unwrap();
    write(repo.path(), "a.txt", "changed\n");
    write(repo.path(), "locked/new.txt", "new\n");
    let locked = repo.path().join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();

    let result = repo.git.stash_and_checkout("work", "side", false);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert!(
        matches!(&result, Err(ActionError::StashKept { stash, .. }) if stash == "work"),
        "{result:?}"
    );
    assert!(repo.sh(&["stash", "list"]).contains("work"));
}

#[test]
fn undoing_a_delete_sets_a_local_upstream_again() {
    let repo = repo();
    repo.sh(&["branch", "--track", "topic", "main"]);
    let upstream = ["rev-parse", "--symbolic-full-name", "topic@{upstream}"];

    let record = repo.git.delete_branch("topic", false).unwrap();
    repo.git.undo(&record).unwrap();

    assert_eq!(repo.sh(&upstream), "refs/heads/main");
}
