//! The keys the status bar names: only the ones that do something at this moment.

use iced::keyboard::{Key, Modifiers};
use ncrs_git::askpass::PromptKind;
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::menu_key_label;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};

use crate::actions::{ChangeSide, Dialog, WipFocus};
use crate::cleanup::{is_deleting, CleanupDialog, Line, Phase};
use crate::ctx::ViewCtx;
use crate::file_views::{menu_of_current, middle, Middle};
use crate::git_keys::chord_label;
use crate::page_keys::tab_stops;
use crate::panes::{right_pane_of, RightPane};
use crate::shortcuts::Shortcut;
use crate::state::{Area, SideRow, State};
use crate::{branch_marks, wip};

const CHOOSE: &str = "\u{2191}\u{2193}";
const FOLD: &str = "\u{2190}/\u{2192}";
const ENTER: &str = "\u{21b5}";

type Hint = Option<KeyHint>;

fn fixed(key: &str, does: Msg) -> Hint {
    Some((key.to_owned(), does))
}

fn own(ctx: ViewCtx<'_>, shortcut: Shortcut, does: Msg) -> Hint {
    // The one named key in the table; the others are signs or letters.
    match shortcut.label(ctx.keys) {
        label if label == "Space" => space(ctx, does),
        label => Some((label, does)),
    }
}

fn space(ctx: ViewCtx<'_>, does: Msg) -> Hint {
    fixed(ctx.lang.text(Msg::SpaceKeyNameSpace), does)
}

fn escape(ctx: ViewCtx<'_>, does: Msg) -> Hint {
    fixed(ctx.lang.text(Msg::SpaceKeyNameEscape), does)
}

fn next_area(ctx: ViewCtx<'_>) -> Hint {
    fixed(ctx.lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea)
}

fn menu() -> Hint {
    fixed(menu_key_label(), Msg::ReposKeyMenu)
}

