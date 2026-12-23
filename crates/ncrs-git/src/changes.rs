use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::Git;
use crate::detail::{ChangeKind, ChangedFile};
use crate::diff::line_counts;
use crate::undo::{found_inside, holds_only, SavedFile, UndoAction, UndoRecord, UndoSummary};
use crate::working_file::read_working_file;
use crate::ActionError;

/// One line of `git status --porcelain`, reduced to what the actions need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PorcelainEntry {
    pub index: char,
    pub worktree: char,
    pub path: String,
}

impl PorcelainEntry {
    pub fn is_untracked(&self) -> bool {
        self.index == '?' && self.worktree == '?'
    }

    pub fn is_unmerged(&self) -> bool {
        matches!(
            (self.index, self.worktree),
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D')
        )
    }

    pub fn has_unstaged_change(&self) -> bool {
        !self.is_unmerged() && !self.is_untracked() && self.worktree != ' '
    }
}

/// The changed files of a working copy, split the way the index splits them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ChangeLists {
    /// In the working copy only, untracked files included.
    pub unstaged: Vec<ChangedFile>,
    /// In the index, against HEAD.
    pub staged: Vec<ChangedFile>,
}

/// A relative path with no `..` and no `.git` component: what a status line may
/// name before the actions read, write or delete it.
fn is_path_inside_working_copy(path: &str) -> bool {
    let parsed = std::path::Path::new(path);
    !path.is_empty()
        && !parsed.is_absolute()
        && parsed.components().all(|part| match part {
            std::path::Component::Normal(name) => !name.eq_ignore_ascii_case(".git"),
            std::path::Component::CurDir => true,
            _ => false,
        })
}

/// A conflict a discard is about to resolve: its place among the targets, its
/// path and its index stages as `ls-files -u -z` lists them.
type Conflict<'a> = (usize, &'a str, Vec<u8>);

/// How a path goes back to HEAD when its working-copy changes are discarded.
#[derive(Clone, Copy)]
enum DiscardTarget {
    Tracked,
    Untracked,
    /// A conflict left by a stash apply: no merge or rebase owns it.
    Unmerged,
}

impl DiscardTarget {
    fn of(entry: &PorcelainEntry, loose_conflicts: bool) -> Self {
        if entry.is_untracked() {
            Self::Untracked
        } else if entry.is_unmerged() && loose_conflicts {
            Self::Unmerged
        } else {
            Self::Tracked
        }
    }
}

fn kind_of_letter(letter: char) -> ChangeKind {
    match letter {
        'A' | 'C' | '?' => ChangeKind::Added,
        'D' => ChangeKind::Deleted,
        'R' => ChangeKind::Renamed,
        _ => ChangeKind::Modified,
    }
}

fn changed(path: &str, kind: ChangeKind, old: &[u8], new: &[u8]) -> ChangedFile {
    counted(path, kind, line_counts(old, new))
}

/// `None` counts stand for a binary file.
fn counted(path: &str, kind: ChangeKind, counts: Option<(u32, u32)>) -> ChangedFile {
    ChangedFile {
        path: path.to_string(),
        old_path: None,
        kind,
        added: counts.map_or(0, |(added, _)| added),
        removed: counts.map_or(0, |(_, removed)| removed),
        binary: counts.is_none(),
        untracked: false,
    }
}

impl Git {
    /// The files not staged and the files staged, each with its line counts.
    /// Files in conflict during a merge or rebase are in neither: see `conflicts`.
    /// Conflicts without one (a stash applied onto a moved HEAD) count as unstaged.
    pub fn changes(&self) -> Result<ChangeLists, ActionError> {
        let mut lists = ChangeLists::default();
        let loose_conflicts = self.integration_in_progress().is_none();
        let entries = self.porcelain()?;
        // One git call each for all tracked files, not one per file.
        let staged_counts = if entries
            .iter()
            .any(|entry| !entry.is_unmerged() && entry.index != ' ' && !entry.is_untracked())
        {
            self.numstat(true)?
        } else {
            HashMap::new()
        };
        let unstaged_counts = if entries.iter().any(PorcelainEntry::has_unstaged_change) {
            self.numstat(false)?
        } else {
            HashMap::new()
        };
        // A file git lists without counts (a mode change) has none to show.
        let counts_of = |counts: &HashMap<String, Option<(u32, u32)>>, path: &str| {
            counts.get(path).copied().unwrap_or(Some((0, 0)))
        };
        for entry in entries {
            if entry.is_unmerged() && !loose_conflicts {
                continue;
            }
            let path = entry.path.as_str();
            if entry.is_unmerged() {
                let old = self.blob(&format!("HEAD:{path}")).unwrap_or_default();
                let new = read_working_file(self.root(), path).unwrap_or_default();
                lists
                    .unstaged
                    .push(changed(path, kind_of_letter(entry.worktree), &old, &new));
                continue;
            }
            if entry.index != ' ' && !entry.is_untracked() {
                lists.staged.push(counted(
                    path,
                    kind_of_letter(entry.index),
                    counts_of(&staged_counts, path),
                ));
            }
            if entry.is_untracked() {
                // Not in the index: everything in it is new.
                let new = read_working_file(self.root(), path).unwrap_or_default();
                let mut file = changed(path, kind_of_letter(entry.worktree), &[], &new);
                file.untracked = true;
                lists.unstaged.push(file);
            } else if entry.has_unstaged_change() {
                lists.unstaged.push(counted(
                    path,
                    kind_of_letter(entry.worktree),
                    counts_of(&unstaged_counts, path),
                ));
            }
        }
        lists.staged.sort_by(|a, b| a.path.cmp(&b.path));
        lists.unstaged.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(lists)
    }

