//! What the actions ask of git: one blocking call each, run on the blocking pool.

use std::path::{Path, PathBuf};

use ncrs_git::{
    ActionError, CleanupList, CleanupPlan, CleanupReport, CommitMessage, ConflictChoice,
    DeletedBranches, DiffHunk, ForcePushPlan, Git, IntegrateOutcome, PullStrategy, ResetMode,
    UndoRecord,
};

use crate::actions::Operation;
use crate::credentials::JobToken;

/// One call to git, with everything it needs, so it can run off the UI thread
/// and be repeated.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Stage(Vec<String>),
    StageAll,
    Unstage(Vec<String>),
    UnstageAll,
    StageHunk {
        path: String,
        hunk: DiffHunk,
    },
    UnstageHunk {
        path: String,
        hunk: DiffHunk,
    },
    DiscardHunk {
        path: String,
        hunk: DiffHunk,
    },
    DiscardFile(String),
    DiscardAll,
    Commit {
        message: CommitMessage,
        amend: bool,
    },
    /// Commits, then pushes; a push that fails leaves the commit.
    CommitAndPush {
        message: CommitMessage,
        amend: bool,
    },
    Ignore {
        pattern: String,
    },
    Fetch,
    Pull(Option<PullStrategy>),
    Push,
    PushBranch(String),
    StashPush {
        message: String,
    },
    StashApply(String),
    StashPop(String),
    Undo(UndoRecord),
    CreateBranch {
        name: String,
        from: String,
        checkout: bool,
    },
    Checkout(String),
    CheckoutRemote(String),
    /// Puts the local changes on the stash, then switches to `branch`; `remote` for a remote branch.
    StashAndCheckout {
        message: String,
        branch: String,
        remote: bool,
    },
    DeleteBranch {
        name: String,
        force: bool,
    },
    /// Several local branches at once; the answer says which ones were not merged.
    DeleteBranches {
        names: Vec<String>,
        force: bool,
        /// The undo of the first go, which the undo of this one takes over.
        earlier: Option<UndoRecord>,
    },
    RenameBranch {
        from: String,
        to: String,
    },
    DeleteOnRemote {
        remote: String,
        branch: String,
        /// The tip the branch was shown with; the delete fails once it moved.
        tip: Option<String>,
    },
    StashDrop(String),
    Merge(String),
    Rebase(String),
    ResolveBlock {
        path: String,
        block: usize,
        choice: ConflictChoice,
    },
    ResolveFile {
        path: String,
        choice: ConflictChoice,
    },
    MarkResolved(String),
    ResetFile(String),
    AbortIntegration,
    ContinueIntegration,
    CheckoutDetached(String),
    CreateTag {
        name: String,
        sha: String,
    },
    CherryPick(String),
    Revert(String),
    Reset {
        mode: ResetMode,
        sha: String,
    },
    /// Reads what a force push would replace; sends nothing.
    PrepareForcePush,
    ForcePushWithLease(ForcePushPlan),
    /// Fetches without anyone asking: never prompts, never opens a window.
    BackgroundFetch,
    /// Reads the remote tips, fetches without asking for a login, and sorts what can be cleaned up.
    FetchForCleanup,
    CleanUp(CleanupPlan),
    RemoveWorktree(PathBuf),
}

/// What a job that worked leaves for the state.
#[derive(Debug, Clone, PartialEq)]
pub enum Done {
    Plain,
    /// The way back, if the action has one.
    Undoable(Option<UndoRecord>),
    Undone,
    CleanupScan {
        list: CleanupList,
        fetch_error: Option<String>,
    },
    Cleaned(CleanupReport),
    /// Some local branches were deleted; others may be unmerged or have failed.
    BranchesDeleted(DeletedBranches),
    /// A stash was applied but stopped on this many conflicting files.
    StashConflicts(usize),
    WorktreeRemoved(PathBuf),
    /// What a force push would replace, for the question.
    ForcePlan(ForcePushPlan),
    /// Commit and push: the commit is made (and undoable), the push failed.
    CommittedButNotPushed {
        undo: Option<UndoRecord>,
        error: ActionError,
    },
}

/// A job and what came of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    /// The repository the job ran in: a tab that has moved on must not take the answer.
    pub root: PathBuf,
    pub job: Job,
    pub result: Result<Done, ActionError>,
}

fn stash_done(outcome: IntegrateOutcome) -> Done {
    match outcome {
        IntegrateOutcome::Completed => Done::Plain,
        IntegrateOutcome::Conflicts(files) => Done::StashConflicts(files.len()),
    }
}

fn borrowed(paths: &[String]) -> Vec<&str> {
    paths.iter().map(String::as_str).collect()
}

