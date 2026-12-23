//! What a bulk action does to one repository, and why it sometimes does
//! nothing. `plan_for` and `after_fetch` are pure, so every branch is tested
//! without git; `execute` runs the plan with the git layer.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ncrs_git::{ActionError, Git, RepoSummary};
use ncrs_ui_kit::git_state::RunOutcome;

use crate::summary::{self, Reading};

/// An action over many repositories. Another action is another variant and
/// an arm in `plan_for` and `execute`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkAction {
    Fetch,
    SwitchToDefault,
    PullFastForward,
    Both,
    /// Runs with the hooks and may ask for a login, so never beside another repo.
    Push,
}

impl BulkAction {
    pub const ALL: [Self; 5] = [
        Self::Fetch,
        Self::SwitchToDefault,
        Self::PullFastForward,
        Self::Both,
        Self::Push,
    ];

    /// The command as the log shows it.
    pub const fn command(self) -> &'static str {
        match self {
            Self::Fetch => "git fetch --prune --all",
            Self::SwitchToDefault => "git checkout <default>",
            Self::PullFastForward => "git pull --ff-only",
            Self::Both => "git checkout <default> && git pull --ff-only",
            Self::Push => "git push",
        }
    }
}

/// What is known about a repository before anything runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// A linked worktree of another repository in the list: never touched.
    pub is_worktree: bool,
    /// Changed tracked files; untracked ones do not stop a pull, git refuses by itself when one is in the way.
    pub tracked_changes: usize,
    /// `None` when HEAD is detached.
    pub branch: Option<String>,
    pub default_branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_upstream: bool,
}

impl Facts {
    pub fn of(summary: &RepoSummary, is_worktree: bool) -> Self {
        Self {
            is_worktree,
            tracked_changes: summary.changed.saturating_sub(summary.untracked),
            branch: summary.branch.clone(),
            default_branch: summary.default_branch.clone(),
            ahead: summary.ahead,
            behind: summary.behind,
            has_upstream: summary.has_upstream,
        }
    }

    fn off_default(&self) -> bool {
        matches!((&self.branch, &self.default_branch), (Some(branch), Some(default)) if branch != default)
    }
}

/// Why a repository is left alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    Worktree,
    LocalChanges(usize),
    /// Commits made on a detached HEAD are on no branch; moving it loses them.
    DetachedHead,
    /// The repository's own config names content filters (git-crypt, a local
    /// LFS). They are off in a bulk run, so a checkout would write raw content.
    ContentFilters,
    /// A push would publish a branch that exists only locally.
    NoUpstream,
    /// Local commits and remote commits: not a fast-forward.
    Diverged {
        ahead: u32,
    },
}

/// What happens to a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    Skip(SkipReason),
    /// There is nothing to do: already on the default branch, say.
    Nothing,
    Run,
}

/// The decision before the first command. A fetch changes no file of the
/// working copy, so changes do not stop it; switching and pulling do.
pub fn plan_for(action: BulkAction, facts: &Facts) -> Plan {
    if action == BulkAction::Push {
        return plan_push(facts);
    }
    if facts.is_worktree {
        return Plan::Skip(SkipReason::Worktree);
    }
    if action != BulkAction::Fetch && facts.tracked_changes > 0 {
        return Plan::Skip(SkipReason::LocalChanges(facts.tracked_changes));
    }
    if action != BulkAction::Fetch && facts.branch.is_none() {
        return Plan::Skip(SkipReason::DetachedHead);
    }
    match action {
        BulkAction::SwitchToDefault if !facts.off_default() => Plan::Nothing,
        _ => Plan::Run,
    }
}

/// A push touches no file of the working copy, so changes and linked
/// worktrees (a branch of their own) do not stop it. A branch without an
/// upstream is skipped: a new branch is published in the Git tab.
fn plan_push(facts: &Facts) -> Plan {
    match (facts.branch.is_some(), facts.ahead, facts.behind) {
        (false, ..) => Plan::Skip(SkipReason::DetachedHead),
        (true, ..) if !facts.has_upstream => Plan::Skip(SkipReason::NoUpstream),
        (true, ahead, behind) if ahead > 0 && behind > 0 => {
            Plan::Skip(SkipReason::Diverged { ahead })
        }
        (true, 0, _) if facts.has_upstream => Plan::Nothing,
        _ => Plan::Run,
    }
}

