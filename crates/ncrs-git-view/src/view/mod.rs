//! The Git tab: header with the pickers, the toolbar and the filter, sidebar,
//! middle and detail pane with a splitter on each side. The middle is the
//! commit list or what lies over it.

mod blame;
mod changes;
mod cleanup;
mod commit_box;
mod commit_menu;
mod commits;
mod credentials;
mod detail;
mod diff;
mod diff_toolbar;
mod file_menu;
mod header;
mod history;
mod merge;
mod overlay;
mod sidebar;
mod sync_menu;
mod toolbar;
mod wip_pane;

use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use ncrs_config::keymap::KeyAction;
use ncrs_git::{DiffRow, FileDiff, RowKind};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::git_rows::{DiffSide, DiffTone};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::splitter::{handle, with_split_layer};
use ncrs_ui_kit::theme::{font_size, size, spacing};

use crate::actions::{Dialog, Unavailable, WipFocus};
use crate::ctx::ViewCtx;
use crate::file_views::{middle, Middle};
use crate::message::Message;
use crate::panes::{body_top, right_pane_of, Layout, RightPane, Split, NARROW_WIDTH};
use crate::shortcuts::Shortcut;
use crate::state::{Area, State};

pub(in crate::view) fn tone_of(kind: RowKind) -> DiffTone {
    match kind {
        RowKind::Context => DiffTone::Context,
        RowKind::Added => DiffTone::Added,
        RowKind::Removed => DiffTone::Removed,
    }
}

/// The text of every line of the diff, for deciding once whether long lines may wrap.
pub(in crate::view) fn diff_texts(diff: &FileDiff) -> impl Iterator<Item = &str> {
    diff.hunks
        .iter()
        .flat_map(|hunk| hunk.rows.iter().map(|row| row.text.as_str()))
}

/// One half of a side by side row: the old or the new side of `line`, nothing for no line.
pub(in crate::view) fn side_of(line: Option<&DiffRow>, old: bool) -> Option<DiffSide> {
    line.map(|shown| DiffSide {
        number: if old { shown.old_line } else { shown.new_line },
        content: shown.text.clone(),
        tone: tone_of(shown.kind),
    })
}
pub use changes::HUNKS_ID;
pub use commit_box::{BODY_ID, TITLE_ID};
pub use commit_menu::TAG_ID;
pub use overlay::{NAME_ID, RENAME_ID};
pub use wip_pane::{chosen_file_in_page, chosen_file_into_view};

/// The ids of the fields and scroll areas, for the focus and scroll tasks.
pub const FILTER_ID: &str = "git-filter";
pub const DIFF_ID: &str = "git-diff";
pub const COMMITS_ID: &str = "git-commits";
pub const HISTORY_ID: &str = "git-history";
pub const HISTORY_DIFF_ID: &str = "git-history-diff";
pub const BLAME_ID: &str = "git-blame";
const DETAIL_ID: &str = "git-detail";
const SIDEBAR_ID: &str = "git-sidebar";

fn is_narrow(ctx: ViewCtx<'_>) -> bool {
    ctx.window.width < NARROW_WIDTH
}

