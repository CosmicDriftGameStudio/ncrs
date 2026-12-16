//! The groups and rows of the list, in both shapes: the list itself and the
//! list of a run, where the last column holds the result.

use std::path::{Path, PathBuf};

use iced::widget::{column, container, mouse_area};
use iced::{Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::column_grip::ColumnGrips;
use ncrs_ui_kit::format::{date_text, fit_end, local_time, DateFormat};
use ncrs_ui_kit::git_state::{outcome_mark, outcome_mark_inked};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::page_scroll::page_scroll_tracked_padded;
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::repo_row::{
    path_tail, repo_changes, repo_header_titled, repo_row, repo_standing, BranchTag, RepoColumn,
    RepoColumns, RepoRow,
};
use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
use ncrs_ui_kit::section_head::{section_head, SectionHead};
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::panes::Layout;
use crate::resize::{fitted, pane_of, remembered};
use crate::rows::{name_of, Group, GroupKey, Row, RowKind};
use crate::state::State;
use crate::summary::Reading;
use crate::update::LIST_ID;

/// The widest a location gets before its start is cut.
const LOCATION_CHARS: usize = 52;

/// The remembered widths, or those of the drag that runs.
/// Beside the clean-up there is only room for the branch and the standing.
fn columns(state: &State, ctx: ViewCtx<'_>) -> RepoColumns {
    let cleanup_room = Layout::of(state, ctx.window, ctx.panes).cleanup_room();
    let beside_cleanup = cleanup_room.is_some();
    let remembered = remembered(ctx.settings);
    let width_of = |column: RepoColumn| {
        // Beside the pane the room is short for every column at once: they
        // keep what was set and `fitted` narrows the display.
        if beside_cleanup && !state.split.is_dragging() {
            return remembered.of(column);
        }
        let pane = pane_of(column, ctx.settings, ctx.window.width, cleanup_room);
        state.split.size_of(column, pane)
    };
    let base = RepoColumns {
        name: width_of(RepoColumn::Name),
        branch: width_of(RepoColumn::Branch),
        standing: width_of(RepoColumn::Standing),
        changes: width_of(RepoColumn::Changes),
        fetched: width_of(RepoColumn::Fetched),
        ..remembered
    };
    let shown = RepoColumns {
        location: !beside_cleanup,
        changes: if beside_cleanup { 0.0 } else { base.changes },
        fetched: if beside_cleanup { 0.0 } else { base.fetched },
        ..base
    };
    match cleanup_room {
        Some(room) => fitted(shown, ctx.window.width - room),
        None => shown,
    }
}

/// What a repository could lose; none when nothing or not known yet.
fn cleanable_count(state: &State, path: &Path) -> Option<usize> {
    state
        .cleanable
        .get(path)
        .copied()
        .filter(|count| *count > 0)
}

fn shortened(path: &Path, home: Option<&Path>) -> String {
    let text = home
        .and_then(|root| path.strip_prefix(root).ok())
        .map_or_else(
            || path.to_string_lossy().into_owned(),
            |rest| format!("~/{}", rest.to_string_lossy()),
        );
    path_tail(&text, LOCATION_CHARS)
}

fn group_title(key: &GroupKey, ctx: ViewCtx<'_>) -> String {
    match key {
        GroupKey::Favourites => ctx.lang.text(Msg::ReposGroupFavourites).to_owned(),
        GroupKey::Open => ctx.lang.text(Msg::ReposGroupOpen).to_owned(),
        GroupKey::Unreachable => ctx.lang.text(Msg::ReposGroupUnreachable).to_owned(),
        GroupKey::Added => ctx.lang.text(Msg::ReposGroupAdded).to_owned(),
        GroupKey::FoundIn(folder) => fill_template(
            ctx.lang.text(Msg::ReposGroupFoundIn),
            &[("{folder}", &shortened(folder, ctx.home))],
        ),
    }
}

fn fetched_text(reading: Option<&Reading>, ctx: ViewCtx<'_>) -> String {
    let at = reading
        .and_then(Reading::summary)
        .and_then(|summary| summary.fetched_at)
        .and_then(local_time);
    match (at, local_time(ctx.now)) {
        (Some(fetched), Some(now)) => date_text(fetched, now, DateFormat::Relative, ctx.lang),
        _ => ctx.lang.text(Msg::ReposNeverFetched).to_owned(),
    }
}

fn result_cell<'a>(
    cursor: bool,
    path: &Path,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let outcome = state.run()?.result(path)?;
    // The cell is as wide as the "Cleanable" column; what git said is in the log.
    Some(if cursor {
        outcome_mark_inked(outcome.kind(), ctx.lang, ctx.palette.cursor_text)
    } else {
        outcome_mark(outcome.kind(), ctx.lang, ctx.palette)
    })
}

