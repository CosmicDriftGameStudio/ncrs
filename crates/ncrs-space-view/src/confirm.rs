//! What the confirm dialog holds: what goes, and whether an unknown answer about
//! running tools was accepted.

use ncrs_i18n::{Language, Msg};
use ncrs_space::{Entry, InUsePolicy, UnknownUse, WorktreeSpace};
use ncrs_ui_kit::confirm::ConfirmFocus;

use crate::texts::{fill_count, fill_size};

/// Which button opened the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    /// "Delete all safe ones"; the worktrees can be added with the checkbox.
    Safe,
    /// "Remove merged worktrees".
    Worktrees,
    /// "Delete only this one".
    One,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmState {
    pub kind: ConfirmKind,
    /// Folders of the safe group.
    pub safe: Vec<Entry>,
    /// Removed with the run only when `with_worktrees` is set, or when the kind is `Worktrees`.
    pub worktrees: Vec<WorktreeSpace>,
    pub with_worktrees: bool,
    /// Folders a running program holds, ticked by the user: left out unless `with_in_use` is set.
    pub in_use: Vec<Entry>,
    /// Merged worktrees a running program holds: left out unless `with_in_use` is set.
    pub in_use_worktrees: Vec<WorktreeSpace>,
    /// The answer to "delete anyway although these programs run".
    pub with_in_use: bool,
    /// The programs that hold what is in use, once each.
    pub holders: Vec<String>,
    /// Files and folders of the user's own, ticked in a result: they go to the trash.
    pub own: Vec<Entry>,
    /// ncrs cannot tell whether a build runs: the run needs this confirm to go on.
    pub unknown_use: bool,
    pub focus: ConfirmFocus,
    /// The words on the confirm button; the dialog borrows them, so they live here.
    pub confirm_label: String,
}

/// What a run deletes, as it was confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlan {
    /// Folders to delete for good; those of the in-use group only when the user said "anyway".
    pub safe: Vec<Entry>,
    pub worktrees: Vec<WorktreeSpace>,
    /// Worktrees a running program holds, removed after the others, as the user said "anyway".
    pub in_use_worktrees: Vec<WorktreeSpace>,
    /// Own files and folders for the trash; the run itself does not touch them.
    pub own: Vec<Entry>,
    pub unknown: UnknownUse,
    pub in_use: InUsePolicy,
}

impl RunPlan {
    /// How many folders the delete run works through.
    pub fn run_total(&self) -> usize {
        self.safe.len() + self.worktrees.len() + self.in_use_worktrees.len()
    }
}

impl ConfirmState {
    /// The dialog has the box "remove merged worktrees too".
    pub fn offers_worktrees(&self, store_build: bool) -> bool {
        self.kind == ConfirmKind::Safe && !store_build && !self.worktrees.is_empty()
    }

    /// The dialog asks about the programs that hold what the user ticked.
    pub fn asks_about_in_use(&self) -> bool {
        !self.in_use.is_empty() || !self.in_use_worktrees.is_empty()
    }

    /// A dialog with the focus on Cancel.
    pub fn new(
        kind: ConfirmKind,
        safe: Vec<Entry>,
        worktrees: Vec<WorktreeSpace>,
        unknown_use: bool,
        lang: Language,
    ) -> Self {
        let mut state = Self {
            kind,
            safe,
            worktrees,
            with_worktrees: false,
            in_use: Vec::new(),
            in_use_worktrees: Vec::new(),
            with_in_use: false,
            holders: Vec::new(),
            own: Vec::new(),
            unknown_use,
            focus: ConfirmFocus::Cancel,
            confirm_label: String::new(),
        };
        state.refresh_label(lang);
        state
    }

    /// Adds what the in-use group and the decide group bring into the dialog.
    #[must_use]
    pub fn with_held_and_own(
        mut self,
        in_use: Vec<Entry>,
        in_use_worktrees: Vec<WorktreeSpace>,
        holders: Vec<String>,
        own: Vec<Entry>,
        lang: Language,
    ) -> Self {
        self.in_use = in_use;
        self.in_use_worktrees = in_use_worktrees;
        self.holders = holders;
        self.own = own;
        self.refresh_label(lang);
        self
    }

    /// Names the confirm button again after what goes has changed.
    pub fn refresh_label(&mut self, lang: Language) {
        let bytes = self.total_bytes();
        self.confirm_label = match (self.kind, self.unknown_use) {
            _ if self.own_only() => fill_size(Msg::SpaceConfirmButtonOwn, bytes, lang),
            (_, true) => fill_size(Msg::SpaceConfirmUnknownUseButton, bytes, lang),
            (ConfirmKind::Worktrees, false) => {
                fill_count(Msg::SpaceConfirmWorktreesButton, self.count(), lang)
            }
            (ConfirmKind::Safe | ConfirmKind::One, false) => {
                fill_size(Msg::SpaceConfirmButton, bytes, lang)
            }
        };
    }

    /// Nothing but own files goes: the question is about the trash, not about a delete for good.
    pub fn own_only(&self) -> bool {
        !self.own.is_empty() && self.count() == self.own.len()
    }

    /// The folders of the in-use group the run takes: none until the user said "anyway".
    pub fn in_use_taken(&self) -> &[Entry] {
        if self.with_in_use {
            &self.in_use
        } else {
            &[]
        }
    }

    /// The worktrees the run takes along.
    pub fn worktrees_taken(&self) -> Vec<&WorktreeSpace> {
        let normal: &[WorktreeSpace] = if self.with_worktrees
            || self.kind == ConfirmKind::Worktrees
            || self.kind == ConfirmKind::One
        {
            &self.worktrees
        } else {
            &[]
        };
        let held: &[WorktreeSpace] = if self.with_in_use {
            &self.in_use_worktrees
        } else {
            &[]
        };
        normal.iter().chain(held).collect()
    }

    pub fn plan(&self) -> RunPlan {
        let mut safe = self.safe.clone();
        safe.extend(self.in_use_taken().iter().cloned());
        let (held, normal): (Vec<&WorktreeSpace>, Vec<&WorktreeSpace>) =
            self.worktrees_taken().into_iter().partition(|taken| {
                self.in_use_worktrees
                    .iter()
                    .any(|held| held.path == taken.path)
            });
        RunPlan {
            safe,
            worktrees: normal.into_iter().cloned().collect(),
            in_use_worktrees: held.into_iter().cloned().collect(),
            own: self.own.clone(),
            unknown: if self.unknown_use {
                UnknownUse::AllowAfterConfirm
            } else {
                UnknownUse::Skip
            },
            in_use: if self.with_in_use {
                InUsePolicy::Override
            } else {
                InUsePolicy::Respect
            },
        }
    }

    pub fn safe_bytes(&self) -> u64 {
        self.safe
            .iter()
            .chain(self.in_use_taken())
            .fold(0, |sum, entry| sum.saturating_add(entry.size.bytes))
    }

    pub fn worktree_bytes(&self) -> u64 {
        self.worktrees_taken()
            .iter()
            .fold(0, |sum, worktree| sum.saturating_add(worktree.size.bytes))
    }

    pub fn own_bytes(&self) -> u64 {
        self.own
            .iter()
            .fold(0, |sum, entry| sum.saturating_add(entry.size.bytes))
    }

    pub fn total_bytes(&self) -> u64 {
        self.safe_bytes()
            .saturating_add(self.worktree_bytes())
            .saturating_add(self.own_bytes())
    }

    pub fn count(&self) -> usize {
        self.safe.len() + self.in_use_taken().len() + self.worktrees_taken().len() + self.own.len()
    }
}