/// A file whose last block was just chosen has no markers left: it counts as
/// resolved without a second press.
fn mark_when_clean(git: &Git, path: &str) -> Result<(), ActionError> {
    let clean = git
        .conflicts()?
        .iter()
        .any(|conflict| conflict.path == path && conflict.blocks.is_empty());
    if clean {
        git.mark_resolved(path)?;
    }
    Ok(())
}

impl Job {
    pub fn operation(&self) -> Operation {
        match self {
            Self::Stage(_) | Self::StageAll | Self::StageHunk { .. } => Operation::Stage,
            Self::Unstage(_) | Self::UnstageAll | Self::UnstageHunk { .. } => Operation::Unstage,
            Self::DiscardHunk { .. } | Self::DiscardFile(_) | Self::DiscardAll => {
                Operation::Discard
            }
            Self::Commit { .. } | Self::CommitAndPush { .. } => Operation::Commit,
            Self::Ignore { .. } => Operation::Stage,
            Self::Fetch | Self::BackgroundFetch | Self::FetchForCleanup => Operation::Fetch,
            Self::Pull(_) => Operation::Pull,
            Self::Push
            | Self::PushBranch(_)
            | Self::PrepareForcePush
            | Self::ForcePushWithLease(_) => Operation::Push,
            Self::StashPush { .. }
            | Self::StashApply(_)
            | Self::StashPop(_)
            | Self::StashDrop(_) => Operation::Stash,
            Self::Undo(_) => Operation::Undo,
            Self::CreateBranch { .. }
            | Self::Checkout(_)
            | Self::CheckoutRemote(_)
            | Self::StashAndCheckout { .. }
            | Self::DeleteBranch { .. }
            | Self::DeleteBranches { .. }
            | Self::RenameBranch { .. }
            | Self::DeleteOnRemote { .. }
            | Self::CleanUp(_)
            | Self::RemoveWorktree(_)
            | Self::CheckoutDetached(_)
            | Self::CreateTag { .. }
            | Self::Reset { .. } => Operation::Branch,
            Self::Merge(_)
            | Self::Rebase(_)
            | Self::CherryPick(_)
            | Self::Revert(_)
            | Self::AbortIntegration
            | Self::ContinueIntegration => Operation::Integrate,
            Self::ResolveBlock { .. }
            | Self::ResolveFile { .. }
            | Self::MarkResolved(_)
            | Self::ResetFile(_) => Operation::Conflict,
        }
    }

