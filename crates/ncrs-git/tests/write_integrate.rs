//! Merge, rebase, conflict resolution and the stash.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod git_cli;

use git_cli::{read, repo, write, Repo};
use ncrs_git::{ActionError, ConflictChoice, ConflictKind, IntegrateOutcome, Integration};

fn lines(first: &str, last: &str) -> String {
    let middle: String = (2..=9).map(|n| format!("mid {n}\n")).collect();
    format!("{first}\n{middle}{last}\n")
}

/// `main` and `feature` both changed the first and the last line of `c.txt`.
fn diverged() -> Repo {
    let repo = repo();
    repo.commit_file("c.txt", &lines("start", "end"), "base");
    repo.git.create_branch("feature", "main", true).unwrap();
    repo.commit_file("c.txt", &lines("F1", "F10"), "feature side");
    repo.git.checkout("main").unwrap();
    repo.commit_file("c.txt", &lines("M1", "M10"), "main side");
    repo
}

fn conflicted_files(repo: &Repo) -> Vec<ncrs_git::ConflictedFile> {
    repo.git.conflicts().unwrap()
}

#[test]
fn clean_merge_completes() {
    let repo = repo();
    repo.git.create_branch("side", "main", true).unwrap();
    repo.commit_file("s.txt", "s\n", "side");
    repo.git.checkout("main").unwrap();
    assert_eq!(repo.git.merge("side").unwrap(), IntegrateOutcome::Completed);
    assert_eq!(read(repo.path(), "s.txt"), "s\n");
}

#[test]
fn merge_with_conflicts_resolved_per_block_then_continued() {
    let repo = diverged();
    let IntegrateOutcome::Conflicts(files) = repo.git.merge("feature").unwrap() else {
        panic!("expected conflicts");
    };
    assert_eq!(repo.git.integration_in_progress(), Some(Integration::Merge));
    assert_eq!(files.len(), 1);
    let file = &files[0];
    assert_eq!(file.path, "c.txt");
    assert_eq!(file.kind, ConflictKind::BothModified);
    assert_eq!(file.blocks.len(), 2);
    assert_eq!(file.blocks[0].ours, "M1\n");
    assert_eq!(file.blocks[0].theirs, "F1\n");
    assert_eq!(file.blocks[1].ours_label, "HEAD");
    assert_eq!(file.blocks[1].theirs_label, "feature");

    assert!(matches!(
        repo.git.continue_integration(),
        Err(ActionError::UnresolvedConflicts { count: 1 })
    ));
    assert!(matches!(
        repo.git.mark_resolved("c.txt"),
        Err(ActionError::UnresolvedConflicts { count: 2 })
    ));

    repo.git
        .resolve_block("c.txt", 0, ConflictChoice::Ours)
        .unwrap();
    let rest = conflicted_files(&repo);
    assert_eq!(rest[0].blocks.len(), 1);
    repo.git
        .resolve_block("c.txt", 0, ConflictChoice::Theirs)
        .unwrap();
    repo.git.mark_resolved("c.txt").unwrap();
    assert!(conflicted_files(&repo).is_empty());

    assert_eq!(
        repo.git.continue_integration().unwrap(),
        IntegrateOutcome::Completed
    );
    assert_eq!(repo.git.integration_in_progress(), None);
    assert_eq!(read(repo.path(), "c.txt"), lines("M1", "F10"));
    assert_eq!(
        repo.sh(&["rev-list", "--parents", "-n", "1", "HEAD"])
            .split(' ')
            .count(),
        3
    );
}

#[test]
fn diff3_style_conflicts_show_the_base() {
    let repo = diverged();
    repo.sh(&["config", "merge.conflictStyle", "diff3"]);
    repo.git.merge("feature").unwrap();
    let files = conflicted_files(&repo);
    assert_eq!(files[0].blocks[0].base.as_deref(), Some("start\n"));
    repo.git
        .resolve_file("c.txt", ConflictChoice::Both)
        .unwrap();
    assert_eq!(
        read(repo.path(), "c.txt"),
        format!(
            "M1\nF1\n{}M10\nF10\n",
            (2..=9).map(|n| format!("mid {n}\n")).collect::<String>()
        )
    );
}

