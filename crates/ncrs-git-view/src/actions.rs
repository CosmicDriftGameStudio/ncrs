//! What the Git tab shows of the actions of #338: local changes, the toolbar,
//! menus, the new-branch dialog, a merge with conflicts and notices. Design
//! phase: the state is filled by the caller, nothing here reads a repository.

use iced::widget::text_editor;
use ncrs_git::askpass::AskRequest;
use ncrs_git::{ChangedFile, FileDiff, ForcePushPlan, UndoRecord};
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::page::question::Question as Buttons;

use crate::cleanup::{CleanupDialog, Phase};
use crate::credentials::CredentialAsk;
use crate::image_preview::ImagePreview;
use crate::job::Job;
use crate::sync_menu::SyncMenu;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeSide {
    Unstaged,
    Staged,
}

#[derive(Debug, Default)]
pub struct LocalChanges {
    pub unstaged: Vec<ChangedFile>,
    pub staged: Vec<ChangedFile>,
    pub selected: Option<(ChangeSide, usize)>,
    /// The diff of the selected file.
    pub diff: Option<FileDiff>,
    /// The pictures of the diff when the file is a binary image.
    pub preview: Option<ImagePreview>,
    pub title: String,
    pub body: text_editor::Content,
    pub amend: bool,
    /// "Push afterwards": the commit button commits and pushes.
    pub push_after: bool,
    pub focus: WipFocus,
    /// Enter was pressed on the file: the middle shows its diff instead of the graph.
    pub diff_open: bool,
    /// The diff in one column instead of old and new next to each other.
    pub unified: bool,
    /// The change (hunk) of the open diff that has the keys.
    pub hunk: usize,
    /// The diff does not count a change of white space. Its hunks are for
    /// looking only: the buttons of a hunk are locked while it is on.
    pub ignore_whitespace: bool,
    /// The lists of files that are folded shut.
    pub folded: std::collections::HashSet<ChangeSide>,
}

/// The stops of Tab inside the pane of the local changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WipFocus {
    #[default]
    Unstaged,
    Staged,
    Title,
    Body,
    Amend,
    PushAfter,
    Commit,
}

impl WipFocus {
    const RING: [Self; 7] = [
        Self::Unstaged,
        Self::Staged,
        Self::Title,
        Self::Body,
        Self::Amend,
        Self::PushAfter,
        Self::Commit,
    ];

    fn place(self) -> usize {
        Self::RING
            .iter()
            .position(|stop| *stop == self)
            .unwrap_or_default()
    }

    pub fn next(self) -> Self {
        Self::RING
            .get((self.place() + 1) % Self::RING.len())
            .copied()
            .unwrap_or_default()
    }

    pub fn previous(self) -> Self {
        Self::RING
            .get((self.place() + Self::RING.len() - 1) % Self::RING.len())
            .copied()
            .unwrap_or_default()
    }

    pub fn is_field(self) -> bool {
        matches!(self, Self::Title | Self::Body)
    }
}

/// What the user can put into `.gitignore` for one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreChoice {
    File,
    Folder,
    Extension,
}

impl Actions {
    /// A dialog is over the tab: it takes the keys.
    pub fn dialog_open(&self) -> bool {
        self.new_branch.is_some() || self.dialog.is_some()
    }
}

/// What the toolbar of the header shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncBar {
    pub ahead: u32,
    pub behind: u32,
    /// What "undo" would take back, ready to show; `None`: nothing to undo.
    pub undo: Option<String>,
    /// Why a force push is not offered; `None`: it is (or the branches are not read yet).
    pub force_blocked: Option<ForceBlock>,
}

/// Why the checked-out branch cannot be force-pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceBlock {
    /// HEAD is not on a branch.
    Detached,
    NoUpstream,
}

