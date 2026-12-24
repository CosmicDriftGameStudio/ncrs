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
mod header;
mod history;
mod merge;
mod overlay;
mod sidebar;
mod status;
mod sync_menu;
mod toolbar;
mod wip_pane;

use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use ncrs_git::{DiffRow, FileDiff, RowKind};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::git_rows::{DiffSide, DiffTone};
use ncrs_ui_kit::page::view::with_row_menu;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::page_text::{page_line, page_wrapped};
use ncrs_ui_kit::splitter::{handle, with_split_layer};
use ncrs_ui_kit::theme::{font_size, size, spacing};

use crate::actions::{Unavailable, WipFocus};
use crate::ctx::ViewCtx;
use crate::file_views::{middle, Middle};
use crate::message::Message;
use crate::page_keys::tab_stops;
use crate::panes::{right_pane_of, Layout, RightPane, Split, NARROW_WIDTH};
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
pub use wip_pane::{STAGED_ID, UNSTAGED_ID};

/// The ids of the scroll areas, for the scroll tasks.
pub const DIFF_ID: &str = "git-diff";
pub const COMMITS_ID: &str = "git-commits";
pub const HISTORY_ID: &str = "git-history";
pub const HISTORY_DIFF_ID: &str = "git-history-diff";
pub const BLAME_ID: &str = "git-blame";
pub const CONFLICTS_ID: &str = "git-conflicts";
pub const DETAIL_ID: &str = "git-detail";
pub const SIDEBAR_ID: &str = "git-sidebar";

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
    let hints = status::keys(state, ctx);
    let keys: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, does)| (key.as_str(), ctx.lang.text(*does)))
        .collect();
    let line = state
        .problem
        .as_deref()
        .map_or(PageStatusLine::Keys(&keys), PageStatusLine::Failure);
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
    let with_menu = with_row_menu(
        layered.into(),
        &state.commits,
        Message::Commits,
        ctx.window,
        ctx.lang,
        palette,
    );
    overlay::over(with_menu, state, ctx)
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
            let has_keys = [WipFocus::Unstaged, WipFocus::Staged]
                .into_iter()
                .any(|list| state.has_keys(Area::Wip(list)));
            changes::diff_view(local, has_keys, ctx)
        }),
    };
    shown.unwrap_or_else(|| commits::view(state, ctx))
}

/// One line in place of a list.
fn notice<'a>(ctx: ViewCtx<'a>, text: Msg) -> Element<'a, Message> {
    line_for_a_list(ctx.lang.text(text), ctx)
}

fn line_for_a_list<'a>(text: &str, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    container(page_wrapped(text, font_size::BODY, ctx.palette.dim_text))
        .padding([spacing::M, spacing::PANE_INSET])
        .into()
}

/// Why a list has no rows: the read failed or still runs, the filter hits nothing, or there is
/// `nothing`.
fn why_empty(state: &State, is_read: bool, nothing: Msg, lang: Language) -> String {
    let filter = state.commits.filter();
    match &state.problem {
        Some(problem) if !is_read => problem.clone(),
        None if !is_read => lang.text(Msg::GitViewLoading).to_owned(),
        _ if filter.is_empty() => lang.text(nothing).to_owned(),
        _ => fill_template(lang.text(Msg::GitViewEmptyFilter), &[("{filter}", filter)]),
    }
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
            rows_set_in(diff::file_list(state, shown, width, ctx))
        }),
        RightPane::History => state
            .history
            .as_ref()
            .map(|shown| history::diff_pane(state, shown, ctx)),
        RightPane::Merge => state
            .actions
            .merge
            .as_ref()
            .map(|merge| rows_set_in(merge::view(state, merge, ctx))),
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
    let mut held = state.focus.bar(&tab_stops(state)).into_iter();
    let has_keys = held.any(|(bar, ..)| bar == split);
    handle(
        &state.split,
        split,
        split.axis(),
        has_keys,
        Message::Split,
        ctx.lang,
        ctx.palette,
    )
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::page::list_page::PageMessage;

    use super::*;

    #[test]
    fn an_empty_list_says_why_it_is_empty() {
        let mut state = State::default();
        let why = |state: &State, is_read| {
            why_empty(state, is_read, Msg::GitViewNoCommits, Language::English)
        };
        let text = |text: Msg| Language::English.text(text).to_owned();
        assert_eq!(why(&state, false), text(Msg::GitViewLoading));
        assert_eq!(why(&state, true), text(Msg::GitViewNoCommits));

        let typed = Message::Commits(PageMessage::Typed("zoidberg".to_owned()));
        drop(crate::update(
            &mut state,
            typed,
            &crate::Ctx::new(Language::English),
        ));
        let no_hit = why(&state, true);
        assert!(no_hit.contains("zoidberg"), "{no_hit}");
        assert!(!no_hit.contains("{filter}"), "{no_hit}");

        state.problem = Some("no such repository".to_owned());
        assert_eq!(why(&state, false), "no such repository");
    }
}