#[test]
fn resolve_whole_file_as_theirs_and_reset_brings_the_markers_back() {
    let repo = diverged();
    repo.git.merge("feature").unwrap();
    repo.git
        .resolve_file("c.txt", ConflictChoice::Theirs)
        .unwrap();
    assert_eq!(read(repo.path(), "c.txt"), lines("F1", "F10"));
    repo.git.mark_resolved("c.txt").unwrap();
    assert!(conflicted_files(&repo).is_empty());

    repo.git.reset_file("c.txt").unwrap();
    assert_eq!(conflicted_files(&repo)[0].blocks.len(), 2);
}

#[test]
fn abort_returns_to_before_the_merge() {
    let repo = diverged();
    let before = repo.sh(&["rev-parse", "HEAD"]);
    repo.git.merge("feature").unwrap();
    repo.git.abort_integration().unwrap();
    assert_eq!(repo.git.integration_in_progress(), None);
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), before);
    assert_eq!(read(repo.path(), "c.txt"), lines("M1", "M10"));
}

#[test]
fn rebase_with_conflicts_can_be_aborted() {
    let repo = diverged();
    repo.git.checkout("feature").unwrap();
    let before = repo.sh(&["rev-parse", "HEAD"]);
    let IntegrateOutcome::Conflicts(files) = repo.git.rebase("main").unwrap() else {
        panic!("expected conflicts");
    };
    assert_eq!(files[0].blocks.len(), 2);
    assert_eq!(
        repo.git.integration_in_progress(),
        Some(Integration::Rebase)
    );

    repo.git.abort_integration().unwrap();
    assert_eq!(repo.git.integration_in_progress(), None);
    assert_eq!(repo.git.current_branch().as_deref(), Some("feature"));
    assert_eq!(repo.sh(&["rev-parse", "HEAD"]), before);
}

#[test]
fn rebase_continues_after_resolving() {
    let repo = diverged();
    repo.git.checkout("feature").unwrap();
    repo.git.rebase("main").unwrap();
    repo.git
        .resolve_file("c.txt", ConflictChoice::Both)
        .unwrap();
    repo.git.mark_resolved("c.txt").unwrap();
    assert_eq!(
        repo.git.continue_integration().unwrap(),
        IntegrateOutcome::Completed
    );
    assert_eq!(repo.git.integration_in_progress(), None);
    assert_eq!(repo.sh(&["rev-list", "--count", "main..feature"]), "1");
}

#[test]
fn delete_modify_conflicts_resolve_to_either_side() {
    let repo = repo();
    repo.commit_file("d.txt", "d\n", "add d");
    repo.git.create_branch("edit", "main", true).unwrap();
    repo.commit_file("d.txt", "d edited\n", "edit d");
    repo.git.checkout("main").unwrap();
    repo.sh(&["rm", "-q", "d.txt"]);
    repo.sh(&["commit", "-q", "-m", "remove d"]);

    repo.git.merge("edit").unwrap();
    let files = conflicted_files(&repo);
    assert_eq!(files[0].kind, ConflictKind::DeletedByUs);
    assert!(files[0].blocks.is_empty());

    repo.git
        .resolve_file("d.txt", ConflictChoice::Theirs)
        .unwrap();
    assert_eq!(read(repo.path(), "d.txt"), "d edited\n");
    assert!(conflicted_files(&repo).is_empty());
    repo.git.abort_integration().unwrap();

    repo.git.merge("edit").unwrap();
    repo.git
        .resolve_file("d.txt", ConflictChoice::Ours)
        .unwrap();
    assert!(!repo.path().join("d.txt").exists());
    assert_eq!(
        repo.git.continue_integration().unwrap(),
        IntegrateOutcome::Completed
    );
}

#[test]
fn stash_is_addressed_by_sha_after_the_list_shifted() {
    let repo = repo();
    write(repo.path(), "a.txt", "first stash\n");
    let first = repo
        .git
        .stash_push("first", false)
        .unwrap()
        .expect("stashed");
    assert_eq!(read(repo.path(), "a.txt"), "one\ntwo\nthree\n");
    write(repo.path(), "a.txt", "second stash\n");
    repo.git
        .stash_push("second", false)
        .unwrap()
        .expect("stashed");
    write(repo.path(), "u.txt", "untracked\n");
    let third = repo
        .git
        .stash_push("third", true)
        .unwrap()
        .expect("stashed");
    assert!(!repo.path().join("u.txt").exists());

    let listed = repo.git.stashes().unwrap();
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[0].sha, third.sha);
    assert_eq!(listed[2].sha, first.sha);
    assert!(listed[2].message.contains("first"));

    // `first` sits at stash@{2}; dropping the top one shifts it to stash@{1}.
    repo.git.stash_drop(&third.sha).unwrap();
    assert_eq!(repo.git.stashes().unwrap().len(), 2);

    assert_eq!(
        repo.git.stash_apply(&first.sha).unwrap(),
        IntegrateOutcome::Completed
    );
    assert_eq!(read(repo.path(), "a.txt"), "first stash\n");
    assert_eq!(repo.git.stashes().unwrap().len(), 2);

    repo.sh(&["checkout", "--", "."]);
    assert_eq!(
        repo.git.stash_pop(&first.sha).unwrap(),
        IntegrateOutcome::Completed
    );
    let left = repo.git.stashes().unwrap();
    assert_eq!(left.len(), 1);
    assert!(left[0].message.contains("second"));
    assert!(matches!(
        repo.git.stash_drop(&first.sha),
        Err(ActionError::Other { .. })
    ));
}