/// The decision about the pull, once a fetch has brought the distance up to date.
pub fn after_fetch(facts: &Facts) -> Plan {
    match (facts.ahead, facts.behind) {
        (ahead, behind) if ahead > 0 && behind > 0 => Plan::Skip(SkipReason::Diverged { ahead }),
        (_, 0) => Plan::Nothing,
        _ => Plan::Run,
    }
}

/// How a repository ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Updated {
        behind: u32,
    },
    AlreadyCurrent,
    /// Fetched only: this many commits wait to be pulled.
    Behind {
        behind: u32,
    },
    /// A push went through; `ahead` commits (0 for a branch that had no upstream).
    Pushed {
        ahead: u32,
    },
    Switched {
        from: String,
        to: String,
        behind: u32,
        /// The commits the branch was behind are in it now.
        pulled: bool,
    },
    Skipped(SkipReason),
    /// No login for this remote: nothing was asked.
    NoAccess {
        remote: String,
    },
    Failed {
        last_line: String,
    },
}

impl Outcome {
    pub fn kind(&self) -> RunOutcome {
        match self {
            Self::Running => RunOutcome::Running,
            Self::Updated { .. }
            | Self::Behind { .. }
            | Self::Switched { .. }
            | Self::Pushed { .. } => RunOutcome::Updated,
            Self::AlreadyCurrent => RunOutcome::AlreadyCurrent,
            Self::Skipped(_) => RunOutcome::Skipped,
            Self::NoAccess { .. } | Self::Failed { .. } => RunOutcome::Failed,
        }
    }

    /// The repo has a problem the user should look at.
    pub fn is_problem(&self) -> bool {
        matches!(self.kind(), RunOutcome::Failed | RunOutcome::Skipped)
            && !matches!(self, Self::Skipped(SkipReason::Worktree))
    }

    pub const fn is_failure(&self) -> bool {
        matches!(self, Self::NoAccess { .. } | Self::Failed { .. })
    }
}

/// One command that ran, for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub command: String,
    /// The last line git said, or what it came to.
    pub result: String,
}

/// What `execute` brings back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Executed {
    pub outcome: Outcome,
    pub ran: Vec<Ran>,
    /// The repository read again after the commands, for the list.
    pub after: Option<Reading>,
}

/// What the log shows of git's output, trimmed: its first `error:` or `fatal:`
/// line, else its last line. After an error git adds hints and "Aborting".
pub fn last_line(output: &str) -> String {
    let mut lines = output.lines().map(str::trim);
    let said = |line: &&str| line.starts_with("error:") || line.starts_with("fatal:");
    lines
        .clone()
        .find(said)
        .or_else(|| lines.rfind(|line| !line.is_empty()))
        .unwrap_or_default()
        .to_owned()
}

/// Sorts what git said into the result a row shows.
pub fn outcome_of_error(error: &ActionError) -> Outcome {
    match error {
        ActionError::AuthFailed { remote, .. } => Outcome::NoAccess {
            remote: remote.clone(),
        },
        ActionError::NotFastForward { .. } | ActionError::Rejected { .. } => {
            Outcome::Skipped(SkipReason::Diverged { ahead: 0 })
        }
        ActionError::NetworkFailed { git_output } | ActionError::Other { git_output } => {
            Outcome::Failed {
                last_line: last_line(git_output),
            }
        }
        other => Outcome::Failed {
            last_line: last_line(&other.to_string()),
        },
    }
}

pub fn error_line(error: &ActionError) -> String {
    match error {
        ActionError::AuthFailed { git_output, .. }
        | ActionError::NetworkFailed { git_output }
        | ActionError::NotFastForward { git_output }
        | ActionError::Other { git_output } => last_line(git_output),
        other => last_line(&other.to_string()),
    }
}

