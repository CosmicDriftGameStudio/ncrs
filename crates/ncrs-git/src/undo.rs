use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::hash::{Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cli::Git;
use crate::ActionError;

const KEPT_BACKUP_FOLDERS: usize = 10;
/// The width of the zero-padded nanosecond stamp that names a backup folder.
const BACKUP_NAME_DIGITS: usize = 30;

/// What the toolbar names for the undo; the view turns it into its own text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoSummary {
    Stage { files: usize },
    Unstage { files: usize },
    Discard { files: usize },
    Commit { title: String },
    DeleteBranch { name: String },
    DeleteBranches { count: usize },
    Ignore { pattern: String },
    CreateTag { name: String },
    CherryPick { title: String },
    Revert { title: String },
    Reset { branch: String, sha: String },
    CleanUp { branches: usize },
}

/// The last local action and how to take it back. Held by the caller (in memory
/// only); `Git::undo` checks that nothing newer would be lost before it acts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoRecord {
    pub summary: UndoSummary,
    /// English text for a tooltip when the view has no translation for the summary.
    pub description: String,
    pub action: UndoAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoAction {
    /// The index as a tree before and after the action.
    Index {
        before: String,
        after: String,
    },
    ResetCommit {
        new_head: String,
        previous_head: String,
    },
    /// A cherry-pick or revert: its changes go too, local changes made since stay.
    ResetPick {
        new_head: String,
        previous_head: String,
    },
    RestoreFiles {
        saved: Vec<SavedFile>,
    },
    /// Deleted branches, one or several, with the upstream they tracked.
    RecreateBranches(Vec<RecreatedBranch>),
    DeleteTag {
        name: String,
        sha: String,
    },
    /// A reset of the checked-out branch. The index trees are `None` while the
    /// index had conflicts (no tree can be written then).
    ResetBranch {
        previous_head: String,
        new_head: String,
        index_before: Option<String>,
        index_after: Option<String>,
        /// What a hard reset would have thrown away; empty for soft and mixed.
        saved: Vec<SavedFile>,
        hard: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecreatedBranch {
    pub name: String,
    pub sha: String,
    /// The full name of the tracked ref, set again when it still exists.
    pub upstream: Option<String>,
}

/// A file as the discard found it, kept under `.git/ncrs-undo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFile {
    pub path: String,
    /// The copy of the content; `None` when the file did not exist (a deleted file).
    pub backup: Option<PathBuf>,
    /// Where the file pointed when it was a symlink: the link is kept as a link, never as a copy
    /// of what it points at.
    pub link: Option<PathBuf>,
    /// Hash of the working copy right after the discard, `None` when it is gone.
    pub after_hash: Option<u64>,
}

fn hash_of_file(path: &Path) -> Option<u64> {
    let found = fs::symlink_metadata(path).ok()?;
    let mut hasher = DefaultHasher::new();
    if found.is_symlink() {
        fs::read_link(path).ok()?.hash(&mut hasher);
    } else if found.is_file() {
        fs::read(path).ok()?.hash(&mut hasher);
    } else {
        return None;
    }
    Some(hasher.finish())
}

#[cfg(unix)]
fn make_symlink(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn make_symlink(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, at)
}

fn io_error(cause: std::io::Error) -> ActionError {
    ActionError::Io(cause.to_string())
}

impl Git {
    /// The index as a tree, `None` while there are conflicts (no tree can be written).
    pub(crate) fn index_tree(&self) -> Option<String> {
        self.try_text(&["write-tree"])
            .filter(|tree| !tree.is_empty())
    }

    /// Runs `change` and records how to take back what it did to the index.
    pub(crate) fn recording_index(
        &self,
        summary: UndoSummary,
        description: String,
        change: impl FnOnce() -> Result<(), ActionError>,
    ) -> Result<Option<UndoRecord>, ActionError> {
        let before = self.index_tree();
        change()?;
        let after = self.index_tree();
        Ok(before
            .zip(after)
            .filter(|(old_tree, new_tree)| old_tree != new_tree)
            .map(|(old_tree, new_tree)| UndoRecord {
                summary,
                description,
                action: UndoAction::Index {
                    before: old_tree,
                    after: new_tree,
                },
            }))
    }

    /// Copies the working files that a discard is about to lose.
    pub(crate) fn save_files(&self, paths: &[String]) -> Result<Vec<SavedFile>, ActionError> {
        let folder = self.new_backup_folder()?;
        let mut saved = Vec::new();
        for (number, path) in paths.iter().enumerate() {
            let source = self.root().join(path);
            let found = found_inside(self.root(), path);
            let link = match &found {
                Some(entry) if entry.is_symlink() => {
                    Some(fs::read_link(&source).map_err(io_error)?)
                }
                _ => None,
            };
            let backup = if found.is_some_and(|entry| entry.is_file()) {
                let target = folder.join(number.to_string());
                fs::copy(&source, &target).map_err(io_error)?;
                Some(target)
            } else {
                None
            };
            saved.push(SavedFile {
                path: path.clone(),
                backup,
                link,
                after_hash: None,
            });
        }
        Ok(saved)
    }

    pub(crate) fn mark_discarded(&self, saved: &mut [SavedFile]) {
        for file in saved {
            file.after_hash = hash_of_file(&self.root().join(&file.path));
        }
    }

    fn new_backup_folder(&self) -> Result<PathBuf, ActionError> {
        let parent = self.git_dir()?.join("ncrs-undo");
        match fs::symlink_metadata(&parent) {
            Ok(found) if found.is_dir() => {}
            Ok(_) => {
                return Err(ActionError::Io(
                    "the undo folder in .git is not a plain folder".to_string(),
                ))
            }
            Err(_) => fs::create_dir_all(&parent).map_err(io_error)?,
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let folder = parent.join(format!("{nanos:030}"));
        fs::create_dir_all(&folder).map_err(io_error)?;
        prune_backups(&parent);
        Ok(folder)
    }

    fn undo_commit(
        &self,
        new_head: &str,
        previous_head: &str,
        reset_flag: &str,
    ) -> Result<(), ActionError> {
        if self.head_sha().as_deref() != Some(new_head) {
            return Err(ActionError::UndoNotSafe(
                "HEAD moved since the commit".to_string(),
            ));
        }
        if !self
            .text(&["branch", "-r", "--contains", new_head])?
            .is_empty()
        {
            return Err(ActionError::UndoNotSafe(
                "the commit is already pushed".to_string(),
            ));
        }
        self.ok(&["reset", reset_flag, previous_head])?;
        Ok(())
    }

    /// Takes the last local action back, or says why that is not safe.
    pub fn undo(&self, record: &UndoRecord) -> Result<(), ActionError> {
        match &record.action {
            UndoAction::Index { before, after } => {
                if self.index_tree().as_deref() != Some(after.as_str()) {
                    return Err(ActionError::UndoNotSafe(
                        "the index changed since".to_string(),
                    ));
                }
                self.ok(&["read-tree", before])?;
                Ok(())
            }
            UndoAction::ResetCommit {
                new_head,
                previous_head,
            } => self.undo_commit(new_head, previous_head, "--soft"),
            UndoAction::ResetPick {
                new_head,
                previous_head,
            } => self.undo_commit(new_head, previous_head, "--keep"),
            UndoAction::RestoreFiles { saved } => {
                self.check_saved(saved)?;
                self.check_folders_in_the_way(saved)?;
                self.restore_discarded(saved)
            }
            UndoAction::RecreateBranches(branches) => self.recreate_branches(branches),
            UndoAction::DeleteTag { name, sha } => {
                let current =
                    self.try_text(&["rev-parse", "--verify", "-q", &format!("refs/tags/{name}")]);
                if current.as_deref() != Some(sha.as_str()) {
                    return Err(ActionError::UndoNotSafe(format!(
                        "tag {name} was moved or removed since"
                    )));
                }
                self.ok(&["tag", "-d", "--", name])?;
                Ok(())
            }
            UndoAction::ResetBranch {
                previous_head,
                new_head,
                index_before,
                index_after,
                saved,
                hard,
            } => self.undo_reset(
                previous_head,
                new_head,
                index_before,
                index_after,
                saved,
                *hard,
            ),
        }
    }

    fn recreate_branches(&self, branches: &[RecreatedBranch]) -> Result<(), ActionError> {
        for branch in branches {
            if self
                .try_text(&[
                    "rev-parse",
                    "--verify",
                    "-q",
                    &format!("refs/heads/{}", branch.name),
                ])
                .is_some()
            {
                return Err(ActionError::UndoNotSafe(format!(
                    "branch {} exists again",
                    branch.name
                )));
            }
        }
        for branch in branches {
            self.ok(&["branch", "--", &branch.name, &branch.sha])?;
            if let Some(upstream) = &branch.upstream {
                let known = self
                    .try_text(&["rev-parse", "--verify", "-q", upstream])
                    .is_some();
                if known {
                    self.ok(&[
                        "branch",
                        &format!("--set-upstream-to={upstream}"),
                        &branch.name,
                    ])?;
                }
            }
        }
        Ok(())
    }

    fn undo_reset(
        &self,
        previous_head: &str,
        new_head: &str,
        index_before: &Option<String>,
        index_after: &Option<String>,
        saved: &[SavedFile],
        hard: bool,
    ) -> Result<(), ActionError> {
        if self.head_sha().as_deref() != Some(new_head) {
            return Err(ActionError::UndoNotSafe(
                "HEAD moved since the reset".to_string(),
            ));
        }
        if index_after.is_some() && self.index_tree() != *index_after {
            return Err(ActionError::UndoNotSafe(
                "the index changed since".to_string(),
            ));
        }
        if hard {
            let changed = self.text(&["status", "--porcelain=v1", "--untracked-files=no"])?;
            if !changed.is_empty() {
                return Err(ActionError::UndoNotSafe(
                    "tracked files changed since the reset".to_string(),
                ));
            }
            self.check_saved(saved)?;
            if let Some(path) = self.untracked_in_the_way(previous_head)?.first() {
                return Err(ActionError::UndoNotSafe(format!(
                    "{path} was created since the reset"
                )));
            }
            self.ok(&["reset", "--hard", previous_head])?;
        } else {
            self.ok(&["reset", "--soft", previous_head])?;
        }
        if let Some(tree) = index_before {
            self.ok(&["read-tree", tree])?;
        }
        self.apply_saved(saved)
    }

    /// The files a hard reset is about to lose, saved as `save_files` does.
    /// Together with what lies where the reset to `target` writes a tracked
    /// file: a folder cannot be saved, so it stops the reset.
    pub(crate) fn save_changed_tracked(&self, target: &str) -> Result<Vec<SavedFile>, ActionError> {
        let output = self.ok(&["diff", "--name-only", "-z", "HEAD", "--"])?;
        let mut paths = raw_paths(&output)
            .map(|raw| utf8_path(raw).map(str::to_string))
            .collect::<Result<Vec<String>, ActionError>>()?;
        for path in self.untracked_in_the_way(target)? {
            let is_folder =
                fs::symlink_metadata(self.root().join(&path)).is_ok_and(|found| found.is_dir());
            if is_folder {
                return Err(ActionError::Io(format!(
                    "{path} is a folder the reset would replace"
                )));
            }
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        for path in &paths {
            refuse_symlinks(self.root(), path)?;
        }
        self.save_files(&paths)
    }

    /// Paths with something on the disk that the index does not track and
    /// `target` does, or that stand where `target` needs a folder.
    pub(crate) fn untracked_in_the_way(&self, target: &str) -> Result<Vec<String>, ActionError> {
        let in_target = self.ok(&["ls-tree", "-r", "-z", "--name-only", target, "--"])?;
        let listed = self.ok(&["ls-files", "-z"])?;
        let in_index: HashSet<&[u8]> = raw_paths(&listed).collect();
        let mut found = BTreeSet::new();
        for raw in raw_paths(&in_target).filter(|raw| !in_index.contains(raw)) {
            found.extend(self.thing_at_or_above(utf8_path(raw)?, &in_index));
        }
        Ok(found.into_iter().collect())
    }

    /// `path` if something is there, else the first untracked non-folder on the
    /// way to it.
    fn thing_at_or_above(&self, path: &str, in_index: &HashSet<&[u8]>) -> Option<String> {
        let mut current = self.root().to_path_buf();
        let mut prefix = String::new();
        let parts: Vec<&str> = path.split('/').collect();
        for (place, part) in parts.iter().enumerate() {
            current.push(part);
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            let here = fs::symlink_metadata(&current).ok()?;
            if place + 1 == parts.len() {
                return Some(prefix);
            }
            if !here.is_dir() {
                return (!in_index.contains(prefix.as_bytes())).then_some(prefix);
            }
        }
        None
    }

    fn check_saved(&self, saved: &[SavedFile]) -> Result<(), ActionError> {
        for file in saved {
            if let Some(parent) = Path::new(&file.path).parent().and_then(Path::to_str) {
                refuse_symlinks(self.root(), parent)?;
            }
            if hash_of_file(&self.root().join(&file.path)) != file.after_hash {
                return Err(ActionError::UndoNotSafe(format!(
                    "{} changed since the discard",
                    file.path
                )));
            }
        }
        Ok(())
    }

    /// A folder that stands where a file or link comes back goes only when
    /// the restore itself empties it.
    fn check_folders_in_the_way(&self, saved: &[SavedFile]) -> Result<(), ActionError> {
        let removed: HashSet<&str> = saved
            .iter()
            .filter(|file| file.backup.is_none() && file.link.is_none())
            .map(|file| file.path.as_str())
            .collect();
        let blocked = saved.iter().find(|file| {
            (file.backup.is_some() || file.link.is_some())
                && found_inside(self.root(), &file.path).is_some_and(|found| found.is_dir())
                && !holds_only(self.root(), &file.path, &removed)
        });
        match blocked {
            Some(file) => Err(ActionError::UndoNotSafe(format!(
                "{} is a folder with new files now",
                file.path
            ))),
            None => Ok(()),
        }
    }

    /// Takes a discard back in the reverse of its order: what it wrote goes first,
    /// with the folders that empties, so that a link or file can stand there again.
    fn restore_discarded(&self, saved: &[SavedFile]) -> Result<(), ActionError> {
        for file in saved.iter().rev() {
            let found = found_inside(self.root(), &file.path);
            if file.backup.is_none() && file.link.is_none() {
                if found.is_some_and(|there| there.is_file() || there.is_symlink()) {
                    self.remove_untracked(&file.path)?;
                }
                continue;
            }
            if found.is_some_and(|there| there.is_dir()) {
                // Only goes when empty; anything left in it makes the restore fail below.
                let _ = fs::remove_dir(self.root().join(&file.path));
            }
            self.apply_saved(std::slice::from_ref(file))?;
        }
        Ok(())
    }

    /// Brings back every file that no longer is as it was saved, going on where
    /// one fails; returns those that did not come back.
    pub(crate) fn restore_where_changed(&self, saved: Vec<SavedFile>) -> Vec<SavedFile> {
        let mut lost: Vec<SavedFile> = saved
            .into_iter()
            .rev()
            .filter(|file| !self.is_as_saved(file) && !self.restore_one(file))
            .collect();
        lost.reverse();
        lost
    }

    fn restore_one(&self, file: &SavedFile) -> bool {
        let parent = Path::new(&file.path).parent().and_then(Path::to_str);
        parent.is_none_or(|folder| refuse_symlinks(self.root(), folder).is_ok())
            && self.restore_discarded(std::slice::from_ref(file)).is_ok()
            && self.is_as_saved(file)
    }

    fn is_as_saved(&self, file: &SavedFile) -> bool {
        let target = self.root().join(&file.path);
        let found = found_inside(self.root(), &file.path);
        if let Some(link) = &file.link {
            return found.is_some() && fs::read_link(&target).is_ok_and(|now| now == *link);
        }
        match &file.backup {
            Some(backup) => found.is_some_and(|now| {
                now.is_file()
                    && fs::metadata(backup)
                        .is_ok_and(|kept| kept.permissions() == now.permissions())
                    && hash_of_file(&target) == hash_of_file(backup)
            }),
            None => !found.is_some_and(|now| now.is_file() || now.is_symlink()),
        }
    }

    fn apply_saved(&self, saved: &[SavedFile]) -> Result<(), ActionError> {
        for file in saved {
            let target = self.root().join(&file.path);
            if let Some(link) = &file.link {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(io_error)?;
                }
                clear_for_restore(&target, true)?;
                make_symlink(link, &target).map_err(io_error)?;
                continue;
            }
            match &file.backup {
                Some(backup) => {
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent).map_err(io_error)?;
                    }
                    clear_for_restore(&target, false)?;
                    fs::copy(backup, &target).map_err(io_error)?;
                }
                None => {
                    let is_there = fs::symlink_metadata(&target)
                        .is_ok_and(|found| found.is_file() || found.is_symlink());
                    if is_there {
                        fs::remove_file(&target).map_err(io_error)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// What is at `path` in the working copy; nothing where the way there leads
/// through a link, since that is not a file of the working copy.
pub fn found_inside(root: &Path, path: &str) -> Option<fs::Metadata> {
    let parent = Path::new(path).parent().and_then(Path::to_str);
    if parent.is_some_and(|folder| refuse_symlinks(root, folder).is_err()) {
        return None;
    }
    fs::symlink_metadata(root.join(path)).ok()
}

/// Whether everything in the folder `path` that is not itself a folder is in `known`.
pub fn holds_only(root: &Path, path: &str, known: &HashSet<&str>) -> bool {
    let Ok(entries) = fs::read_dir(root.join(path)) else {
        return false;
    };
    entries.into_iter().all(|entry| {
        entry.is_ok_and(|child| {
            child.file_name().to_str().is_some_and(|name| {
                let below = format!("{}/{name}", path.trim_end_matches('/'));
                match child.file_type() {
                    Ok(kind) if kind.is_dir() => holds_only(root, &below, known),
                    Ok(_) => known.contains(below.as_str()),
                    Err(_) => false,
                }
            })
        })
    })
}

/// Makes room for the saved content: a copy must not write through a link that took the place,
/// and a link cannot be created over a file. A folder in the way is never removed.
fn clear_for_restore(target: &Path, replace_files: bool) -> Result<(), ActionError> {
    let Ok(found) = fs::symlink_metadata(target) else {
        return Ok(());
    };
    if found.is_dir() {
        return Err(ActionError::UndoNotSafe(format!(
            "{} is a folder now",
            target.display()
        )));
    }
    if found.is_symlink() || replace_files {
        fs::remove_file(target).map_err(io_error)?;
    }
    Ok(())
}

/// The paths of a `-z` listing as git wrote them.
fn raw_paths(output: &crate::cli::Output) -> impl Iterator<Item = &[u8]> {
    output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
}

/// A name that is not UTF-8 would be looked up under another name and so not be saved.
fn utf8_path(raw: &[u8]) -> Result<&str, ActionError> {
    std::str::from_utf8(raw).map_err(|_not_utf8| {
        ActionError::Io(format!(
            "{} is not a UTF-8 name and cannot be saved before the reset",
            String::from_utf8_lossy(raw)
        ))
    })
}

/// Refuses a path that is, or runs through, a symlink inside `root`: a write
/// or a read there would leave the working copy.
pub fn refuse_symlinks(root: &Path, relative: &str) -> Result<(), ActionError> {
    let mut current = root.to_path_buf();
    for part in Path::new(relative).components() {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(found) if found.file_type().is_symlink() => {
                return Err(ActionError::Io(format!(
                    "{relative} is or runs through a symlink"
                )))
            }
            Ok(_) => {}
            Err(_) => return Ok(()),
        }
    }
    Ok(())
}

fn is_backup_folder_name(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|text| {
        text.len() == BACKUP_NAME_DIGITS && text.bytes().all(|b| b.is_ascii_digit())
    })
}

fn prune_backups(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_dir())
                && is_backup_folder_name(&entry.file_name())
        })
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    let surplus = folders.len().saturating_sub(KEPT_BACKUP_FOLDERS);
    for old in folders.into_iter().take(surplus) {
        let _ = fs::remove_dir_all(old);
    }
}