/// The title of the tab, `None` while the tab is not open.
pub fn tab_title(state: &State, lang: Language) -> Option<String> {
    state.is_open().then(|| {
        fill_template(
            lang.text(Msg::GitViewTabTitle),
            &[("{repo}", state.name.as_str())],
        )
    })
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let hint = hint_line(state, ctx);
    let over_the_page = keys_over_the_page(state, ctx.lang);
    let keys: Option<Vec<(&str, &str)>> = over_the_page.as_ref().map(|hints| {
        let shown = hints.iter();
        shown
            .map(|(key, does)| (key.as_str(), ctx.lang.text(*does)))
            .collect()
    });
    let calm = keys
        .as_deref()
        .map_or(PageStatusLine::Hint(&hint), PageStatusLine::Keys);
    let line = state
        .problem
        .as_deref()
        .map_or(calm, PageStatusLine::Failure);
    let loaded = state.log.as_ref().map(|log| {
        let commits = fill_template(
            ctx.lang.text(Msg::GitViewStatusLoaded),
            &[("{count}", &log.commits.len().to_string())],
        );
        let changed = state.local_change_count();
        if changed == 0 {
            return commits;
        }
        let local = match changed {
            1 => ctx.lang.text(Msg::GitViewStatusLocalOne).to_owned(),
            _ => fill_template(
                ctx.lang.text(Msg::GitViewStatusLocalMany),
                &[("{count}", &changed.to_string())],
            ),
        };
        format!("{local} \u{b7} {commits}")
    });
    let copied = state
        .copied_sha
        .as_ref()
        .map(|short| fill_template(ctx.lang.text(Msg::GitViewShaCopied), &[("{sha}", short)]));
    let right = copied.or_else(|| diff_summary(state, ctx)).or(loaded);
    let bar = PageStatusBar {
        mode: ctx.lang.text(Msg::GitViewMode),
        line,
        right: right.as_deref(),
    };
    let body = row![
        container(sidebar::view(state, ctx)).width(sidebar_width(ctx, state)),
        splitter_between(Split::Sidebar, state, ctx),
        container(middle_pane(state, ctx)).width(Length::Fill),
        splitter_between(Split::Detail, state, ctx),
        container(detail_pane(state, ctx)).width(detail_width(state, ctx)),
    ]
    .height(Length::Fill);
    let mut top = column![
        header::view(state, ctx),
        Space::new().height(spacing::HEAD_GAP),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    if let Some(reason) = state.actions.unavailable {
        let text = match reason {
            Unavailable::GitMissing => Msg::GitViewHintGitMissing,
            Unavailable::Sandbox => Msg::GitViewHintSandbox,
        };
        top = top.push(
            container(page_line(
                ctx.lang.text(text),
                font_size::SMALL,
                palette.dim_text,
            ))
            .padding([0.0, spacing::XXL])
            .height(size::ROW)
            .center_y(size::ROW),
        );
    }
    if let Some(merge) = &state.actions.merge {
        top = top.push(merge::banner_view(merge, state.actions.rebasing, ctx));
    }
    if let Some(notice) = &state.actions.notice {
        top = top.push(overlay::notice_banner(notice, ctx));
    }
    let page = top.push(body).push(page_status_bar(
        bar,
        DiskWarning::of(ctx.disk_warning, ctx.lang, Message::AskWhyDiskFull)
            .map(|warning| warning.with_key(ctx.space_key)),
        palette,
    ));
    let columns_layered = with_split_layer(
        page,
        &state.column_split,
        Message::ColumnSplit,
        None,
        ctx.lang,
        palette,
    );
    let layered = with_split_layer(
        columns_layered,
        &state.split,
        Message::Split,
        None,
        ctx.lang,
        palette,
    );
    overlay::over(layered, state, ctx)
}

/// The middle: the commit list, or what lies over it.
fn middle_pane<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let shown = match middle(state) {
        Middle::Commits => None,
        Middle::Blame => state
            .blame
            .as_ref()
            .map(|shown| blame::view(state, shown, ctx)),
        Middle::Diff => state
            .diff
            .as_ref()
            .map(|shown| diff::view(state, shown, ctx)),
        Middle::History => state
            .history
            .as_ref()
            .map(|shown| history::view(state, shown, ctx)),
        Middle::Conflict => state
            .actions
            .merge
            .as_ref()
            .map(|merge| merge::diff_view(merge, ctx)),
        Middle::LocalDiff => state.actions.local.as_ref().map(|local| {
            let has_keys = state.area == Area::Detail
                && matches!(local.focus, WipFocus::Unstaged | WipFocus::Staged);
            changes::diff_view(local, has_keys, ctx)
        }),
    };
    shown.unwrap_or_else(|| commits::view(state, ctx))
}

/// One line in place of a list.
fn notice<'a>(ctx: ViewCtx<'a>, text: Msg) -> Element<'a, Message> {
    container(page_line(
        ctx.lang.text(text),
        font_size::BODY,
        ctx.palette.dim_text,
    ))
    .padding([spacing::M, spacing::PANE_INSET])
    .into()
}

/// The right end of the status bar while a diff is in view.
fn diff_summary(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    match middle(state) {
        Middle::Diff => {
            let shown = state.diff.as_ref()?;
            let file = shown.files.get(shown.file)?;
            diff::summary(&file.path, shown.diff.as_ref(), ctx)
        }
        Middle::History => {
            let shown = state.history.as_ref()?;
            diff::summary(&shown.entry()?.path_at_commit, shown.diff.as_ref(), ctx)
        }
        Middle::LocalDiff => {
            let local = state.actions.local.as_ref()?;
            let path = crate::wip::selected_path(local)?;
            diff::summary(path, local.diff.as_ref(), ctx)
        }
        Middle::Commits | Middle::Conflict | Middle::Blame => None,
    }
}