/// What a menu is opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTarget {
    LocalBranch(usize),
    /// The index into the remote branches of the overview.
    RemoteBranch(usize),
    /// The id of the stash: its place in the list moves when stashes come and go.
    Stash(String),
    /// The path of the file in conflict.
    Conflict(String),
    /// A file of the pane at the right, with the commit it is shown in (`None`: the working copy).
    File {
        path: String,
        at: Option<String>,
    },
    /// The full SHA of the commit: its row moves when the list reloads.
    Commit(String),
    /// A linked worktree of the sidebar, by its place in the overview.
    Worktree(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Checkout,
    NewBranchFrom,
    Rename,
    Delete,
    MergeInto,
    RebaseOnto,
    Push,
    CheckoutAsLocal,
    DeleteOnRemote,
    StashApply,
    StashApplyAndDrop,
    StashDrop,
    RemoveWorktree,
}

/// The menu that is open: it hangs at the row of its target.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenMenu {
    pub target: MenuTarget,
    /// The entry of a commit or file menu the keys are on.
    pub cursor: usize,
    /// The entry of the open reset submenu the keys are on.
    pub submenu: Option<usize>,
    /// Where the row of a local change lies in the page, once that is measured.
    pub row: Option<iced::Rectangle>,
}

impl OpenMenu {
    pub const fn new(target: MenuTarget) -> Self {
        Self {
            target,
            cursor: 0,
            submenu: None,
            row: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBranch {
    pub name: String,
    /// The branch or commit the new one starts at, ready to show.
    pub from: String,
    pub checkout: bool,
    /// Why the name does not work, ready to show.
    pub problem: Option<String>,
}

/// What the user is asked to confirm; the job of [`Question::job`] runs when they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    DiscardFile {
        path: String,
    },
    DiscardAll {
        count: usize,
    },
    DeleteBranch {
        name: String,
    },
    /// The marked local branches, and the ones left out because git cannot delete them now.
    DeleteBranches {
        names: Vec<String>,
        skipped: Vec<String>,
    },
    DeleteOnRemote {
        remote: String,
        branch: String,
        /// The tip it is shown with.
        tip: Option<String>,
    },
    RemoveWorktree {
        path: std::path::PathBuf,
        /// Ignored files in it: git deletes them without a word.
        ignored_files: Vec<String>,
    },
    DropStash {
        sha: String,
        message: String,
    },
    /// Which pattern goes into `.gitignore`; only the offered choices are set.
    Ignore {
        path: String,
        folder: Option<String>,
        extension: Option<String>,
        chosen: IgnoreChoice,
    },
    /// A hard reset: what it would lose was read before the question.
    ResetHard {
        /// The branch, or the word for a detached HEAD, ready to show.
        branch: String,
        sha: String,
        commits: u32,
        changed_files: u32,
    },
    /// A force push with lease: what it would replace was read before the question.
    ForcePush {
        plan: ForcePushPlan,
    },
}

impl Question {
    /// Whether "undo" brings back what the action takes away.
    pub fn can_be_undone(&self) -> bool {
        match self {
            Self::DiscardFile { .. }
            | Self::DiscardAll { .. }
            | Self::DeleteBranch { .. }
            | Self::DeleteBranches { .. }
            | Self::Ignore { .. }
            | Self::ResetHard { .. } => true,
            Self::DeleteOnRemote { .. }
            | Self::DropStash { .. }
            | Self::ForcePush { .. }
            | Self::RemoveWorktree { .. } => false,
        }
    }