/// Runs `action` on the repository at `path`; blocks. Never asks for a login,
/// except a push, which asks through `job` (see `push::execute`).
pub fn execute(
    action: BulkAction,
    path: &Path,
    before: &RepoSummary,
    is_worktree: bool,
    job: u64,
    stop: &Arc<AtomicBool>,
) -> Executed {
    if action == BulkAction::Push {
        return crate::push::execute(path, before, is_worktree, job, stop);
    }
    let mut facts = Facts::of(before, is_worktree);
    let mut ran: Vec<Ran> = Vec::new();
    let finish = |outcome: Outcome, steps: Vec<Ran>| Executed {
        after: None,
        outcome,
        ran: steps,
    };
    match plan_for(action, &facts) {
        Plan::Skip(reason) => return finish(Outcome::Skipped(reason), ran),
        Plan::Nothing => return finish(Outcome::AlreadyCurrent, ran),
        Plan::Run => {}
    }
    let git = match Git::open_unattended(path) {
        Ok(git) => git,
        Err(error) => {
            let line = error_line(&error);
            return finish(
                outcome_of_error(&error),
                vec![Ran {
                    command: action.command().to_owned(),
                    result: line,
                }],
            );
        }
    };
    if action != BulkAction::Fetch {
        // The summary can be older than the last command in a terminal.
        if git.current_branch().is_none() {
            return finish(Outcome::Skipped(SkipReason::DetachedHead), ran);
        }
        if git.has_content_filters().unwrap_or(true) {
            return finish(Outcome::Skipped(SkipReason::ContentFilters), ran);
        }
    }
    let fetching = matches!(
        action,
        BulkAction::Fetch | BulkAction::PullFastForward | BulkAction::Both
    );
    let mut switched: Option<(String, String)> = None;
    if matches!(action, BulkAction::SwitchToDefault | BulkAction::Both) && facts.off_default() {
        match git.switch_to_default() {
            Ok(to) => {
                ran.push(Ran {
                    command: format!("git checkout {to}"),
                    result: to.clone(),
                });
                let from = facts.branch.clone().unwrap_or_default();
                facts.branch = Some(to.clone());
                switched = Some((from, to));
            }
            Err(error) => {
                ran.push(Ran {
                    command: "git checkout <default>".to_owned(),
                    result: error_line(&error),
                });
                return finish(outcome_of_error(&error), ran);
            }
        }
    }
    if fetching {
        match git.fetch(None) {
            Ok(()) => ran.push(Ran {
                command: "git fetch --prune --all".to_owned(),
                result: "ok".to_owned(),
            }),
            Err(error) => {
                ran.push(Ran {
                    command: "git fetch --prune --all".to_owned(),
                    result: error_line(&error),
                });
                return Executed {
                    after: switched.is_some().then(|| summary::read(path, stop)),
                    ..finish(outcome_of_error(&error), ran)
                };
            }
        }
    }
    let after = summary::read(path, stop);
    let behind_now = after.summary().map_or(0, |read| read.behind);
    let outcome = match action {
        // A push never gets here: it returned above.
        BulkAction::Fetch | BulkAction::Push => {
            if behind_now > 0 {
                Outcome::Behind { behind: behind_now }
            } else {
                Outcome::AlreadyCurrent
            }
        }
        BulkAction::SwitchToDefault => match switched {
            Some((from, to)) => Outcome::Switched {
                from,
                to,
                behind: behind_now,
                pulled: false,
            },
            None => Outcome::AlreadyCurrent,
        },
        BulkAction::PullFastForward | BulkAction::Both => {
            let known = after
                .summary()
                .map_or(facts.clone(), |read| Facts::of(read, is_worktree));
            match after_fetch(&known) {
                Plan::Skip(reason) => Outcome::Skipped(reason),
                Plan::Nothing => {
                    switched.map_or(Outcome::AlreadyCurrent, |(from, to)| Outcome::Switched {
                        from,
                        to,
                        behind: 0,
                        pulled: true,
                    })
                }
                Plan::Run => pull(&git, known.behind, switched, &mut ran),
            }
        }
    };
    let final_reading = if matches!(outcome, Outcome::Updated { .. } | Outcome::Switched { .. })
        && matches!(action, BulkAction::PullFastForward | BulkAction::Both)
    {
        Some(summary::read(path, stop))
    } else {
        Some(after)
    };
    Executed {
        outcome,
        ran,
        after: final_reading,
    }
}

