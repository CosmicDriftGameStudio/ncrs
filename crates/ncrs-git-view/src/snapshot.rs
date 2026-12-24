//! What the actions show of the repository, read in one go off the UI thread.

use std::path::Path;

use ncrs_git::{
    ActionError, ChangeLists, ConflictKind, FileDiff, Git, HunkSide, Integration,
    IntegrationDetail, PreviewLine, StashEntry,
};

use crate::actions::{ChangeSide, ConflictLine, LocalChanges};
use crate::image_preview::{with_preview, ImagePreview, LoadedDiff};
use crate::state::State;

/// What the user has chosen, so a new read shows the same things.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Want {
    /// The chosen file and its place in the list of its side.
    pub change: Option<(ChangeSide, usize, String)>,
    pub conflict: Option<String>,
    pub ignore_whitespace: bool,
}

impl Want {
    pub fn of(state: &State) -> Self {
        let change = state.actions.local.as_ref().and_then(|local| {
            let (side, index) = local.selected?;
            let files = match side {
                ChangeSide::Unstaged => &local.unstaged,
                ChangeSide::Staged => &local.staged,
            };
            Some((side, index, files.get(index)?.path.clone()))
        });
        let conflict = state.actions.merge.as_ref().and_then(|merge| {
            merge
                .conflicts
                .get(merge.selected)
                .map(|conflict| conflict.path.clone())
        });
        let ignore_whitespace = state
            .actions
            .local
            .as_ref()
            .is_some_and(|local| local.ignore_whitespace);
        Self {
            change,
            conflict,
            ignore_whitespace,
        }
    }
}