#[test]
fn stash_push_with_nothing_to_stash_is_none() {
    let repo = repo();
    assert_eq!(repo.git.stash_push("nothing", false).unwrap(), None);
}

#[test]
fn stash_pop_with_conflicts_keeps_the_stash() {
    let repo = repo();
    write(repo.path(), "a.txt", "one\nstashed\nthree\n");
    let stash = repo
        .git
        .stash_push("work", false)
        .unwrap()
        .expect("stashed");
    repo.commit_file("a.txt", "one\ncommitted\nthree\n", "meanwhile");

    let IntegrateOutcome::Conflicts(files) = repo.git.stash_pop(&stash.sha).unwrap() else {
        panic!("expected conflicts");
    };
    assert_eq!(files[0].path, "a.txt");
    assert_eq!(repo.git.stashes().unwrap().len(), 1);
}

/// `a.txt` changed, `new.txt` staged, `u.txt` untracked; then stashed with the untracked file.
fn stashed_work() -> (Repo, String) {
    let repo = repo();
    write(repo.path(), "a.txt", "one\nstashed\nthree\n");
    write(repo.path(), "new.txt", "new\n");
    repo.sh(&["add", "new.txt"]);
    write(repo.path(), "Übersicht neu.md", "neu\n");
    repo.sh(&["add", "Übersicht neu.md"]);
    write(repo.path(), "u.txt", "untracked\n");
    let stash = repo.git.stash_push("work", true).unwrap().expect("stashed");
    (repo, stash.sha)
}

fn assert_stash_is_only_in_the_working_copy_and_discardable(repo: &Repo) {
    let lists = repo.git.changes().unwrap();
    assert!(
        lists.staged.is_empty(),
        "a stash apply leaves nothing staged"
    );
    let mut unstaged: Vec<&str> = lists
        .unstaged
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    unstaged.sort_unstable();
    assert_eq!(
        unstaged,
        ["a.txt", "new.txt", "u.txt", "Übersicht neu.md"],
        "all stash content is unstaged"
    );
    repo.git.discard_all().unwrap();
    assert!(
        repo.sh(&["status", "--porcelain"]).trim().is_empty(),
        "discard all goes back to HEAD"
    );
}

#[test]
fn discard_all_after_a_clean_stash_apply_goes_back_to_head() {
    let (repo, sha) = stashed_work();
    assert_eq!(
        repo.git.stash_apply(&sha).unwrap(),
        IntegrateOutcome::Completed
    );
    assert_stash_is_only_in_the_working_copy_and_discardable(&repo);
}

#[test]
fn discard_all_after_a_clean_stash_pop_goes_back_to_head() {
    let (repo, sha) = stashed_work();
    assert_eq!(
        repo.git.stash_pop(&sha).unwrap(),
        IntegrateOutcome::Completed
    );
    assert_stash_is_only_in_the_working_copy_and_discardable(&repo);
}