fn one_row<'a>(
    row: &Row,
    state: &'a State,
    cursor: Option<&PathBuf>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let path = row.path.clone();
    let reading = state.reading(&path);
    let summary = reading.and_then(Reading::summary);
    let is_run = state.run().is_some();
    let is_worktree = row.kind == RowKind::Worktree;
    let unreachable = reading.is_some_and(Reading::is_unreachable);
    let branch = match (&row.branch, summary) {
        (Some(name), _) => Some(BranchTag {
            name: name.clone(),
            is_default: false,
        }),
        (None, Some(known)) => known.branch.as_ref().map(|name| BranchTag {
            name: name.clone(),
            is_default: known.default_branch.as_ref() == Some(name),
        }),
        (None, None) => None,
    };
    let (standing, changes) = match summary.filter(|_| !is_worktree) {
        Some(shown) => (
            repo_standing(
                shown.behind,
                shown.ahead,
                &format!("origin/{}", shown.branch.as_deref().unwrap_or_default()),
            ),
            repo_changes(u32::try_from(shown.changed).unwrap_or(u32::MAX), 0),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let list_has_keys = state
        .cleanup
        .as_ref()
        .is_none_or(|cleanup| cleanup.list_focus);
    let is_cursor = cursor == Some(&path) && list_has_keys;
    let note_ink = if is_cursor {
        ctx.palette.cursor_text
    } else {
        ctx.palette.text
    };
    let result = result_cell(is_cursor, &row.owner, state, ctx).filter(|_| !is_worktree);
    let actions = if result.is_some() {
        result
    } else if let Some(count) =
        cleanable_count(state, &path).filter(|_| !is_run && !is_worktree && !unreachable)
    {
        Some(page_line(count.to_string(), font_size::BODY, note_ink))
    } else if unreachable {
        Some(kit::button(
            ctx.lang.text(Msg::ReposRemove),
            Some(Message::RowRemoved(path.clone())),
            Tone::Secondary,
            ctx.palette,
        ))
    } else {
        None
    };
    let item = RepoRow {
        name: name_of(&path),
        location: shortened(&path, ctx.home),
        branch,
        standing,
        changes,
        fetched: if is_worktree {
            String::new()
        } else {
            fetched_text(reading, ctx)
        },
        favourite: !is_worktree && state.store().is_favourite(&path),
        checked: !is_worktree && state.is_marked(&path),
        cursor: is_cursor,
        worktree: is_worktree,
        unreachable,
        on_toggle: (!is_worktree).then(|| Message::RowToggled(path.clone())),
        on_favourite: (!is_worktree).then(|| Message::FavouriteClicked(path.clone())),
        on_standing: is_run.then(|| Message::ShowDetails(path.clone())),
        actions,
    };
    let built = repo_row(item, columns(state, ctx), ctx.lang, ctx.palette);
    let framed = if is_cursor {
        container(built).id(FOCUSED_ROW_ID).into()
    } else {
        built
    };
    mouse_area(framed)
        .on_press(Message::RowPressed(path.clone()))
        .on_enter(Message::Hovered(Some(path.clone())))
        .on_exit(Message::Hovered(None))
        .on_right_press(Message::OpenMenuAt(path.clone()))
        .on_double_click(Message::RowOpened(path))
        .into()
}

fn group_view<'a>(
    group: &Group,
    state: &'a State,
    cursor: Option<&PathBuf>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let title = group_title(&group.key, ctx);
    let mut body = column![section_head(
        SectionHead {
            title: &title,
            count: group.count,
            open: group.open,
            has_focus: false,
            on_toggle: Message::GroupToggled(group.key.clone()),
        },
        ctx.palette,
    )];
    for row in &group.rows {
        body = body.push(one_row(row, state, cursor, ctx));
    }
    body.into()
}

fn all_checked(state: &State) -> Check {
    let marked = state.marked_repos().len();
    let repos = state
        .groups()
        .iter()
        .map(|group| group.count)
        .sum::<usize>();
    match marked {
        0 => Check::Off,
        count if count >= repos => Check::On,
        _ => Check::Mixed,
    }
}

/// The column head and the scrolling groups below it.
pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let is_run = state.run().is_some();
    let cleanable_title = Some(ctx.lang.text(if is_run {
        Msg::ReposColumnResult
    } else {
        Msg::ReposColumnCleanable
    }));
    let header = container(repo_header_titled(
        columns(state, ctx),
        ctx.lang,
        ctx.palette,
        all_checked(state),
        Some(Message::AllToggled),
        cleanable_title,
        Some(ColumnGrips {
            state: &state.split,
            map: &Message::Split,
            lang: ctx.lang,
        }),
    ))
    .padding(Padding::from([0.0, spacing::PAGE_INSET]));
    let cursor = state.cursor();
    let groups = state.groups();
    let body: Element<'a, Message> = if groups.is_empty() {
        container(page_line(
            ctx.lang.text(Msg::ReposEmpty),
            font_size::BODY,
            ctx.palette.dim_text,
        ))
        .padding(spacing::PAGE_INSET)
        .into()
    } else {
        column(
            groups
                .iter()
                .map(|group| group_view(group, state, cursor.as_ref(), ctx)),
        )
        .width(Length::Fill)
        .into()
    };
    column![
        header,
        page_scroll_tracked_padded(
            LIST_ID,
            body,
            Padding::from([0.0, spacing::PAGE_INSET]),
            Message::ListScrolled
        ),
        footnote(is_run, state, ctx),
    ]
    .height(Length::Fill)
    .into()
}

/// The note under the list, cut with `…` where the list is too narrow for it.
fn footnote<'a>(is_run: bool, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    if is_run {
        return iced::widget::Space::new().into();
    }
    let list_width = ctx.window.width
        - Layout::of(state, ctx.window, ctx.panes)
            .cleanup_room()
            .unwrap_or(0.0);
    let full = ctx.lang.text(Msg::ReposCleanableNote);
    let shown = fit_end(
        full,
        list_width - 2.0 * spacing::PAGE_INSET,
        font_size::SMALL,
    );
    let plain = page_line(shown.clone(), font_size::SMALL, ctx.palette.dim_text);
    let line = if shown == full {
        plain
    } else {
        kit::tooltip(
            plain,
            full.to_owned(),
            iced::widget::tooltip::Position::Top,
            ctx.palette,
        )
    };
    container(line)
        .padding(Padding::from([spacing::M, spacing::PAGE_INSET]))
        .width(Length::Fill)
        .clip(true)
        .into()
}