fn pull(git: &Git, behind: u32, switched: Option<(String, String)>, ran: &mut Vec<Ran>) -> Outcome {
    let command = "git merge --ff-only @{upstream}".to_owned();
    match git.fast_forward() {
        Ok(()) => {
            ran.push(Ran {
                command,
                result: format!("\u{2193}{behind}"),
            });
            match switched {
                Some((from, to)) => Outcome::Switched {
                    from,
                    to,
                    behind,
                    pulled: true,
                },
                None => Outcome::Updated { behind },
            }
        }
        Err(error) => {
            ran.push(Ran {
                command,
                result: error_line(&error),
            });
            outcome_of_error(&error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            is_worktree: false,
            tracked_changes: 0,
            branch: Some("main".to_owned()),
            default_branch: Some("main".to_owned()),
            ahead: 0,
            behind: 0,
            has_upstream: true,
        }
    }

    #[test]
    fn untracked_files_alone_do_not_stop_a_pull() {
        let summary = RepoSummary {
            branch: Some("main".to_owned()),
            default_branch: Some("main".to_owned()),
            has_upstream: true,
            changed: 2,
            untracked: 2,
            ..RepoSummary::default()
        };
        let facts = Facts::of(&summary, false);
        assert_eq!(plan_for(BulkAction::PullFastForward, &facts), Plan::Run);
    }

    #[test]
    fn a_worktree_is_never_touched() {
        let worktree = Facts {
            is_worktree: true,
            ..facts()
        };
        for action in BulkAction::ALL
            .into_iter()
            .filter(|action| *action != BulkAction::Push)
        {
            assert_eq!(
                plan_for(action, &worktree),
                Plan::Skip(SkipReason::Worktree)
            );
        }
    }

    #[test]
    fn local_changes_stop_everything_but_a_fetch() {
        let dirty = Facts {
            tracked_changes: 3,
            ..facts()
        };
        assert_eq!(plan_for(BulkAction::Fetch, &dirty), Plan::Run);
        for action in [
            BulkAction::SwitchToDefault,
            BulkAction::PullFastForward,
            BulkAction::Both,
        ] {
            assert_eq!(
                plan_for(action, &dirty),
                Plan::Skip(SkipReason::LocalChanges(3))
            );
        }
    }

    #[test]
    fn switching_only_happens_off_the_default_branch() {
        assert_eq!(
            plan_for(BulkAction::SwitchToDefault, &facts()),
            Plan::Nothing
        );
        let elsewhere = Facts {
            branch: Some("feature".to_owned()),
            ..facts()
        };
        assert_eq!(plan_for(BulkAction::SwitchToDefault, &elsewhere), Plan::Run);
        let unknown_default = Facts {
            default_branch: None,
            branch: Some("feature".to_owned()),
            ..facts()
        };
        assert_eq!(
            plan_for(BulkAction::SwitchToDefault, &unknown_default),
            Plan::Nothing
        );
    }

    #[test]
    fn a_detached_head_is_fetched_but_never_moved() {
        let detached = Facts {
            branch: None,
            ..facts()
        };
        assert_eq!(plan_for(BulkAction::Fetch, &detached), Plan::Run);
        for action in [
            BulkAction::SwitchToDefault,
            BulkAction::PullFastForward,
            BulkAction::Both,
        ] {
            assert_eq!(
                plan_for(action, &detached),
                Plan::Skip(SkipReason::DetachedHead)
            );
        }
    }

    fn git(root: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    /// A repository with `main`, checked out on `feature`.
    fn repo_on_feature() -> (tempfile::TempDir, RepoSummary) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        git(root, &["init", "-q"]);
        git(root, &["checkout", "-q", "-b", "main"]);
        std::fs::write(root.join("secret.txt"), "content").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "first"]);
        git(root, &["checkout", "-q", "-b", "feature"]);
        let before = summary::read(root, &Arc::default())
            .summary()
            .unwrap()
            .clone();
        (directory, before)
    }

    fn switch(root: &Path, before: &RepoSummary) -> Outcome {
        execute(
            BulkAction::SwitchToDefault,
            root,
            before,
            false,
            0,
            &Arc::default(),
        )
        .outcome
    }

    #[test]
    fn a_repo_with_content_filters_of_its_own_is_not_switched() {
        let (directory, before) = repo_on_feature();
        let root = directory.path();
        git(root, &["config", "filter.git-crypt.smudge", "cat"]);
        assert_eq!(
            switch(root, &before),
            Outcome::Skipped(SkipReason::ContentFilters)
        );
        assert_eq!(git(root, &["symbolic-ref", "--short", "HEAD"]), "feature");

        git(root, &["config", "--unset", "filter.git-crypt.smudge"]);
        assert!(matches!(switch(root, &before), Outcome::Switched { .. }));
    }

    #[test]
    fn an_untracked_file_in_the_way_stops_the_switch_and_stays_as_it_was() {
        let (directory, _) = repo_on_feature();
        let root = directory.path();
        git(root, &["checkout", "-q", "main"]);
        std::fs::write(root.join("notes.txt"), "on main").unwrap();
        git(root, &["add", "notes.txt"]);
        git(root, &["commit", "-q", "-m", "notes"]);
        git(root, &["checkout", "-q", "feature"]);
        std::fs::write(root.join("notes.txt"), "mine, untracked").unwrap();
        let before = summary::read(root, &Arc::default())
            .summary()
            .unwrap()
            .clone();
        assert_eq!((before.changed, before.untracked), (1, 1));

        let outcome = switch(root, &before);

        assert!(
            matches!(&outcome, Outcome::Failed { last_line } if last_line.contains("untracked")),
            "{outcome:?}"
        );
        assert_eq!(git(root, &["symbolic-ref", "--short", "HEAD"]), "feature");
        assert_eq!(
            std::fs::read_to_string(root.join("notes.txt")).unwrap(),
            "mine, untracked"
        );
    }

    #[test]
    fn an_untracked_file_in_the_way_stops_the_pull_and_stays_as_it_was() {
        let (origin, _) = repo_on_feature();
        git(origin.path(), &["checkout", "-q", "main"]);
        let clone = tempfile::tempdir().unwrap();
        let root = clone.path();
        git(
            root,
            &["clone", "-q", &origin.path().to_string_lossy(), "."],
        );
        std::fs::write(origin.path().join("notes.txt"), "on main").unwrap();
        git(origin.path(), &["add", "notes.txt"]);
        git(origin.path(), &["commit", "-q", "-m", "notes"]);
        std::fs::write(root.join("notes.txt"), "mine, untracked").unwrap();
        let head = git(root, &["rev-parse", "HEAD"]);
        let before = summary::read(root, &Arc::default())
            .summary()
            .unwrap()
            .clone();

        let outcome = execute(
            BulkAction::PullFastForward,
            root,
            &before,
            false,
            0,
            &Arc::default(),
        )
        .outcome;

        assert!(
            matches!(&outcome, Outcome::Failed { last_line } if last_line.contains("untracked")),
            "{outcome:?}"
        );
        assert_eq!(git(root, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            std::fs::read_to_string(root.join("notes.txt")).unwrap(),
            "mine, untracked"
        );
    }

    #[test]
    fn a_head_detached_after_the_last_read_stays_where_it_is() {
        let (directory, before) = repo_on_feature();
        let root = directory.path();
        git(root, &["checkout", "-q", "--detach"]);
        git(
            root,
            &["commit", "-q", "--allow-empty", "-m", "on no branch"],
        );
        let head = git(root, &["rev-parse", "HEAD"]);
        assert_eq!(
            switch(root, &before),
            Outcome::Skipped(SkipReason::DetachedHead)
        );
        assert_eq!(git(root, &["rev-parse", "HEAD"]), head);
    }

    #[test]
    fn a_pull_and_a_fetch_run_on_a_clean_repo() {
        for action in [
            BulkAction::Fetch,
            BulkAction::PullFastForward,
            BulkAction::Both,
        ] {
            assert_eq!(plan_for(action, &facts()), Plan::Run);
        }
    }

    fn pushing(facts: Facts) -> Plan {
        plan_for(BulkAction::Push, &facts)
    }

    #[test]
    fn a_push_ignores_worktrees_and_local_changes() {
        let worktree = Facts {
            is_worktree: true,
            tracked_changes: 5,
            ahead: 1,
            ..facts()
        };
        assert_eq!(pushing(worktree), Plan::Run);
    }

    #[test]
    fn a_push_never_moves_a_detached_head() {
        let detached = Facts {
            branch: None,
            ahead: 1,
            ..facts()
        };
        assert_eq!(pushing(detached), Plan::Skip(SkipReason::DetachedHead));
    }

    #[test]
    fn a_push_waits_for_a_pull_when_the_branches_diverged() {
        let diverged = Facts {
            ahead: 2,
            behind: 1,
            ..facts()
        };
        assert_eq!(
            pushing(diverged),
            Plan::Skip(SkipReason::Diverged { ahead: 2 })
        );
    }

    #[test]
    fn a_push_has_nothing_to_do_when_the_upstream_has_every_commit() {
        assert_eq!(pushing(facts()), Plan::Nothing);
        let only_behind = Facts {
            behind: 3,
            ..facts()
        };
        assert_eq!(pushing(only_behind), Plan::Nothing);
    }

    #[test]
    fn a_push_runs_for_new_commits_but_skips_a_branch_without_upstream() {
        let ahead = Facts {
            ahead: 1,
            ..facts()
        };
        assert_eq!(pushing(ahead), Plan::Run);
        let no_upstream = Facts {
            has_upstream: false,
            ahead: 1,
            ..facts()
        };
        assert_eq!(pushing(no_upstream), Plan::Skip(SkipReason::NoUpstream));
    }

    #[test]
    fn after_the_fetch_the_distance_decides() {
        assert_eq!(after_fetch(&facts()), Plan::Nothing);
        let behind = Facts {
            behind: 2,
            ..facts()
        };
        assert_eq!(after_fetch(&behind), Plan::Run);
        let ahead = Facts {
            ahead: 4,
            ..facts()
        };
        assert_eq!(after_fetch(&ahead), Plan::Nothing);
        let diverged = Facts {
            ahead: 1,
            behind: 2,
            ..facts()
        };
        assert_eq!(
            after_fetch(&diverged),
            Plan::Skip(SkipReason::Diverged { ahead: 1 })
        );
    }

    #[test]
    fn what_git_said_becomes_a_result() {
        assert_eq!(
            outcome_of_error(&ActionError::AuthFailed {
                remote: "origin".to_owned(),
                git_output: "denied".to_owned()
            }),
            Outcome::NoAccess {
                remote: "origin".to_owned()
            }
        );
        assert_eq!(
            outcome_of_error(&ActionError::Other {
                git_output: "fatal: bad\n\nhint: look\n".to_owned()
            }),
            Outcome::Failed {
                last_line: "fatal: bad".to_owned()
            }
        );
        assert!(matches!(
            outcome_of_error(&ActionError::NotFastForward {
                git_output: String::new()
            }),
            Outcome::Skipped(_)
        ));
    }

    #[test]
    fn a_result_counts_as_a_problem_unless_it_is_a_worktree() {
        assert!(Outcome::Failed {
            last_line: String::new()
        }
        .is_problem());
        assert!(Outcome::Skipped(SkipReason::LocalChanges(1)).is_problem());
        assert!(!Outcome::Skipped(SkipReason::Worktree).is_problem());
        assert!(!Outcome::Updated { behind: 1 }.is_problem());
        assert!(!Outcome::AlreadyCurrent.is_problem());
    }

    #[test]
    fn the_last_line_skips_blank_ones() {
        assert_eq!(last_line("a\n b \n\n"), "b");
        assert_eq!(last_line(""), "");
    }
}
