use std::collections::HashSet;

use crate::cli::Git;
use crate::integrate::IntegrateOutcome;
use crate::ActionError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StashEntry {
    /// The stash commit: the address that stays valid when the list shifts.
    pub sha: String,
    pub message: String,
}

const FIELD_SEPARATOR: char = '\u{1f}';

impl Git {
    pub fn stashes(&self) -> Result<Vec<StashEntry>, ActionError> {
        let format = format!("--format=%H{FIELD_SEPARATOR}%gs");
        let listing = self.text(&["stash", "list", &format])?;
        Ok(listing
            .lines()
            .filter_map(|line| {
                let (sha, message) = line.split_once(FIELD_SEPARATOR)?;
                Some(StashEntry {
                    sha: sha.to_string(),
                    message: message.to_string(),
                })
            })
            .collect())
    }

    /// Stashes the working changes (and the untracked files when asked). `None`
    /// when there was nothing to stash.
    pub fn stash_push(
        &self,
        message: &str,
        include_untracked: bool,
    ) -> Result<Option<StashEntry>, ActionError> {
        let before = self.stashes()?.first().map(|entry| entry.sha.clone());
        let mut args = vec!["stash", "push", "--message", message];
        if include_untracked {
            args.push("--include-untracked");
        }
        self.ok(&args)?;
        Ok(self
            .stashes()?
            .into_iter()
            .next()
            .filter(|entry| Some(&entry.sha) != before.as_ref()))
    }

    /// Stashes the local changes, untracked files included, and switches to
    /// `branch`. A switch that fails puts them back, or says that they are stashed.
    pub fn stash_and_checkout(
        &self,
        message: &str,
        branch: &str,
        remote: bool,
    ) -> Result<(), ActionError> {
        let before = (self.current_branch(), self.head_sha());
        let newest = |git: &Self| Ok::<_, ActionError>(git.stashes()?.into_iter().next());
        let kept_before = newest(self)?.map(|entry| entry.sha);
        let stashed = match self.stash_push(message, true) {
            Ok(stashed) => stashed,
            Err(cause) => {
                // git saves first and cleans up after: a file it cannot delete
                // fails the command when the others are already gone.
                let made = newest(self)
                    .ok()
                    .flatten()
                    .is_some_and(|entry| Some(entry.sha) != kept_before);
                return Err(if made {
                    ActionError::StashKept {
                        cause: Box::new(cause),
                        stash: message.to_owned(),
                    }
                } else {
                    cause
                });
            }
        };
        let switched = if remote {
            self.checkout_remote_branch(branch)
        } else {
            self.checkout(branch)
        };
        let Err(cause) = switched else {
            return Ok(());
        };
        let Some(entry) = stashed else {
            return Err(cause);
        };
        let why = Box::new(cause);
        // A failing hook reports an error after git has switched: the changes
        // belong to the branch they were made on, so they stay in the stash.
        let stayed = (self.current_branch(), self.head_sha()) == before;
        if stayed
            && self
                .ok(&["stash", "apply", "--index", "--quiet", &entry.sha])
                .is_ok()
        {
            // A drop that fails only leaves a second copy in the stash list.
            let _ = self.stash_drop(&entry.sha);
            return Err(ActionError::SwitchRolledBack { cause: why });
        }
        Err(ActionError::StashKept {
            cause: why,
            stash: message.to_owned(),
        })
    }

    /// Applies the stash and keeps it. Conflicts come back as an outcome and the stash stays.
    pub fn stash_apply(&self, sha: &str) -> Result<IntegrateOutcome, ActionError> {
        self.stash_position(sha)?;
        // The reset below would wipe the conflict stages or the staged resolution of a
        // merge, rebase or cherry-pick that is still open; git itself refuses such an apply.
        let open_conflicts = self.conflicts()?.len();
        if open_conflicts > 0 {
            return Err(ActionError::UnresolvedConflicts {
                count: open_conflicts,
            });
        }
        if let Some(integration) = self.integration_in_progress() {
            return Err(ActionError::Other {
                git_output: format!("finish the {integration:?} before applying a stash"),
            });
        }
        let parent = format!("{sha}^1");
        let tracked_paths =
            self.text(&["diff", "--no-renames", "--name-only", "-z", &parent, sha])?;
        // What the person staged before stays staged: the reset below is for what the stash adds.
        let staged_before: HashSet<String> = self
            .porcelain()?
            .into_iter()
            .filter(|entry| entry.index != ' ' && !entry.is_untracked())
            .map(|entry| entry.path)
            .collect();
        let output = self.run(&["stash", "apply", sha], None)?;
        let outcome = self.finished_integration(&output)?;
        // git stages what the stash adds and its conflict-free parts. ncrs puts a stash
        // into the working copy only, so "Discard all" takes it back completely.
        let paths: Vec<&str> = tracked_paths
            .split('\0')
            .filter(|path| !path.is_empty() && !staged_before.contains(*path))
            .collect();
        if !paths.is_empty() {
            // Over stdin: a large stash would exceed the argument limit of the command line.
            let list = paths.join("\0");
            self.ok_with_input(
                &[
                    "reset",
                    "-q",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ],
                Some(list.as_bytes()),
            )?;
        }
        Ok(outcome)
    }

    /// Applies the stash and drops it, unless the apply stopped on conflicts.
    pub fn stash_pop(&self, sha: &str) -> Result<IntegrateOutcome, ActionError> {
        let outcome = self.stash_apply(sha)?;
        if outcome == IntegrateOutcome::Completed {
            self.stash_drop(sha)?;
        }
        Ok(outcome)
    }

    pub fn stash_drop(&self, sha: &str) -> Result<(), ActionError> {
        let position = self.stash_position(sha)?;
        self.ok(&["stash", "drop", &format!("stash@{{{position}}}")])?;
        Ok(())
    }

    /// Where the stash is in the list right now.
    fn stash_position(&self, sha: &str) -> Result<usize, ActionError> {
        self.stashes()?
            .iter()
            .position(|entry| entry.sha == sha)
            .ok_or_else(|| ActionError::Other {
                git_output: format!("stash {sha} no longer exists"),
            })
    }
}