    pub fn run(&self, git: &Git) -> Result<Done, ActionError> {
        match self {
            Self::Stage(paths) => git.stage(&borrowed(paths)).map(Done::Undoable),
            Self::StageAll => git.stage_all().map(Done::Undoable),
            Self::Unstage(paths) => git.unstage(&borrowed(paths)).map(Done::Undoable),
            Self::UnstageAll => git.unstage_all().map(Done::Undoable),
            Self::StageHunk { path, hunk } => git.stage_hunk(path, hunk).map(Done::Undoable),
            Self::UnstageHunk { path, hunk } => git.unstage_hunk(path, hunk).map(Done::Undoable),
            Self::DiscardHunk { path, hunk } => git
                .discard_hunk(path, hunk)
                .map(|record| Done::Undoable(Some(record))),
            Self::DiscardFile(path) => git
                .discard_file(path)
                .map(|record| Done::Undoable(Some(record))),
            Self::DiscardAll => git.discard_all().map(|record| Done::Undoable(Some(record))),
            Self::Commit {
                message,
                amend: true,
            } => {
                let changed = (!message.title.trim().is_empty()).then_some(message);
                git.amend(changed).map(|()| Done::Plain)
            }
            Self::Commit {
                message,
                amend: false,
            } => git.commit(message).map(Done::Undoable),
            Self::CommitAndPush { message, amend } => {
                let committed = Self::Commit {
                    message: message.clone(),
                    amend: *amend,
                }
                .run(git)?;
                match git.push() {
                    Ok(()) => Ok(committed),
                    Err(error) => Ok(Done::CommittedButNotPushed {
                        undo: match committed {
                            Done::Undoable(record) => record,
                            _ => None,
                        },
                        error,
                    }),
                }
            }
            Self::Ignore { pattern } => git.ignore_pattern(pattern).map(Done::Undoable),
            Self::Fetch => git.fetch(None).map(|()| Done::Plain),
            // A repository whose own config names programs is only fetched
            // when the user asks: the unattended fetch fails, and nobody shows that error.
            Self::BackgroundFetch => git.fetch(None).map(|()| Done::Plain),
            Self::FetchForCleanup => crate::cleanup::scan(git),
            Self::CleanUp(plan) => git.clean_up(plan).map(Done::Cleaned),
            Self::RemoveWorktree(path) => git
                .remove_worktree(path)
                .map(|()| Done::WorktreeRemoved(path.clone())),
            Self::PrepareForcePush => git.prepare_force_push().map(Done::ForcePlan),
            Self::ForcePushWithLease(plan) => git.force_push_with_lease(plan).map(|()| Done::Plain),
            Self::Pull(strategy) => git.pull(*strategy).map(|_| Done::Plain),
            Self::Push => git.push().map(|()| Done::Plain),
            Self::PushBranch(name) => git.push_branch(name, None).map(|()| Done::Plain),
            Self::StashPush { message } => git.stash_push(message, true).map(|_| Done::Plain),
            Self::StashApply(sha) => git.stash_apply(sha).map(stash_done),
            Self::StashPop(sha) => git.stash_pop(sha).map(stash_done),
            Self::Undo(record) => git.undo(record).map(|()| Done::Undone),
            Self::CreateBranch {
                name,
                from,
                checkout,
            } => git
                .create_branch(name, from, *checkout)
                .map(|()| Done::Plain),
            Self::Checkout(name) => git.checkout(name).map(|()| Done::Plain),
            Self::CheckoutRemote(name) => git.checkout_remote_branch(name).map(|()| Done::Plain),
            Self::StashAndCheckout {
                message,
                branch,
                remote,
            } => {
                git.stash_push(message, true)?;
                if *remote {
                    git.checkout_remote_branch(branch)
                } else {
                    git.checkout(branch)
                }
                .map(|()| Done::Plain)
            }
            Self::DeleteBranch { name, force } => git
                .delete_branch(name, *force)
                .map(|record| Done::Undoable(Some(record))),
            Self::DeleteBranches {
                names,
                force,
                earlier,
            } => Ok(Done::BranchesDeleted(git.delete_branches(
                names,
                *force,
                earlier.as_ref(),
            ))),
            Self::RenameBranch { from, to } => git.rename_branch(from, to).map(|()| Done::Plain),
            Self::DeleteOnRemote {
                remote,
                branch,
                tip,
            } => git
                .delete_remote_branch(remote, branch, tip.as_deref())
                .map(|()| Done::Plain),
            Self::StashDrop(sha) => git.stash_drop(sha).map(|()| Done::Plain),
            Self::Merge(name) => git.merge(name).map(|_| Done::Plain),
            Self::Rebase(name) => git.rebase(name).map(|_| Done::Plain),
            Self::ResolveBlock {
                path,
                block,
                choice,
            } => {
                git.resolve_block(path, *block, *choice)?;
                mark_when_clean(git, path).map(|()| Done::Plain)
            }
            Self::ResolveFile { path, choice } => {
                git.resolve_file(path, *choice)?;
                mark_when_clean(git, path).map(|()| Done::Plain)
            }
            Self::MarkResolved(path) => git.mark_resolved(path).map(|()| Done::Plain),
            Self::ResetFile(path) => git.reset_file(path).map(|()| Done::Plain),
            Self::AbortIntegration => git.abort_integration().map(|()| Done::Plain),
            Self::ContinueIntegration => git.continue_integration().map(|_| Done::Plain),
            Self::CheckoutDetached(sha) => git.checkout_detached(sha).map(|()| Done::Plain),
            Self::CreateTag { name, sha } => git
                .create_tag(name, sha)
                .map(|record| Done::Undoable(Some(record))),
            // A pick that stops on conflicts has no undo; the next read shows the banner.
            Self::CherryPick(sha) => git
                .cherry_pick(sha)
                .map(|picked| Done::Undoable(picked.undo)),
            Self::Revert(sha) => git.revert(sha).map(|picked| Done::Undoable(picked.undo)),
            Self::Reset { mode, sha } => git
                .reset(*mode, sha)
                .map(|record| Done::Undoable(Some(record))),
        }
    }

    /// The job talks to a remote, which may ask for a login.
    pub const fn talks_to_remote(&self) -> bool {
        self.may_ask()
    }

    const fn may_ask(&self) -> bool {
        matches!(
            self,
            Self::Fetch
                | Self::Pull(_)
                | Self::Push
                | Self::PushBranch(_)
                | Self::CommitAndPush { .. }
                | Self::DeleteOnRemote { .. }
                | Self::ForcePushWithLease(_)
        )
    }

    /// Opens the repository at `root` and runs the job there. A job that may
    /// need a login asks through `token`; a background fetch never asks.
    pub fn run_in(self, root: &Path, token: JobToken) -> Finished {
        let opened = match &self {
            Self::BackgroundFetch | Self::FetchForCleanup => Git::open_unattended(root),
            job if job.may_ask() => Git::open_interactive(root, token.0),
            _ => Git::open(root),
        };
        let result = opened.and_then(|git| self.run(&git));
        Finished {
            root: root.to_path_buf(),
            job: self,
            result,
        }
    }
}
