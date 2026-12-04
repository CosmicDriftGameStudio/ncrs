use crate::cli::Git;
use crate::refname::plain_ref;
use crate::undo::{RecreatedBranch, UndoAction, UndoRecord, UndoSummary};
use crate::ActionError;

/// What deleting several local branches did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedBranches {
    /// Brings all the deleted branches back; `None` where none was deleted.
    pub undo: Option<UndoRecord>,
    /// The branches git refused to delete because they are not merged.
    pub unmerged: Vec<String>,
    /// The first failure that was not about a branch being unmerged.
    pub failure: Option<ActionError>,
}

impl Git {
    /// Creates `name` at `from` (a branch, tag or sha), and switches to it when `checkout`.
    pub fn create_branch(&self, name: &str, from: &str, checkout: bool) -> Result<(), ActionError> {
        self.check_branch_name(name)?;
        let start = plain_ref(from)?;
        if checkout {
            self.ok(&["checkout", "-b", name, start])?;
        } else {
            self.ok(&["branch", "--", name, start])?;
        }
        Ok(())
    }

    pub fn checkout(&self, branch: &str) -> Result<(), ActionError> {
        self.refuse_unsafe_checkout()?;
        self.ok(&[self.checkout_args(), &[plain_ref(branch)?, "--"]].concat())?;
        Ok(())
    }

    /// `remote_branch` is `origin/feature`: makes a local `feature` that tracks it.
    pub fn checkout_remote_branch(&self, remote_branch: &str) -> Result<(), ActionError> {
        self.refuse_unsafe_checkout()?;
        self.ok(&[
            self.checkout_args(),
            &["--track", plain_ref(remote_branch)?],
        ]
        .concat())?;
        Ok(())
    }

    /// Without `--quiet` git looks into every submodule for changes, which
    /// runs the filters of the submodule's own config.
    fn checkout_args(&self) -> &'static [&'static str] {
        if self.is_unattended() {
            &["checkout", "--quiet"]
        } else {
            &["checkout"]
        }
    }

    pub fn rename_branch(&self, old: &str, new: &str) -> Result<(), ActionError> {
        self.check_branch_name(new)?;
        self.ok(&["branch", "-m", "--", plain_ref(old)?, new])?;
        Ok(())
    }

    /// Deletes a local branch. Not merged and not `force`: `BranchNotMerged`.
    pub fn delete_branch(&self, name: &str, force: bool) -> Result<UndoRecord, ActionError> {
        plain_ref(name)?;
        let sha = self.text(&["rev-parse", "--verify", &format!("refs/heads/{name}")])?;
        let output = self.run(
            &["branch", if force { "-D" } else { "-d" }, "--", name],
            None,
        )?;
        if !output.success {
            let text = output.combined();
            return Err(if text.contains("not fully merged") {
                ActionError::BranchNotMerged {
                    branch: name.to_string(),
                }
            } else {
                ActionError::Other { git_output: text }
            });
        }
        Ok(UndoRecord {
            summary: UndoSummary::DeleteBranch {
                name: name.to_string(),
            },
            description: format!("Delete branch {name}"),
            action: UndoAction::RecreateBranch {
                name: name.to_string(),
                sha,
            },
        })
    }

    /// Deletes each branch, `-d` or with `force` `-D`, and goes on where one fails:
    /// the undo holds the tip of every branch that went. `earlier` is the undo of
    /// a first go at the same branches: its branches are brought back by this undo too.
    pub fn delete_branches(
        &self,
        names: &[String],
        force: bool,
        earlier: Option<&UndoRecord>,
    ) -> DeletedBranches {
        let mut gone: Vec<RecreatedBranch> = Vec::new();
        if let Some(record) = earlier {
            match &record.action {
                UndoAction::RecreateBranches(before) => gone.extend(before.iter().cloned()),
                UndoAction::RecreateBranch { name, sha } => gone.push(RecreatedBranch {
                    name: name.clone(),
                    sha: sha.clone(),
                    upstream: None,
                }),
                _ => {}
            }
        }
        let mut unmerged = Vec::new();
        let mut failure = None;
        for name in names {
            match self.delete_branch(name, force) {
                Ok(record) => {
                    if let UndoAction::RecreateBranch { name: deleted, sha } = record.action {
                        gone.push(RecreatedBranch {
                            name: deleted,
                            sha,
                            upstream: None,
                        });
                    }
                }
                Err(ActionError::BranchNotMerged { branch }) => unmerged.push(branch),
                Err(other) => {
                    failure.get_or_insert(other);
                }
            }
        }
        let summary = match gone.as_slice() {
            [] => None,
            [only] => Some(UndoSummary::DeleteBranch {
                name: only.name.clone(),
            }),
            many => Some(UndoSummary::DeleteBranches { count: many.len() }),
        };
        let undo = summary.map(|undo_summary| UndoRecord {
            summary: undo_summary,
            description: format!("Delete {} branch(es)", gone.len()),
            action: UndoAction::RecreateBranches(gone),
        });
        DeletedBranches {
            undo,
            unmerged,
            failure,
        }
    }

    /// Switches to the default branch (what `origin/HEAD` names, else main or master),
    /// making a local branch that tracks origin first when there is none yet.
    /// Returns its name.
    pub fn switch_to_default(&self) -> Result<String, ActionError> {
        let repository =
            crate::repo_access::open(self.root()).map_err(|cause| ActionError::Other {
                git_output: cause.to_string(),
            })?;
        let found =
            crate::repo_access::default_branch(&repository).ok_or_else(|| ActionError::Other {
                git_output: "there is no default branch here".to_string(),
            })?;
        if found.local_tip.is_some() {
            self.checkout(&found.name)?;
        } else {
            self.checkout_remote_branch(&format!("origin/{}", found.name))?;
        }
        Ok(found.name)
    }
}