    pub fn job(&self) -> Job {
        match self {
            Self::ResetHard { sha, .. } => Job::Reset {
                mode: ncrs_git::ResetMode::Hard,
                sha: sha.clone(),
            },
            Self::DiscardFile { path } => Job::DiscardFile(path.clone()),
            Self::DiscardAll { .. } => Job::DiscardAll,
            Self::DeleteBranch { name } => Job::DeleteBranch {
                name: name.clone(),
                force: false,
            },
            Self::DeleteBranches { names, .. } => Job::DeleteBranches {
                names: names.clone(),
                force: false,
                earlier: None,
            },
            Self::DeleteOnRemote {
                remote,
                branch,
                tip,
            } => Job::DeleteOnRemote {
                remote: remote.clone(),
                branch: branch.clone(),
                tip: tip.clone(),
            },
            Self::DropStash { sha, .. } => Job::StashDrop(sha.clone()),
            Self::RemoveWorktree { path, .. } => Job::RemoveWorktree(path.clone()),
            Self::ForcePush { plan } => Job::ForcePushWithLease(plan.clone()),
            Self::Ignore {
                path,
                folder,
                extension,
                chosen,
            } => Job::Ignore {
                pattern: match (chosen, folder, extension) {
                    (IgnoreChoice::Folder, Some(directory), _) => {
                        format!("{}/", ncrs_git::literal_pattern(directory))
                    }
                    (IgnoreChoice::Extension, _, Some(ending)) => format!("*.{ending}"),
                    _ => ncrs_git::literal_pattern(path),
                },
            },
        }
    }
}

impl Dialog {
    pub fn ask(question: Question) -> Self {
        // A hard reset can be undone, but not what it throws out of the working tree.
        let starts_on_cancel =
            !question.can_be_undone() || matches!(question, Question::ResetHard { .. });
        let buttons = if starts_on_cancel {
            Buttons::new(Tone::Danger)
        } else {
            Buttons::undoable()
        };
        Self::Ask(question, buttons)
    }

    /// The buttons of the question that is up, whichever dialog asked it.
    pub fn buttons_mut(&mut self) -> Option<&mut Buttons> {
        match self {
            Self::Ask(_, buttons) => Some(buttons),
            Self::Cleanup(dialog) => match &mut dialog.phase {
                Phase::Asking(buttons) => Some(buttons),
                Phase::Fetching | Phase::Ready | Phase::Deleting | Phase::Done => None,
            },
            Self::Rename(_) | Self::Tag(_) | Self::Credential(_) => None,
        }
    }

    pub fn is_question(&self) -> bool {
        match self {
            Self::Ask(..) => true,
            Self::Cleanup(dialog) => matches!(dialog.phase, Phase::Asking(_)),
            Self::Rename(_) | Self::Tag(_) | Self::Credential(_) => false,
        }
    }
}

/// The dialog for a new name of a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameBranch {
    pub from: String,
    pub name: String,
}

/// The dialog for the name of a tag on a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagDraft {
    pub name: String,
    pub sha: String,
    /// Why the name does not work, ready to show.
    pub problem: Option<String>,
}

/// A dialog over the tab, besides the one for a new branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    /// Made by [`Dialog::ask`], which picks the button that starts with the keys.
    Ask(Question, Buttons),
    Rename(RenameBranch),
    Tag(TagDraft),
    /// Git asked for a user name, a password or a yes or no.
    Credential(CredentialAsk),
    /// Merged branches and worktrees to delete.
    Cleanup(Box<CleanupDialog>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    /// The number of places in the file.
    pub places: u32,
    /// Changed in the editor, but not marked as resolved yet.
    pub edited: bool,
    pub resolved: bool,
}

/// Which side of a conflict is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Mine,
    Theirs,
    Both,
}

/// What can be done with a whole file in conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictAction {
    Take(Side),
    OpenEditor,
    MarkResolved,
    Reset,
}