/// What the right side sets its text in by: beside the bar like any pane, at the
/// edge of the window like the head of the page.
const DETAIL_PADDING: Padding = Padding {
    top: spacing::M,
    right: spacing::PAGE_INSET,
    bottom: spacing::M,
    left: spacing::PANE_INSET,
};
/// What [`DETAIL_PADDING`] takes from the width of the pane.
const DETAIL_INSETS: f32 = spacing::PANE_INSET + spacing::PAGE_INSET;
/// The same for rows, which have a padding of their own.
const ROWS_INSET: f32 = spacing::PANE_INSET - spacing::CELL_PADDING_X;
const ROWS_INSET_END: f32 = spacing::PAGE_INSET - spacing::CELL_PADDING_X;

fn detail_pane<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let shown = match right_pane_of(state) {
        RightPane::Commit => None,
        RightPane::Files => state.diff.as_ref().map(|shown| {
            let width = detail_width(state, ctx) - ROWS_INSET - ROWS_INSET_END;
            rows_set_in(diff::file_list(shown, width, ctx))
        }),
        RightPane::History => state
            .history
            .as_ref()
            .map(|shown| history::diff_pane(state, shown, ctx)),
        RightPane::Merge => state
            .actions
            .merge
            .as_ref()
            .map(|merge| rows_set_in(merge::view(merge, ctx))),
        RightPane::Changes => state
            .actions
            .local
            .as_ref()
            .map(|local| wip_pane::view(state, local, ctx)),
    };
    shown.unwrap_or_else(|| detail::view(state, ctx))
}

fn rows_set_in<'a>(rows: Element<'a, Message>) -> Element<'a, Message> {
    container(rows)
        .padding(Padding::default().left(ROWS_INSET).right(ROWS_INSET_END))
        .into()
}

fn layout_of(state: &State, ctx: ViewCtx<'_>) -> Layout {
    Layout::of(state, (ctx.window.width, ctx.window.height), ctx.panes)
}

pub fn sidebar_width(ctx: ViewCtx<'_>, state: &State) -> f32 {
    let layout = layout_of(state, ctx);
    state
        .split
        .size_of(Split::Sidebar, layout.pane(Split::Sidebar))
}

fn detail_width(state: &State, ctx: ViewCtx<'_>) -> f32 {
    let layout = layout_of(state, ctx);
    state
        .split
        .size_of(Split::Detail, layout.pane(Split::Detail))
}

/// How wide the commit list is as drawn now.
fn commits_pane_width(state: &State, ctx: ViewCtx<'_>) -> f32 {
    crate::columns::commits_pane_width(state, ctx.window.width, layout_of(state, ctx))
}

/// The commit columns as drawn now, and the bounds each is dragged within.
fn columns_in_view(
    state: &State,
    ctx: ViewCtx<'_>,
    graph_width: f32,
) -> ncrs_ui_kit::git_rows::CommitColumns {
    let pane_width = commits_pane_width(state, ctx);
    state.columns_in_view(ctx.columns, |column| {
        crate::columns::column_pane(
            ctx.columns,
            pane_width,
            graph_width,
            ctx.window.width,
            column,
        )
    })
}

pub(in crate::view) fn splitter_between<'a>(
    split: Split,
    state: &State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let at = match split {
        Split::Sidebar => Area::SidebarSplit,
        Split::Detail => Area::DetailSplit,
        Split::Unstaged => Area::UnstagedSplit,
        Split::CommitBox => Area::CommitBoxSplit,
    };
    handle(
        &state.split,
        split,
        split.axis(),
        state.area == at,
        Message::Split,
        ctx.lang,
        ctx.palette,
    )
}

/// The keys of a question; none at all while a clean-up deletes.
fn keys_over_the_page(state: &State, lang: Language) -> Option<Vec<KeyHint>> {
    if crate::cleanup::is_deleting(state) {
        return Some(Vec::new());
    }
    let asks = state
        .actions
        .dialog
        .as_ref()
        .is_some_and(Dialog::is_question);
    keys_over_the_list(KeyMode::Question, None, lang).filter(|_| asks)
}