/// What the keys do now, of the topmost layer alone; an action without a key is left out.
pub fn keys(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let hints = match &state.actions.dialog {
        Some(Dialog::Cleanup(_)) if is_deleting(state) => return Vec::new(),
        // Whether to trust a server is answered with the mouse; the keys only refuse.
        Some(Dialog::Credential(ask)) if ask.kind == PromptKind::Confirm => vec![
            fixed(ENTER, Msg::SpaceKeyCancel),
            escape(ctx, Msg::SpaceKeyCancel),
        ],
        Some(Dialog::Cleanup(cleanup)) if !matches!(cleanup.phase, Phase::Asking(_)) => {
            cleanup_keys(cleanup, ctx)
        }
        None if state.picker.is_some() || state.actions.sync_menu.is_some() => vec![
            fixed(CHOOSE, Msg::SpaceKeyChoose),
            fixed(ENTER, Msg::PageKeyRun),
            escape(ctx, Msg::SplitterEscapeCloses),
        ],
        _ => {
            let bar = state.focus.bar(&tab_stops(state)).map(|(_, axis, _)| axis);
            if let Some(hints) = keys_over_the_list(state.mode(), bar, ctx.lang) {
                return hints;
            }
            area_keys(state, ctx)
        }
    };
    hints
        .into_iter()
        .flatten()
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

fn cleanup_keys(cleanup: &CleanupDialog, ctx: ViewCtx<'_>) -> Vec<Hint> {
    let is_ready = cleanup.phase == Phase::Ready;
    let lines = cleanup.stops();
    let has_lines = !lines.is_empty() && (is_ready || cleanup.phase == Phase::Done);
    let plan = cleanup.plan();
    let deletes = is_ready && !(plan.branches.is_empty() && plan.worktrees.is_empty());
    let select_all = chord_label(Modifiers::COMMAND, &Key::Character("a".into()));
    let folds = has_lines && lines.iter().any(|stop| stop.key == Line::Keep);
    vec![
        fixed(CHOOSE, Msg::SpaceKeyChoose).filter(|_| has_lines),
        space(ctx, Msg::SpaceKeyToggle).filter(|_| has_lines && is_ready),
        fixed(ENTER, Msg::ReposKeyAskDelete).filter(|_| deletes),
        fixed(&select_all, Msg::ReposKeyAll).filter(|_| has_lines && is_ready),
        fixed(FOLD, Msg::SpaceKeyFold).filter(|_| folds),
        escape(ctx, Msg::SplitterEscapeCloses),
    ]
}

fn area_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<Hint> {
    match (state.focus.area(&tab_stops(state)), middle(state)) {
        (Area::Sidebar, _) => sidebar_keys(state, ctx),
        (Area::Commits, Middle::Commits | Middle::LocalDiff) => commit_keys(state, ctx),
        (Area::Commits, Middle::Blame) => vec![
            fixed(CHOOSE, Msg::SpaceKeyChoose),
            fixed(ENTER, Msg::GitViewKeyLineCommit),
            next_area(ctx),
            escape(ctx, Msg::SpaceKeyBack),
        ],
        (Area::Commits, Middle::History) => vec![
            fixed(CHOOSE, Msg::SpaceKeyChoose),
            fixed(ENTER, Msg::MonitorHintKeyOpen),
            next_area(ctx),
            escape(ctx, Msg::SpaceKeyBack),
        ],
        (Area::Commits, Middle::Diff) => diff_keys(state, Msg::SpaceKeyScroll, ctx),
        (Area::Commits, Middle::Conflict) => conflict_keys(state, ctx),
        (Area::Files, _) => match right_pane_of(state) {
            RightPane::Merge => conflict_keys(state, ctx),
            RightPane::History => vec![
                fixed(CHOOSE, Msg::SpaceKeyScroll),
                next_area(ctx),
                escape(ctx, Msg::SpaceKeyBack),
            ],
            _ if middle(state) == Middle::Diff => diff_keys(state, Msg::SpaceKeyChoose, ctx),
            _ => {
                let has_files = !state.shown_files().is_empty();
                vec![
                    fixed(CHOOSE, Msg::SpaceKeyChoose).filter(|_| has_files),
                    fixed(ENTER, Msg::MonitorHintKeyOpen).filter(|_| has_files),
                    menu().filter(|_| menu_of_current(state).is_some()),
                    next_area(ctx),
                    escape(ctx, Msg::SpaceKeyBack),
                ]
            }
        },
        (Area::Wip(focus), _) => change_keys(state, focus, ctx),
    }
}

fn sidebar_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<Hint> {
    let stops = state.sidebar_stops();
    let cursor = state.sidebar.list().cursor(&stops);
    let row = cursor.map(|stop| &stop.key);
    let is_head = cursor.is_some_and(|stop| !stop.is_row());
    let ticks = matches!(
        row,
        Some(SideRow::Local(_) | SideRow::Section(crate::state::Section::Local))
    );
    let opens = matches!(row, Some(SideRow::Worktree(_) | SideRow::Stash(_)));
    let has_menu = row.is_some_and(|key| crate::menu::target_of(key).is_some());
    let mut hints = vec![
        fixed(CHOOSE, Msg::SpaceKeyChoose).filter(|_| cursor.is_some()),
        space(ctx, Msg::SpaceKeyToggle).filter(|_| ticks),
        fixed(FOLD, Msg::SpaceKeyFold).filter(|_| is_head),
        fixed(ENTER, Msg::MonitorHintKeyOpen).filter(|_| opens),
    ];
    hints.extend(list_end(state, has_menu, ctx));
    hints
}

fn commit_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<Hint> {
    let has_rows = state.row_count() > 0;
    let on_commit = state.commit_under_cursor().is_some();
    let mut hints = vec![
        fixed(CHOOSE, Msg::SpaceKeyChoose).filter(|_| has_rows),
        space(ctx, Msg::GitViewKeyCompare).filter(|_| on_commit),
        fixed(ENTER, Msg::GitViewKeyToFiles).filter(|_| has_rows),
        fixed("\u{21e7}\u{2191}\u{2193}", Msg::GitViewKeyRange).filter(|_| has_rows),
    ];
    hints.extend(list_end(state, on_commit, ctx));
    hints
}

/// What Escape does outside the pane at the right: one step back, or it shuts the tab.
fn leaves(state: &State) -> Msg {
    let goes_back = state.list_is_covered()
        || middle(state) == Middle::LocalDiff
        || state.commit_anchor.is_some()
        || branch_marks::any(state)
        || !state.commits.filter().is_empty();
    if goes_back {
        Msg::SpaceKeyBack
    } else {
        Msg::SplitterEscapeCloses
    }
}

/// What the lists with the filter over them end with.
fn list_end(state: &State, has_menu: bool, ctx: ViewCtx<'_>) -> [Hint; 4] {
    [
        fixed("/", Msg::SpaceKeySearch),
        menu().filter(|_| has_menu),
        next_area(ctx),
        escape(ctx, leaves(state)),
    ]
}

fn diff_keys(state: &State, arrows: Msg, ctx: ViewCtx<'_>) -> Vec<Hint> {
    vec![
        fixed(CHOOSE, arrows),
        fixed("n/p", Msg::GitViewKeyNextChange),
        own(ctx, Shortcut::NextFile, Msg::GitViewKeyOtherFile)
            .filter(|_| state.shown_files().len() > 1),
        fixed("F3", Msg::GitViewKeyViewFile),
        menu(),
        next_area(ctx),
        escape(ctx, Msg::SpaceKeyBack),
    ]
}

fn conflict_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<Hint> {
    let merge = state.actions.merge.as_ref();
    let chosen = merge.and_then(|running| running.conflicts.get(running.selected));
    let is_open = state.actions.sync.is_some() && chosen.is_some_and(|conflict| !conflict.resolved);
    let act = |shortcut, does| own(ctx, shortcut, does).filter(|_| is_open);
    let back = if state.has_keys(Area::Files) {
        Msg::SpaceKeyBack
    } else {
        leaves(state)
    };
    vec![
        fixed(CHOOSE, Msg::SpaceKeyChoose).filter(|_| chosen.is_some()),
        act(Shortcut::TakeMine, Msg::GitViewConflictTakeMine),
        act(Shortcut::TakeTheirs, Msg::GitViewConflictTakeTheirs),
        act(Shortcut::TakeBoth, Msg::GitViewConflictTakeBoth),
        act(Shortcut::OpenEditor, Msg::GitViewConflictOpenEditor),
        act(Shortcut::MarkResolved, Msg::GitViewConflictMarkResolved)
            .filter(|_| chosen.is_some_and(|conflict| conflict.edited)),
        menu().filter(|_| chosen.is_some()),
        next_area(ctx),
        escape(ctx, back),
    ]
}

fn change_keys(state: &State, focus: WipFocus, ctx: ViewCtx<'_>) -> Vec<Hint> {
    let Some(local) = state.actions.local.as_ref() else {
        return Vec::new();
    };
    let can_act = state.actions.sync.is_some();
    let can_commit = can_act && (local.amend || !local.staged.is_empty());
    let commit = own(ctx, Shortcut::Commit, Msg::GitViewCommandCommit).filter(|_| can_commit);
    let leave = [next_area(ctx), escape(ctx, Msg::SpaceKeyBack)];
    let pressed = match focus {
        WipFocus::Unstaged | WipFocus::Staged => {
            let chosen = wip::selected(local).map(|(side, ..)| side);
            let toggle = match chosen {
                Some(ChangeSide::Staged) => Msg::GitViewUnstage,
                Some(ChangeSide::Unstaged) | None => Msg::GitViewStage,
            };
            let has_unstaged = can_act && !local.unstaged.is_empty();
            let has_staged = can_act && !local.staged.is_empty();
            let mut hints = vec![
                fixed(CHOOSE, Msg::SpaceKeyChoose).filter(|_| chosen.is_some()),
                own(ctx, Shortcut::ToggleStage, toggle).filter(|_| can_act && chosen.is_some()),
            ];
            hints.push(if local.diff_open {
                fixed("n/p", Msg::GitViewKeyNextChange)
            } else {
                fixed(ENTER, Msg::MonitorHintKeyOpen).filter(|_| chosen.is_some())
            });
            hints.extend([
                own(ctx, Shortcut::StageAll, Msg::GitViewStageAll).filter(|_| has_unstaged),
                own(ctx, Shortcut::UnstageAll, Msg::GitViewUnstageAll).filter(|_| has_staged),
                commit,
                menu().filter(|_| chosen.is_some()),
            ]);
            hints.extend(leave);
            return hints;
        }
        WipFocus::Title | WipFocus::Body => None,
        WipFocus::Amend | WipFocus::PushAfter => space(ctx, Msg::SpaceKeyToggle),
        WipFocus::Commit => fixed(ENTER, Msg::GitViewCommandCommit).filter(|_| can_commit),
    };
    [pressed, commit].into_iter().chain(leave).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use iced::Size;
    use ncrs_config::keymap::Keymap;
    use ncrs_git::{BranchInfo, Integration, PullStrategy};
    use ncrs_i18n::Language;
    use ncrs_ui_kit::format::DateFormat;
    use ncrs_ui_kit::git_rows::CommitColumns;
    use ncrs_ui_kit::palette::ThemePreset;

    use super::*;
    use crate::actions::{Conflict, MergeInProgress};
    use crate::state::SidebarItem;
    use crate::tests::{on_side, opened};
    use crate::{GitKeys, SavedPanes};

    fn does(state: &State, wanted: &str) -> Option<Msg> {
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::English,
            palette: &ThemePreset::Cosmic.palette(),
            date_format: DateFormat::Iso,
            window: Size::new(1400.0, 900.0),
            columns: CommitColumns::STANDARD,
            panes: SavedPanes::NONE,
            home: Path::new("/"),
            keys: &GitKeys::default(),
            keymap: &Keymap::default(),
            pull_default: PullStrategy::FastForwardOnly,
        };
        let hints = keys(state, ctx);
        let hint = hints.into_iter().find(|(key, _)| key == wanted);
        hint.map(|(_, does)| does)
    }

    #[test]
    fn enter_is_named_only_on_a_row_of_the_left_list_it_opens() {
        let mut state = opened(&["c1"], 0);
        if let Some(read) = state.overview.as_mut() {
            read.local.push(BranchInfo {
                name: "main".to_owned(),
                ..BranchInfo::default()
            });
        }
        on_side(&mut state, SidebarItem::Worktree(1));
        assert_eq!(does(&state, ENTER), Some(Msg::MonitorHintKeyOpen));
        on_side(&mut state, SidebarItem::Local(0));
        assert_eq!(does(&state, ENTER), None);
    }

    #[test]
    fn escape_in_a_merge_says_whether_it_goes_back_or_shuts_the_tab() {
        let mut state = opened(&["c1"], 0);
        state.actions.merge = Some(MergeInProgress {
            kind: Integration::Merge,
            from: "feature".to_owned(),
            into: "main".to_owned(),
            conflicts: vec![Conflict {
                path: "a.txt".to_owned(),
                places: 1,
                edited: false,
                resolved: false,
            }],
            selected: 0,
            preview: Vec::new(),
        });
        let escape = Language::English.text(Msg::SpaceKeyNameEscape);
        state.focus.go_to(Area::Files);
        assert_eq!(does(&state, escape), Some(Msg::SpaceKeyBack));
        state.focus.go_to(Area::Commits);
        assert_eq!(does(&state, escape), Some(Msg::SplitterEscapeCloses));
    }
}