/// A line of a file with conflict markers, as the diff shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictLine {
    Shared(u32, String),
    Mine(String),
    Theirs(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeInProgress {
    pub kind: ncrs_git::Integration,
    pub from: String,
    pub into: String,
    pub conflicts: Vec<Conflict>,
    pub selected: usize,
    /// The file of `selected`, with its markers.
    pub preview: Vec<ConflictLine>,
}

impl MergeInProgress {
    pub fn open_count(&self) -> usize {
        self.conflicts.iter().filter(|c| !c.resolved).count()
    }
}

/// A push or pull that did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The remote has commits the local branch lacks.
    PushRejected {
        branch: String,
        behind: u32,
    },
    /// The remote did not let us in.
    AuthFailed {
        remote: String,
        /// What git printed, shown when the user asks for the details.
        output: String,
        details_open: bool,
    },
    /// The remote could not be reached.
    NetworkFailed {
        output: String,
        details_open: bool,
    },
    /// A branch with commits no other branch has; deleting it needs a second go.
    BranchNotMerged {
        branch: String,
    },
    /// Several branches with commits no other branch has; deleting them needs a second go.
    BranchesNotMerged {
        branches: Vec<String>,
        /// The undo of the branches that went in the first go.
        earlier: Option<UndoRecord>,
        /// What stopped another branch for a different reason, shown beside the offer.
        failure: Option<String>,
    },
    /// Every marked branch is checked out, here or in a worktree: none can be deleted.
    BranchesCheckedOut {
        branches: Vec<String>,
    },
    /// A pull on diverged branches: merge or rebase, the user decides.
    NeedsPullStrategy,
    /// A force push with lease stopped: the remote branch moved after the last look.
    LeaseRejected,
    NothingToCommit,
    CommitTitleMissing,
    UnresolvedConflicts {
        count: usize,
    },
    /// A stash was applied and stopped on conflicts that no merge view owns.
    StashConflicts {
        count: usize,
    },
    UndoNotSafe,
    InvalidName {
        name: String,
    },
    /// A discard that would have had to delete a folder did nothing.
    DiscardFolder {
        path: String,
    },
    /// A discard was refused: it would delete what is at `path` without a copy.
    DiscardWouldLose {
        path: String,
    },
    /// A discard failed and everything is back.
    DiscardRolledBack {
        output: String,
        details_open: bool,
    },
    /// A discard failed and not everything is back.
    DiscardNotRestored {
        /// The undo tries these again.
        files: Vec<String>,
        /// No longer marked as in conflict.
        conflicts: Vec<String>,
        /// Where the copies are, when there are any.
        kept_in: Option<String>,
    },
    /// Stash and switch did not switch; the changes are back.
    SwitchRolledBack {
        output: String,
        details_open: bool,
    },
    /// The changes of a failed stash and switch are still on the stash.
    StashKept {
        stash: String,
        output: String,
        details_open: bool,
    },
    /// Anything else git reported.
    Other {
        output: String,
        details_open: bool,
    },
}

/// What a button of the toolbar is busy with; further presses wait for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Stage,
    Unstage,
    Discard,
    Commit,
    Fetch,
    Pull,
    Push,
    Stash,
    Undo,
    Branch,
    Integrate,
    Conflict,
}

/// Why the actions are not offered: the tab stays read only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    GitMissing,
    Sandbox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    pub message: String,
    /// The branch it was made on and how long ago, ready to show.
    pub origin: String,
}

#[derive(Debug, Default)]
pub struct Actions {
    pub local: Option<LocalChanges>,
    pub sync: Option<SyncBar>,
    pub menu: Option<OpenMenu>,
    pub new_branch: Option<NewBranch>,
    pub dialog: Option<Dialog>,
    pub merge: Option<MergeInProgress>,
    pub notice: Option<Notice>,
    pub stashes: Vec<StashEntry>,
    /// The operation running off-thread; presses wait for it.
    pub busy: Option<Operation>,
    /// Set when git is missing or the build runs no git actions.
    pub unavailable: Option<Unavailable>,
    /// How to take back the last undoable action.
    pub undo: Option<UndoRecord>,
    /// A rebase is in progress: "mine" is git's "theirs".
    pub rebasing: bool,
    /// The stash commits in the order of `stashes`.
    pub stash_ids: Vec<String>,
    /// What "try again" repeats.
    pub retry: Option<Job>,
    /// Every file that was in conflict during this merge, resolved ones too.
    pub seen_conflicts: Vec<String>,
    /// The menu behind Pull or Push that is open.
    pub sync_menu: Option<SyncMenu>,
    /// A fetch nobody asked for is running: it sets no `busy` and shows nothing.
    pub background_fetch: bool,
    /// The user started a fetch, pull or push in this repository during this run:
    /// only then does the quiet fetch touch it.
    pub deliberate_sync: bool,
    /// Branches a clean-up would offer from what is known without a fetch; the sidebar marks them.
    pub cleanable: Vec<String>,
    /// The job the user started while the background fetch ran; it starts after it.
    pub queued: Option<Job>,
    /// Questions of git that came while another one is on the screen.
    pub waiting_credentials: Vec<AskRequest>,
}
