//! The Git actions with the keys they ship with; [`GitKeys`] says which key
//! does what once `[keys.git]` is applied. The key handler, the menus, the
//! tooltips and the status bar read that.

use iced::keyboard::{Key, Modifiers};

use ncrs_i18n::Msg;

use crate::actions::{ConflictAction, MenuAction, Side};
use crate::commit_menu::CommitAction;
use crate::git_keys::{Chord, GitKeys};
use crate::message::Message;
use crate::picker::PickerKind;
use crate::sync_menu::{SyncAction, SyncKind};
use ncrs_git::PullStrategy;

ncrs_config::tab_shortcuts! {
    Shortcut -> Message;
    table: "git",
    retired: [],
    symbols_with_shift: false,
    only_rebound_clash: false,
    // The default key is one the whole app already gives the same meaning:
    // edit, menu, rename, history and blame of a file; Space, ⌘↑ and ⌘↓ are
    // the app's keys too, but the tab only reads them where its files are.
    shares_app_keys: [
        OpenEditor, Rename, CopySha, GoParent, ToggleStage, PreviousFile, NextFile, FileHistory,
        Blame
    ],
    fn command_label -> Option<Msg>;
    // `primary+shift` plus a letter: the page keys of the app (⌘P, ⇧⌘P, ⇧⌘F,
    // ⇧⌘B, ⇧⌘D, ⇧⌘H, ⌘K, ⌘,) stay free.
    Fetch, "fetch", ["primary+shift+e"], Some(Msg::GitViewToolbarFetch), Message::Fetch;
    Pull, "pull", ["primary+shift+l"], Some(Msg::GitViewToolbarPull), Message::Pull;
    Push, "push", ["primary+shift+u"], Some(Msg::GitViewToolbarPush), Message::Push;
    PullMenu, "pull_menu", ["primary+shift+alt+l"], Some(Msg::GitViewCommandPullMenu), Message::OpenSyncMenu(SyncKind::Pull);
    PushMenu, "push_menu", ["primary+shift+alt+u"], Some(Msg::GitViewCommandPushMenu), Message::OpenSyncMenu(SyncKind::Push);
    ForcePush, "force_push", ["primary+shift+alt+f"], Some(Msg::GitViewCommandForcePush), Message::ForcePush;
    // Picked by the letters of the Pull menu and by F1 only.
    PullFastForward, "pull_fast_forward", [], Some(Msg::GitViewCommandPullFastForward), Message::SyncMenuPressed(SyncAction::Pull(PullStrategy::FastForwardOnly));
    PullMerge, "pull_merge", [], Some(Msg::GitViewCommandPullMerge), Message::SyncMenuPressed(SyncAction::Pull(PullStrategy::Merge));
    PullRebase, "pull_rebase", [], Some(Msg::GitViewCommandPullRebase), Message::SyncMenuPressed(SyncAction::Pull(PullStrategy::Rebase));
    Stash, "stash", ["primary+shift+s"], Some(Msg::GitViewCommandStash), Message::Stash;
    Undo, "undo", ["primary+shift+y"], Some(Msg::GitViewCommandUndo), Message::Undo;
    Commit, "commit", ["primary+enter"], Some(Msg::GitViewCommandCommit), Message::Commit;
    CommitAndPush, "commit_and_push", ["primary+alt+enter"], Some(Msg::GitViewCommandCommitPush), Message::CommitAndPush;
    FocusCommitTitle, "focus_commit_title", ["primary+l"], Some(Msg::GitViewCommandFocusTitle), Message::FocusCommitTitle;
    Ignore, "ignore", ["primary+alt+i"], Some(Msg::GitViewCommandIgnore), Message::IgnoreSelected;
    // The app lists CherryPick, FileHistory and Blame itself: they work over the
    // panels too.
    ToggleStage, "toggle_stage", ["space"], None, Message::ToggleStageSelected;
    PreviousFile, "previous_file", ["primary+up"], None, Message::PreviousFile;
    NextFile, "next_file", ["primary+down"], None, Message::NextFile;
    StageAll, "stage_all", ["primary+shift+i"], Some(Msg::GitViewStageAll), Message::StageAll;
    UnstageAll, "unstage_all", ["primary+shift+r"], Some(Msg::GitViewUnstageAll), Message::UnstageAll;
    DiscardAll, "discard_all", ["primary+shift+backspace"], Some(Msg::GitViewDiscardAll), Message::DiscardAll;
    NewBranch, "new_branch", ["primary+shift+t"], Some(Msg::GitViewMenuNewBranchFrom), Message::MenuPressed(MenuAction::NewBranchFrom);
    Checkout, "checkout", ["primary+shift+o"], Some(Msg::GitViewMenuCheckout), Message::MenuPressed(MenuAction::Checkout);
    Rename, "rename", ["shift+f6"], Some(Msg::GitViewMenuRename), Message::MenuPressed(MenuAction::Rename);
    Delete, "delete", ["primary+backspace"], Some(Msg::GitViewMenuDelete), Message::MenuPressed(MenuAction::Delete);
    Merge, "merge", ["primary+shift+alt+m"], Some(Msg::GitViewCommandMerge), Message::MenuPressed(MenuAction::MergeInto);
    Rebase, "rebase", ["primary+shift+x"], Some(Msg::GitViewCommandRebase), Message::MenuPressed(MenuAction::RebaseOnto);
    StashApply, "stash_apply", ["primary+shift+enter"], Some(Msg::GitViewCommandStashApply), Message::MenuPressed(MenuAction::StashApply);
    StashPop, "stash_pop", ["primary+shift+w"], Some(Msg::GitViewCommandStashPop), Message::MenuPressed(MenuAction::StashApplyAndDrop);
    TakeMine, "take_mine", ["primary+shift+left"], Some(Msg::GitViewConflictTakeMine), Message::ConflictShortcut(ConflictAction::Take(Side::Mine));
    TakeTheirs, "take_theirs", ["primary+shift+right"], Some(Msg::GitViewConflictTakeTheirs), Message::ConflictShortcut(ConflictAction::Take(Side::Theirs));
    TakeBoth, "take_both", ["primary+shift+down"], Some(Msg::GitViewConflictTakeBoth), Message::ConflictShortcut(ConflictAction::Take(Side::Both));
    OpenEditor, "open_editor", ["f4"], Some(Msg::GitViewConflictOpenEditor), Message::ConflictShortcut(ConflictAction::OpenEditor);
    MarkResolved, "mark_resolved", ["primary+shift+j"], Some(Msg::GitViewConflictMarkResolved), Message::ConflictShortcut(ConflictAction::MarkResolved);
    ResetConflict, "reset_conflict", ["primary+shift+z"], Some(Msg::GitViewCommandConflictReset), Message::ConflictShortcut(ConflictAction::Reset);
    RepoPicker, "repo_picker", ["primary+o"], Some(Msg::GitViewCommandRepoPicker), Message::OpenPicker(PickerKind::Repository);
    BranchPicker, "branch_picker", ["primary+b"], Some(Msg::GitViewCommandBranchPicker), Message::OpenPicker(PickerKind::Branch);
    JumpHead, "jump_head", ["h"], Some(Msg::GitViewCommandJumpHead), Message::JumpToHead;
    JumpWip, "jump_wip", ["w"], Some(Msg::GitViewCommandJumpWip), Message::JumpToWip;
    CopySha, "copy_sha", ["primary+c"], Some(Msg::GitViewCommandCopySha), Message::CopySha;
    GoParent, "parent", ["backspace"], Some(Msg::GitViewCommandParent), Message::GoToParent;
    ToggleTree, "toggle_tree", ["t"], Some(Msg::GitViewCommandToggleTree), Message::ToggleTreeKey;
    CherryPick, "cherry_pick", ["primary+alt+k"], None, Message::CommitAction(CommitAction::CherryPick);
    CleanUp, "cleanup", ["primary+alt+a"], Some(Msg::GitViewCommandCleanup), Message::Cleanup(crate::cleanup::CleanupMessage::Open);
    FileHistory, "file_history", ["primary+y"], None, Message::HistoryKey;
    Blame, "blame", ["primary+i"], None, Message::BlameKey;
}