#[test]
fn discard_all_after_a_stash_applied_with_conflicts_goes_back_to_head() {
    let repo = repo();
    repo.commit_file("b.txt", "base\n", "add b");
    write(repo.path(), "a.txt", "one\nstashed\nthree\n");
    write(repo.path(), "b.txt", "changed\n");
    write(repo.path(), "u.txt", "untracked\n");
    let stash = repo.git.stash_push("work", true).unwrap().expect("stashed");
    repo.commit_file("a.txt", "one\ncommitted\nthree\n", "meanwhile");

    assert!(matches!(
        repo.git.stash_apply(&stash.sha).unwrap(),
        IntegrateOutcome::Conflicts(_)
    ));
    let lists = repo.git.changes().unwrap();
    let unstaged: Vec<&str> = lists
        .unstaged
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let staged: Vec<&str> = lists.staged.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(unstaged, ["a.txt", "b.txt", "u.txt"]);
    assert!(staged.is_empty());

    let record = repo.git.discard_all().unwrap();
    assert!(repo.git.conflicts().unwrap().is_empty());
    assert_eq!(read(repo.path(), "a.txt"), "one\ncommitted\nthree\n");
    assert_eq!(read(repo.path(), "b.txt"), "base\n");
    assert!(!repo.path().join("u.txt").exists());
    assert!(repo.sh(&["status", "--porcelain"]).trim().is_empty());

    repo.git.undo(&record).unwrap();
    assert!(read(repo.path(), "a.txt").contains("<<<<<<<"));
}

#[test]
fn discard_all_after_a_stash_apply_where_head_deleted_the_file() {
    let repo = repo();
    repo.commit_file("p.txt", "one\n", "add p");
    write(repo.path(), "p.txt", "two\n");
    let stash = repo.git.stash_push("work", true).unwrap().expect("stashed");
    repo.sh(&["rm", "-q", "p.txt"]);
    repo.sh(&["commit", "-q", "-m", "delete p"]);

    // Plain git exits non-zero here and leaves the loose conflict that ncrs's own apply unstages.
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["stash", "apply", &stash.sha])
        .output()
        .unwrap();
    assert!(!repo.git.conflicts().unwrap().is_empty());
    repo.git.discard_all().unwrap();
    assert!(!repo.path().join("p.txt").exists());
    assert!(repo.git.conflicts().unwrap().is_empty());
    assert!(repo.sh(&["status", "--porcelain"]).trim().is_empty());
}

#[test]
fn discard_all_after_a_stash_apply_where_the_file_is_already_gone_still_returns_the_undo() {
    let repo = repo();
    repo.commit_file("p.txt", "one\n", "add p");
    repo.commit_file("q.txt", "q\n", "add q");
    write(repo.path(), "p.txt", "two\n");
    let stash = repo.git.stash_push("work", true).unwrap().expect("stashed");
    repo.sh(&["rm", "-q", "p.txt"]);
    repo.sh(&["commit", "-q", "-m", "delete p"]);
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["stash", "apply", &stash.sha])
        .output()
        .unwrap();
    write(repo.path(), "q.txt", "changed\n");
    std::fs::remove_file(repo.path().join("p.txt")).unwrap();

    let record = repo.git.discard_all().unwrap();
    assert_eq!(read(repo.path(), "q.txt"), "q\n");
    assert!(repo.git.conflicts().unwrap().is_empty());
    assert!(repo.sh(&["status", "--porcelain"]).trim().is_empty());
    repo.git.undo(&record).unwrap();
    assert_eq!(read(repo.path(), "q.txt"), "changed\n");
}

#[test]
fn a_stash_apply_keeps_what_was_staged_before() {
    let repo = repo();
    let base: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    repo.commit_file("a.txt", &base, "base");
    write(
        repo.path(),
        "a.txt",
        &base.replace("line 18\n", "stashed 18\n"),
    );
    write(repo.path(), "new.txt", "new\n");
    let stash = repo.git.stash_push("work", true).unwrap().expect("stashed");
    write(
        repo.path(),
        "a.txt",
        &base.replace("line 2\n", "staged 2\n"),
    );
    repo.sh(&["add", "a.txt"]);

    assert_eq!(
        repo.git.stash_apply(&stash.sha).unwrap(),
        IntegrateOutcome::Completed
    );
    let lists = repo.git.changes().unwrap();
    let staged: Vec<&str> = lists.staged.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(staged, ["a.txt"]);
    assert!(read(repo.path(), "a.txt").contains("staged 2"));
    assert!(read(repo.path(), "a.txt").contains("stashed 18"));
    assert!(lists.unstaged.iter().any(|file| file.path == "new.txt"));
    assert!(!lists.staged.iter().any(|file| file.path == "new.txt"));
}

#[test]
fn discard_all_leaves_merge_conflicts_to_the_merge_view() {
    let repo = diverged();
    repo.git.merge("feature").unwrap();
    assert_eq!(conflicted_files(&repo).len(), 1);
    let _ = repo.git.discard_all();
    assert_eq!(conflicted_files(&repo).len(), 1);
    assert!(repo.git.changes().unwrap().unstaged.is_empty());
}
