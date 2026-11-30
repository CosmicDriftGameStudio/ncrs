use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::detail::{changed_files, ChangedFile};
use crate::diff::{blob_at, diff_bytes, FileDiff};
use crate::repo_access::{open, parse_id};
use crate::status::check_stop;
use crate::GitError;

/// The trees of a stash: its first parent (HEAD when it was made), the stash
/// itself, and the untracked files, which live in the third parent.
struct StashTrees<'r> {
    base: gix::Tree<'r>,
    stash: gix::Tree<'r>,
    untracked: Option<gix::Tree<'r>>,
}

fn trees_of<'r>(repository: &'r gix::Repository, sha: &str) -> Result<StashTrees<'r>, GitError> {
    let commit = repository
        .find_commit(parse_id(sha)?)
        .map_err(GitError::read)?;
    let parents: Vec<gix::ObjectId> = commit.parent_ids().map(|parent| parent.detach()).collect();
    let tree_of_parent = |position: usize| -> Result<Option<gix::Tree<'r>>, GitError> {
        parents
            .get(position)
            .map(|parent| {
                repository
                    .find_commit(*parent)
                    .and_then(|found| found.tree())
                    .map_err(GitError::read)
            })
            .transpose()
    };
    Ok(StashTrees {
        base: tree_of_parent(0)?.unwrap_or_else(|| repository.empty_tree()),
        stash: commit.tree().map_err(GitError::read)?,
        untracked: tree_of_parent(2)?,
    })
}

/// The files a stash holds: the tracked changes against the commit it was made
/// on, then the untracked files (`untracked`), by path.
pub fn stash_files(
    root: &Path,
    sha: &str,
    stop: &Arc<AtomicBool>,
) -> Result<Vec<ChangedFile>, GitError> {
    check_stop(stop)?;
    let repository = open(root)?;
    let trees = trees_of(&repository, sha)?;
    let mut files = changed_files(&repository, &trees.base, &trees.stash, stop)?;
    if let Some(untracked) = &trees.untracked {
        let empty = repository.empty_tree();
        for mut file in changed_files(&repository, &empty, untracked, stop)? {
            file.untracked = true;
            files.push(file);
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// The text diff of one file of `stash_files`.
pub fn stash_diff(
    root: &Path,
    sha: &str,
    path: &str,
    old_path: Option<&str>,
    untracked: bool,
    ignore_whitespace: bool,
    stop: &Arc<AtomicBool>,
) -> Result<FileDiff, GitError> {
    check_stop(stop)?;
    let repository = open(root)?;
    let trees = trees_of(&repository, sha)?;
    let (old, new) = match (&trees.untracked, untracked) {
        (Some(tree), true) => (Vec::new(), blob_at(&repository, tree, path)),
        _ => (
            blob_at(&repository, &trees.base, old_path.unwrap_or(path)),
            blob_at(&repository, &trees.stash, path),
        ),
    };
    check_stop(stop)?;
    Ok(diff_bytes(path, &old, &new, ignore_whitespace))
}