/// A file still in conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenConflict {
    pub path: String,
    pub places: u32,
    /// No markers left in a text file, but git still has it in conflict.
    pub edited: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IntegrationSnapshot {
    pub detail: IntegrationDetail,
    pub conflicts: Vec<OpenConflict>,
    /// The file shown in the middle, as git's sides.
    pub preview: Option<(String, Vec<PreviewLine>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub changes: ChangeLists,
    pub selected: Option<(ChangeSide, usize)>,
    pub diff: Option<FileDiff>,
    /// The pictures of the diff when the file is a binary image.
    pub preview: Option<ImagePreview>,
    pub stashes: Vec<StashEntry>,
    pub integration: Option<IntegrationSnapshot>,
}

/// The wanted file on its side. When it left that side, the file that took its place there, so
/// one key goes through the list; when nothing is left there, the file on the other side; else the
/// first file there is.
pub fn resolve_selection(
    changes: &ChangeLists,
    want: Option<&(ChangeSide, usize, String)>,
) -> Option<(ChangeSide, usize)> {
    let files_of = |side: ChangeSide| match side {
        ChangeSide::Unstaged => &changes.unstaged,
        ChangeSide::Staged => &changes.staged,
    };
    let wanted = want.and_then(|(side, place, path)| {
        let position =
            |on: ChangeSide| Some((on, files_of(on).iter().position(|it| it.path == *path)?));
        let last = files_of(*side).len().checked_sub(1);
        let other = match side {
            ChangeSide::Unstaged => ChangeSide::Staged,
            ChangeSide::Staged => ChangeSide::Unstaged,
        };
        position(*side)
            .or_else(|| last.map(|last| (*side, last.min(*place))))
            .or_else(|| position(other))
    });
    wanted
        .or_else(|| (!changes.unstaged.is_empty()).then_some((ChangeSide::Unstaged, 0)))
        .or_else(|| (!changes.staged.is_empty()).then_some((ChangeSide::Staged, 0)))
}

fn hunk_side(side: ChangeSide) -> HunkSide {
    match side {
        ChangeSide::Unstaged => HunkSide::Unstaged,
        ChangeSide::Staged => HunkSide::Staged,
    }
}

fn integration_of(
    git: &Git,
    detail: IntegrationDetail,
    want: &Want,
) -> Result<IntegrationSnapshot, ActionError> {
    let files = git.conflicts()?;
    let conflicts: Vec<OpenConflict> = files
        .iter()
        .map(|file| OpenConflict {
            path: file.path.clone(),
            places: u32::try_from(file.blocks.len()).unwrap_or(u32::MAX),
            edited: file.blocks.is_empty()
                && matches!(
                    file.kind,
                    ConflictKind::BothModified | ConflictKind::BothAdded
                )
                && ncrs_git::is_text_without_markers(git.root(), &file.path),
        })
        .collect();
    let shown = want
        .conflict
        .as_ref()
        .and_then(|path| conflicts.iter().find(|conflict| &conflict.path == path))
        .or_else(|| conflicts.first());
    let preview = shown.map(|conflict| {
        let text = ncrs_git::read_working_text(git.root(), &conflict.path).unwrap_or_default();
        (conflict.path.clone(), ncrs_git::preview_lines(&text))
    });
    Ok(IntegrationSnapshot {
        detail,
        conflicts,
        preview,
    })
}

/// Reads everything the actions show. Fails with `GitNotFound` or
/// `DisabledInSandbox` where there are no actions.
pub fn read(root: &Path, want: &Want) -> Result<Snapshot, ActionError> {
    let git = Git::open_reading(root)?;
    let changes = git.changes()?;
    let selected = resolve_selection(&changes, want.change.as_ref());
    let loaded = selected.and_then(|(side, index)| {
        let files = match side {
            ChangeSide::Unstaged => &changes.unstaged,
            ChangeSide::Staged => &changes.staged,
        };
        git.hunks_shown(
            &files.get(index)?.path,
            hunk_side(side),
            want.ignore_whitespace,
        )
        .ok()
    });
    let (diff, preview) = match loaded.map(with_preview) {
        Some(LoadedDiff { diff, preview }) => (Some(diff), preview),
        None => (None, None),
    };
    let stashes = git.stashes()?;
    let integration = git
        .integration_detail()
        .map(|detail| integration_of(&git, detail, want))
        .transpose()?;
    Ok(Snapshot {
        changes,
        selected,
        diff,
        preview,
        stashes,
        integration,
    })
}

/// The lines of a file with markers as the view draws them: "mine" first. In a
/// rebase git's "ours" is the branch rebased onto, so the sides swap.
pub fn view_lines(lines: Vec<PreviewLine>, rebasing: bool) -> Vec<ConflictLine> {
    if !rebasing {
        return lines
            .into_iter()
            .map(|line| match line {
                PreviewLine::Shared(number, text) => ConflictLine::Shared(number, text),
                PreviewLine::Ours(text) => ConflictLine::Mine(text),
                PreviewLine::Theirs(text) => ConflictLine::Theirs(text),
            })
            .collect();
    }
    let mut shown = Vec::new();
    let mut ours = Vec::new();
    let mut theirs = Vec::new();
    let flush = |out: &mut Vec<ConflictLine>, left: &mut Vec<String>, right: &mut Vec<String>| {
        out.extend(right.drain(..).map(ConflictLine::Mine));
        out.extend(left.drain(..).map(ConflictLine::Theirs));
    };
    for line in lines {
        match line {
            PreviewLine::Shared(number, text) => {
                flush(&mut shown, &mut ours, &mut theirs);
                shown.push(ConflictLine::Shared(number, text));
            }
            PreviewLine::Ours(text) => {
                if !theirs.is_empty() {
                    flush(&mut shown, &mut ours, &mut theirs);
                }
                ours.push(text);
            }
            PreviewLine::Theirs(text) => theirs.push(text),
        }
    }
    flush(&mut shown, &mut ours, &mut theirs);
    shown
}

/// Whether the integration in the snapshot is a rebase.
pub fn is_rebase(detail: &IntegrationDetail) -> bool {
    detail.kind == Integration::Rebase
}

/// The stash list as the left list shows it: the message and the branch.
pub fn stash_row(entry: &StashEntry) -> crate::actions::StashEntry {
    let text = entry.message.as_str();
    let named = text
        .strip_prefix("WIP on ")
        .or_else(|| text.strip_prefix("On "))
        .and_then(|rest| rest.split_once(": "));
    match named {
        Some((branch, message)) => crate::actions::StashEntry {
            message: message.to_owned(),
            origin: branch.to_owned(),
        },
        None => crate::actions::StashEntry {
            message: text.to_owned(),
            origin: String::new(),
        },
    }
}

impl LocalChanges {
    /// Takes the lists of a new read; the message the user is typing stays.
    pub fn take(&mut self, snapshot: &Snapshot) {
        let chosen = |local: &Self| {
            crate::wip::selected(local).map(|(side, _, file)| (side, file.path.clone()))
        };
        let before = chosen(self);
        self.unstaged.clone_from(&snapshot.changes.unstaged);
        self.staged.clone_from(&snapshot.changes.staged);
        self.selected = snapshot.selected;
        if chosen(self) != before {
            self.hunk = 0;
        }
        if self.selected.is_none() {
            self.diff_open = false;
        }
        self.diff.clone_from(&snapshot.diff);
        let same_pictures = self.preview.as_ref().map(|shown| shown.source)
            == snapshot.preview.as_ref().map(|read| read.source);
        if !(same_pictures && self.preview.is_some()) {
            self.preview.clone_from(&snapshot.preview);
        }
    }
}