ncrs_config::tab_shortcut_tests!(Shortcut, Fetch, Pull);

impl Shortcut {
    /// The first key of the action, as the app-wide keymap spells it; none
    /// when `[keys.git]` took it away.
    pub fn binding(self, keys: &GitKeys) -> Option<Chord> {
        keys.chords(self).first().cloned()
    }

    /// The action a press stands for.
    pub fn pressed(keys: &GitKeys, key: &Key, modifiers: Modifiers) -> Option<Self> {
        keys.pressed(key, modifiers)
    }

    /// The shortcut a menu entry shows.
    pub fn of_menu(action: MenuAction) -> Self {
        match action {
            MenuAction::Checkout | MenuAction::CheckoutAsLocal => Self::Checkout,
            MenuAction::NewBranchFrom => Self::NewBranch,
            MenuAction::Rename => Self::Rename,
            MenuAction::Delete | MenuAction::DeleteOnRemote | MenuAction::StashDrop => Self::Delete,
            MenuAction::MergeInto => Self::Merge,
            MenuAction::RebaseOnto => Self::Rebase,
            MenuAction::Push => Self::Push,
            MenuAction::StashApply => Self::StashApply,
            MenuAction::StashApplyAndDrop => Self::StashPop,
            MenuAction::RemoveWorktree => Self::Delete,
        }
    }

    pub fn of_conflict(action: ConflictAction) -> Self {
        match action {
            ConflictAction::Take(Side::Mine) => Self::TakeMine,
            ConflictAction::Take(Side::Theirs) => Self::TakeTheirs,
            ConflictAction::Take(Side::Both) => Self::TakeBoth,
            ConflictAction::OpenEditor => Self::OpenEditor,
            ConflictAction::MarkResolved => Self::MarkResolved,
            ConflictAction::Reset => Self::ResetConflict,
        }
    }
}