/// The keys of the focus; with the actions on, the keys of the actions too.
fn hint_line(state: &State, ctx: ViewCtx<'_>) -> String {
    let key = |shortcut: Shortcut| shortcut.label(ctx.keys);
    let menu_key = ctx
        .keymap
        .shortcut_label_of(KeyAction::ContextMenu)
        .unwrap_or_default();
    if matches!(state.actions.dialog, Some(Dialog::Cleanup(_))) {
        return ctx.lang.text(Msg::GitViewStatusCleanup).to_owned();
    }
    if matches!(state.actions.dialog, Some(Dialog::Credential(_))) {
        return ctx.lang.text(Msg::GitViewStatusCredentials).to_owned();
    }
    if state.actions.sync_menu.is_some() {
        return ctx.lang.text(Msg::GitViewStatusSyncMenu).to_owned();
    }
    if crate::commit_menu::is_open(state) {
        return ctx.lang.text(Msg::GitViewStatusCommitMenu).to_owned();
    }
    if state.picker.is_some() {
        return ctx.lang.text(Msg::GitViewStatusPicker).to_owned();
    }
    if let Some(split) = state.area.split() {
        return fill_template(
            ctx.lang.text(split.status_text()),
            &[("{escape}", ctx.lang.text(Msg::SplitterEscapeCloses))],
        );
    }
    let covered = state.list_is_covered();
    if covered && !state.filter_focused && state.area != Area::Sidebar {
        return match middle(state) {
            Middle::Blame => fill_template(
                ctx.lang.text(Msg::GitViewStatusBlame),
                &[("{history}", &key(Shortcut::FileHistory))],
            ),
            Middle::History => ctx.lang.text(Msg::GitViewStatusHistory).to_owned(),
            Middle::Diff if state.area == Area::Detail => {
                ctx.lang.text(Msg::GitViewStatusDiffFiles).to_owned()
            }
            _ => fill_template(
                ctx.lang.text(Msg::GitViewStatusDiff),
                &[
                    ("{previous_file}", &key(Shortcut::PreviousFile)),
                    ("{next_file}", &key(Shortcut::NextFile)),
                ],
            ),
        };
    }
    let acting = state.actions.sync.is_some() && !covered && !state.filter_focused;
    if acting && state.actions.merge.is_some() && state.area != Area::Sidebar {
        return fill_template(
            ctx.lang.text(Msg::GitViewStatusMerge),
            &[
                ("{mine}", &key(Shortcut::TakeMine)),
                ("{theirs}", &key(Shortcut::TakeTheirs)),
                ("{both}", &key(Shortcut::TakeBoth)),
                ("{editor}", &key(Shortcut::OpenEditor)),
                ("{resolved}", &key(Shortcut::MarkResolved)),
                ("{menu}", &menu_key),
            ],
        );
    }
    if acting && matches!(right_pane_of(state), RightPane::Changes) && state.area != Area::Sidebar {
        let focus = state
            .actions
            .local
            .as_ref()
            .map(|local| (local.focus, local.diff_open));
        return match focus {
            Some((WipFocus::Unstaged | WipFocus::Staged, true)) => fill_template(
                ctx.lang.text(Msg::GitViewStatusWipDiff),
                &[("{other_file}", &key(Shortcut::NextFile))],
            ),
            Some((WipFocus::Unstaged | WipFocus::Staged, false)) | None => fill_template(
                ctx.lang.text(Msg::GitViewStatusWipFiles),
                &[
                    ("{stage_all}", &key(Shortcut::StageAll)),
                    ("{unstage_all}", &key(Shortcut::UnstageAll)),
                    ("{commit}", &key(Shortcut::Commit)),
                ],
            ),
            Some((_, _)) => fill_template(
                ctx.lang.text(Msg::GitViewStatusWipCommitBox),
                &[
                    ("{commit}", &key(Shortcut::Commit)),
                    ("{commit_push}", &key(Shortcut::CommitAndPush)),
                ],
            ),
        };
    }
    let can_act = state.actions.sync.is_some() && !state.filter_focused;
    if can_act && state.area == Area::Sidebar {
        return fill_template(
            ctx.lang.text(Msg::GitViewStatusSidebarActions),
            &[
                ("{menu}", &menu_key),
                ("{new_branch}", &key(Shortcut::NewBranch)),
            ],
        );
    }
    if !covered && !state.filter_focused && state.area == Area::Commits {
        return fill_template(
            ctx.lang.text(Msg::GitViewStatusCommitsKeys),
            &[
                ("{head}", &key(Shortcut::JumpHead)),
                ("{wip}", &key(Shortcut::JumpWip)),
                ("{parent}", &key(Shortcut::GoParent)),
                ("{copy}", &key(Shortcut::CopySha)),
            ],
        );
    }
    ctx.lang.text(hint_of(state)).to_owned()
}

fn hint_of(state: &State) -> Msg {
    if state.filter_focused {
        return Msg::GitViewStatusFilter;
    }
    match state.area {
        Area::Sidebar => Msg::GitViewStatusSidebar,
        Area::Commits | Area::SidebarSplit | Area::DetailSplit => Msg::GitViewStatusCommits,
        Area::Detail | Area::UnstagedSplit | Area::CommitBoxSplit => Msg::GitViewStatusDetail,
    }
}