    /// Line counts per path of the tracked changes, index against HEAD or working
    /// copy against index; `None` for a binary file.
    fn numstat(&self, staged: bool) -> Result<HashMap<String, Option<(u32, u32)>>, ActionError> {
        let mut args = vec!["diff", "--numstat", "-z", "--no-renames"];
        if staged {
            args.push("--cached");
        }
        if self.is_guarded() {
            args.push("--ignore-submodules=dirty");
        }
        let output = self.ok(&args)?;
        let text = String::from_utf8_lossy(&output.stdout);
        let mut counts = HashMap::new();
        for record in text.split('\0') {
            let mut fields = record.splitn(3, '\t');
            if let (Some(added), Some(removed), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            {
                let parsed = added.parse().ok().zip(removed.parse().ok());
                counts.insert(path.to_string(), parsed);
            }
        }
        Ok(counts)
    }

    pub(crate) fn porcelain(&self) -> Result<Vec<PorcelainEntry>, ActionError> {
        let mut args = vec!["status", "--porcelain=v1", "-z", "--untracked-files=all"];
        if self.is_guarded() {
            // Looking into a submodule runs the filters of its own config.
            args.push("--ignore-submodules=dirty");
        }
        let output = self.ok(&args)?;
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        let mut fields = text.split('\0');
        let mut entries = Vec::new();
        while let Some(field) = fields.next() {
            let mut chars = field.chars();
            let (Some(index), Some(worktree), Some(' ')) =
                (chars.next(), chars.next(), chars.next())
            else {
                continue;
            };
            if matches!(index, 'R' | 'C') || matches!(worktree, 'R' | 'C') {
                fields.next();
            }
            if !is_path_inside_working_copy(chars.as_str()) {
                continue;
            }
            entries.push(PorcelainEntry {
                index,
                worktree,
                path: chars.as_str().to_string(),
            });
        }
        Ok(entries)
    }

    /// Stages the files (new, changed or deleted).
    pub fn stage(&self, paths: &[&str]) -> Result<Option<UndoRecord>, ActionError> {
        self.recording_index(
            UndoSummary::Stage { files: paths.len() },
            format!("Stage {} file(s)", paths.len()),
            || {
                let mut args = vec!["add", "--all", "--"];
                args.extend_from_slice(paths);
                self.ok(&args).map(|_| ())
            },
        )
    }

    pub fn stage_all(&self) -> Result<Option<UndoRecord>, ActionError> {
        self.recording_index(
            UndoSummary::Stage { files: 0 },
            "Stage all changes".to_string(),
            || self.ok(&["add", "--all"]).map(|_| ()),
        )
    }

    pub fn unstage(&self, paths: &[&str]) -> Result<Option<UndoRecord>, ActionError> {
        self.recording_index(
            UndoSummary::Unstage { files: paths.len() },
            format!("Unstage {} file(s)", paths.len()),
            || {
                let mut args = vec!["reset", "-q", "--"];
                args.extend_from_slice(paths);
                self.ok(&args).map(|_| ())
            },
        )
    }

    pub fn unstage_all(&self) -> Result<Option<UndoRecord>, ActionError> {
        self.recording_index(
            UndoSummary::Unstage { files: 0 },
            "Unstage all changes".to_string(),
            || self.ok(&["reset", "-q"]).map(|_| ()),
        )
    }

    /// Throws away the working-copy changes of one file (staged changes stay);
    /// an untracked file is deleted. What is lost is saved first.
    pub fn discard_file(&self, path: &str) -> Result<UndoRecord, ActionError> {
        let loose_conflicts = self.integration_in_progress().is_none();
        let entries = self.porcelain()?;
        let target = entries
            .iter()
            .find(|entry| entry.path == path)
            .map_or(DiscardTarget::Tracked, |entry| {
                DiscardTarget::of(entry, loose_conflicts)
            });
        self.discard_paths(vec![(path.to_string(), target)])
    }

    /// Discards every working-copy change and deletes the untracked files.
    pub fn discard_all(&self) -> Result<UndoRecord, ActionError> {
        let loose_conflicts = self.integration_in_progress().is_none();
        let submodules = self.submodule_paths()?;
        // A submodule with changes of its own is not shown as changed, so it is not discarded.
        let is_submodule_folder = |path: &str| {
            submodules.contains(path)
                && found_inside(self.root(), path).is_some_and(|found| found.is_dir())
        };
        let targets: Vec<(String, DiscardTarget)> = self
            .porcelain()?
            .into_iter()
            .filter(|entry| entry.is_unmerged() || !is_submodule_folder(&entry.path))
            .filter(|entry| {
                entry.is_untracked()
                    || entry.has_unstaged_change()
                    || (entry.is_unmerged() && loose_conflicts)
            })
            .map(|entry| {
                let target = DiscardTarget::of(&entry, loose_conflicts);
                (entry.path, target)
            })
            .collect();
        self.discard_paths(targets)
    }

    fn discard_paths(
        &self,
        mut targets: Vec<(String, DiscardTarget)>,
    ) -> Result<UndoRecord, ActionError> {
        // Untracked first: a link, file or folder of new files that stands where a
        // tracked one belongs has to go before git writes there.
        targets.sort_by_key(|(_, target)| !matches!(target, DiscardTarget::Untracked));
        self.refuse_folders(&targets)?;
        let paths: Vec<String> = targets.iter().map(|(path, _)| path.clone()).collect();
        let mut saved = self.save_files(&paths)?;
        let mut conflicts: Vec<Conflict> = Vec::new();
        for (number, (path, target)) in targets.iter().enumerate() {
            if matches!(target, DiscardTarget::Unmerged) {
                conflicts.push((number, path, self.conflict_stages(path)?));
            }
        }
        for (done, (path, target)) in targets.iter().enumerate() {
            if let Err(cause) = self.discard_one(path, *target) {
                conflicts.retain(|(number, _, _)| *number <= done);
                return Err(self.roll_back(saved, &conflicts, cause));
            }
        }
        self.mark_discarded(&mut saved);
        Ok(discard_record(saved))
    }

    /// Refuses, before anything is gone, a discard that would delete what it cannot save.
    fn refuse_folders(&self, targets: &[(String, DiscardTarget)]) -> Result<(), ActionError> {
        let is_folder =
            |path: &str| found_inside(self.root(), path).is_some_and(|found| found.is_dir());
        // A nested repository shows as one untracked folder.
        let nested = targets
            .iter()
            .find(|(path, target)| !matches!(target, DiscardTarget::Tracked) && is_folder(path));
        if let Some((path, _)) = nested {
            return Err(ActionError::DiscardFolder { path: path.clone() });
        }
        let removed_first: HashSet<&str> = targets
            .iter()
            .filter(|(_, target)| matches!(target, DiscardTarget::Untracked))
            .map(|(path, _)| path.as_str())
            .collect();
        let mut submodules = None;
        for (path, target) in targets {
            if matches!(target, DiscardTarget::Untracked) {
                continue;
            }
            // git takes away a link or file that stands where it needs a folder.
            let in_the_way = Path::new(path)
                .ancestors()
                .skip(1)
                .filter_map(Path::to_str)
                .filter(|above| !above.is_empty() && !removed_first.contains(above))
                .find(|above| {
                    found_inside(self.root(), above).is_some_and(|found| !found.is_dir())
                });
            if let Some(above) = in_the_way {
                return Err(ActionError::DiscardWouldLose {
                    path: above.to_string(),
                });
            }
            // And a folder, with all it holds, where it needs a file.
            if is_folder(path) && !holds_only(self.root(), path, &removed_first) {
                if submodules.is_none() {
                    submodules = Some(self.submodule_paths()?);
                }
                if !submodules.iter().any(|known| known.contains(path)) {
                    return Err(ActionError::DiscardWouldLose { path: path.clone() });
                }
            }
        }
        Ok(())
    }

    fn submodule_paths(&self) -> Result<HashSet<String>, ActionError> {
        let listing = self.ok(&["ls-files", "-s", "-z"])?;
        Ok(String::from_utf8_lossy(&listing.stdout)
            .split('\0')
            .filter(|entry| entry.starts_with("160000 "))
            .filter_map(|entry| entry.split_once('\t'))
            .map(|(_, path)| path.to_string())
            .collect())
    }

    fn discard_one(&self, path: &str, target: DiscardTarget) -> Result<(), ActionError> {
        match target {
            DiscardTarget::Untracked => self.remove_untracked(path)?,
            DiscardTarget::Tracked => self.checkout_from_index(path)?,
            DiscardTarget::Unmerged => {
                self.ok(&["reset", "-q", "--", path])?;
                if self.blob(&format!("HEAD:{path}")).is_some() {
                    self.checkout_from_index(path)?;
                } else if fs::symlink_metadata(self.root().join(path)).is_ok() {
                    // Already gone: the earlier discards must still be recorded.
                    self.remove_untracked(path)?;
                }
            }
        }
        Ok(())
    }

    /// With `submodule.recurse` set, git would otherwise reset the files inside a submodule.
    fn checkout_from_index(&self, path: &str) -> Result<(), ActionError> {
        self.ok(&["checkout", "--no-recurse-submodules", "--", path])?;
        Ok(())
    }

    fn conflict_stages(&self, path: &str) -> Result<Vec<u8>, ActionError> {
        let literal = format!(":(literal){path}");
        Ok(self.ok(&["ls-files", "-u", "-z", "--", &literal])?.stdout)
    }

    /// Marks the path as in conflict again; `false` when the index does not take it.
    fn restore_conflict(&self, path: &str, stages: &[u8]) -> bool {
        let is_as_before = || {
            self.conflict_stages(path)
                .is_ok_and(|current| current == stages)
        };
        if is_as_before() {
            return true;
        }
        // Each line is "<mode> <object> <stage>\t<path>", the form `--index-info` reads.
        let Some(object) = stages.split(|byte| *byte == b' ').nth(1) else {
            return false;
        };
        // Mode 0 removes the resolved entry, which would hide the stages.
        let mut input = format!("0 {}\t{path}\0", "0".repeat(object.len())).into_bytes();
        input.extend_from_slice(stages);
        self.ok_with_input(&["update-index", "-z", "--index-info"], Some(&input))
            .is_ok()
            && is_as_before()
    }

    /// Puts back what a discard that stopped had already taken. What does not
    /// come back is named in the error, the files with an undo of their own.
    fn roll_back(
        &self,
        touched: Vec<SavedFile>,
        conflicts: &[Conflict],
        cause: ActionError,
    ) -> ActionError {
        let mut lost = self.restore_where_changed(touched);
        let unmarked: Vec<String> = conflicts
            .iter()
            .filter(|(_, path, stages)| !self.restore_conflict(path, stages))
            .map(|(_, path, _)| (*path).to_owned())
            .collect();
        if lost.is_empty() && unmarked.is_empty() {
            return ActionError::DiscardRolledBack {
                cause: Box::new(cause),
            };
        }
        self.mark_discarded(&mut lost);
        let kept_in = lost
            .iter()
            .find_map(|file| file.backup.as_deref()?.parent().map(PathBuf::from));
        let files = lost.iter().map(|file| file.path.clone()).collect();
        let undo = (!lost.is_empty()).then(|| Box::new(discard_record(lost)));
        ActionError::DiscardNotRestored {
            cause: Box::new(cause),
            files,
            conflicts: unmarked,
            kept_in,
            undo,
        }
    }

    pub(crate) fn remove_untracked(&self, path: &str) -> Result<(), ActionError> {
        let target = self.root().join(path);
        fs::remove_file(&target).map_err(|cause| ActionError::Io(cause.to_string()))?;
        let mut folder = target.parent();
        while let Some(parent) = folder {
            if parent == self.root() || fs::remove_dir(parent).is_err() {
                break;
            }
            folder = parent.parent();
        }
        Ok(())
    }
}

pub fn discard_record(saved: Vec<SavedFile>) -> UndoRecord {
    let files = saved.len();
    UndoRecord {
        summary: UndoSummary::Discard { files },
        description: format!("Discard {files} file(s)"),
        action: UndoAction::RestoreFiles { saved },
    }
}

#[cfg(test)]
mod tests {
    use super::is_path_inside_working_copy;

    #[test]
    fn paths_leaving_the_working_copy_or_naming_git_are_not_accepted() {
        for path in [
            "/etc/passwd",
            "../x",
            "a/../../x",
            ".git/config",
            "a/.git/hooks/x",
            "",
        ] {
            assert!(!is_path_inside_working_copy(path), "{path:?}");
        }
        for path in ["a.txt", "dir/sub/b.rs", ".gitignore", "x/.github/y"] {
            assert!(is_path_inside_working_copy(path), "{path:?}");
        }
    }
}
