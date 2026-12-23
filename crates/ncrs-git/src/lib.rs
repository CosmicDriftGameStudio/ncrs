//! Git state for the file panels and the Git view: which folders are
//! repositories, on which branch they are, how far they are from their upstream,
//! which files changed, and the history with its diffs. Reading goes through
//! `gix` and starts no process. Writing (stage, commit, branches, sync, merge,
//! stash) goes through the user's own `git` command, see `Git`.

mod action_error;
pub mod askpass;
mod blame;
mod branch;
mod changes;
mod cleanup;
mod cli;
mod clone;
mod commit;
mod compare;
mod conflict;
mod containing;
mod detail;
mod diff;
mod error;
mod file_history;
mod graph;
mod history_ops;
mod hunk;
mod ignore;
mod integrate;
mod log;
mod refname;
mod refs;
mod repo_access;
mod repository;
mod stash;
mod stash_view;
mod state;
mod status;
mod summary;
mod sync;
mod undo;
mod working_file;

pub use action_error::ActionError;
pub use blame::{blame, Blame, BlameGroup, BlameLimit, BlameLine};
pub use branch::DeletedBranches;
pub use changes::ChangeLists;
pub use cleanup::{
    cleanup_list, remote_state, remote_tips, CleanupBranch, CleanupCounts, CleanupList,
    CleanupPlan, CleanupReason, CleanupReport, CleanupResult, CleanupRow, CleanupTarget,
    CleanupWorktree, KeepReason, Kept, RemoteBranch, RemoteState,
};
pub use cli::{write_actions_available, Git, GitCli, WRITE_ACTIONS_ENABLED};
pub use clone::clone;
pub use commit::{CommitAndPush, CommitMessage};
pub use compare::{compare_diff, compare_files, EMPTY_TREE};
pub use conflict::{parse_blocks, preview_lines, ConflictBlock, ConflictChoice, PreviewLine};
pub use containing::branches_containing;
pub use detail::{commit_detail, working_changes, ChangeKind, ChangedFile, CommitDetail};
pub use diff::{file_diff, DiffHunk, DiffRow, DiffTarget, FileDiff, ImageSides, RowKind};
pub use error::GitError;
pub use file_history::{file_history, FileHistory, FileHistoryEntry};
pub use graph::{GraphRow, GraphSegment, SegmentHalf};
pub use history_ops::{PickOutcome, ResetLoss, ResetMode};
pub use hunk::HunkSide;
pub use ignore::literal_pattern;
pub use integrate::{
    ConflictKind, ConflictedFile, IntegrateOutcome, Integration, IntegrationDetail,
};
pub use log::{log, Log, LogCommit};
pub use refs::{refs, BranchInfo, RefKind, RefLabel, RefsOverview, WorktreeInfo};
pub use repository::{is_repository_root, path_in_repository, repository_root_of};
pub use stash::StashEntry;
pub use stash_view::{stash_diff, stash_files};
pub use state::FileState;
pub use status::{state_of_entry, status, RepoStatus};
pub use summary::{last_fetch, main_worktree_of, repo_summary, RepoSummary, WorktreeSummary};
pub use sync::{ForcePushPlan, PullStrategy};
pub use undo::{RecreatedBranch, UndoAction, UndoRecord, UndoSummary};
pub use working_file::{is_text_without_markers, read_working_text};
