//! The groups and rows of the list, in both shapes: the list itself and the
//! list of a run, where the last column holds the result.

use std::path::Path;

use iced::widget::{column, container, mouse_area};
use iced::{Element, Length, Padding};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::column_grip::ColumnGrips;
use ncrs_ui_kit::format::{date_text, fit_end, local_time, DateFormat};
use ncrs_ui_kit::git_state::outcome_mark_inked;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, scrolling_list};
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::repo_row::{
    label_on_row, path_tail, repo_changes, repo_header_titled, repo_row, repo_standing, BranchTag,
    RepoColumn, RepoColumns, RepoRow,
};
use ncrs_ui_kit::section_head::{section_head, SectionHead};
use ncrs_ui_kit::theme::git::filled_row_ink;
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::panes::{Area, Layout};
use crate::resize::{pane_of, shown_widths};
use crate::rows::{name_of, Group, GroupKey, RepoStop, Row, RowKind};
use crate::state::State;
use crate::summary::Reading;

/// The widest a location gets before its start is cut.
const LOCATION_CHARS: usize = 52;

/// The widths at rest, or those of the drag that runs.
fn columns(state: &State, ctx: ViewCtx<'_>) -> RepoColumns {
    let cleanup_room = Layout::of(state, ctx.window, ctx.panes).cleanup_room();
    let shown = shown_widths(ctx.settings, ctx.window.width, cleanup_room);
    RepoColumn::ALL
        .into_iter()
        .find(|column| state.split.is_dragged(*column))
        .map_or(shown, |column| {
            let pane = pane_of(column, ctx.settings, ctx.window.width, cleanup_room);
            shown.with(column, state.split.size_of(column, pane))
        })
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
    is_cursor: bool,
    is_marked: bool,
    path: &Path,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let outcome = state.run()?.result(path)?;
    // The cell is as wide as the "Cleanable" column; what git said is in the log.
    let kind = outcome.kind();
    let own = kind.color(ctx.palette);
    Some(label_on_row(
        ctx.palette,
        is_cursor,
        is_marked,
        own,
        spacing::XS,
        |ink| outcome_mark_inked(kind, ctx.lang, ink),
    ))
}

fn one_row<'a>(
    row: &Row,
    state: &'a State,
    cursor: Option<&RepoStop>,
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
    let stop = RepoStop::Row(path.clone());
    let is_cursor = cursor == Some(&stop);
    let is_marked = !is_worktree && state.is_marked(&path);
    let on_fill = filled_row_ink(ctx.palette, is_cursor, is_marked);
    let note_ink = on_fill.unwrap_or(ctx.palette.text);
    let result = result_cell(is_cursor, is_marked, &row.owner, state, ctx).filter(|_| !is_worktree);
    let actions = if result.is_some() {
        result
    } else if let Some(count) =
        cleanable_count(state, &path).filter(|_| !is_run && !is_worktree && !unreachable)
    {
        Some(page_line(count.to_string(), font_size::BODY, note_ink))
    } else if unreachable {
        Some(kit::button(
            ctx.lang.text(Msg::ReposRemove),
            Some(Message::Ui(Ui::RowRemoved(path.clone()))),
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
        checked: is_marked,
        cursor: is_cursor,
        worktree: is_worktree,
        unreachable,
        on_toggle: (!is_worktree).then(|| Message::Page(PageMessage::Ticked(stop.clone()))),
        on_favourite: (!is_worktree).then(|| Message::Ui(Ui::FavouriteClicked(path.clone()))),
        on_standing: is_run.then(|| Message::Ui(Ui::ShowDetails(path.clone()))),
        actions,
    };
    let built = repo_row(item, columns(state, ctx), ctx.lang, ctx.palette);
    mouse_area(list_row(built, is_cursor))
        .on_press(Message::Page(PageMessage::Pressed(stop.clone())))
        .on_right_press(Message::Page(PageMessage::MenuAt(stop.clone())))
        .on_double_click(Message::Page(PageMessage::Opened(stop)))
        .into()
}

fn group_view<'a>(
    group: &Group,
    state: &'a State,
    cursor: Option<&RepoStop>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let title = group_title(&group.key, ctx);
    let stop = RepoStop::Group(group.key.clone());
    let has_focus = cursor == Some(&stop);
    let head = section_head(
        SectionHead {
            title: &title,
            count: group.count,
            open: group.open,
            has_focus,
            on_toggle: Message::Page(PageMessage::Folded(stop)),
        },
        ctx.palette,
    );
    let mut body = column![list_row(head, has_focus)];
    for row in &group.rows {
        body = body.push(one_row(row, state, cursor, ctx));
    }
    body.into()
}

fn all_checked(state: &State) -> Check {
    let groups = state.open_groups();
    let shown = groups.iter().flat_map(|group| &group.rows);
    let marks: Vec<bool> = shown
        .filter(|row| row.kind == RowKind::Repo)
        .map(|row| state.is_marked(&row.path))
        .collect();
    match (marks.contains(&true), marks.contains(&false)) {
        (false, _) => Check::Off,
        (true, false) => Check::On,
        (true, true) => Check::Mixed,
    }
}

/// Why the list is empty, and what brings the repositories back.
fn empty_text(state: &State, lang: Language) -> String {
    let has_repos = !state.store().repos.is_empty();
    let filled = |text, slot, value| fill_template(lang.text(text), &[(slot, value)]);
    if has_repos && !state.filter().is_empty() {
        filled(Msg::ReposEmptyFilter, "{filter}", state.filter())
    } else if has_repos && state.only_needing_action() {
        let switch = lang.text(Msg::ReposOnlyNeedsAction);
        filled(Msg::ReposEmptyNoAction, "{switch}", switch)
    } else if state.is_scanning() {
        lang.text(Msg::ReposEmptyScanning).to_owned()
    } else {
        lang.text(Msg::ReposEmpty).to_owned()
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
        Some(Message::Page(PageMessage::AllTicked)),
        cleanable_title,
        Some(ColumnGrips {
            state: &state.split,
            map: &Message::Split,
            lang: ctx.lang,
        }),
    ))
    .padding(Padding::from([0.0, spacing::PAGE_INSET]));
    let groups = state.groups();
    let stops = state.stops();
    let cursor = state
        .page
        .list()
        .cursor(&stops)
        .filter(|_| state.is_area(Area::List))
        .map(|stop| &stop.key);
    let body: Element<'a, Message> = if groups.is_empty() {
        container(page_line(
            empty_text(state, ctx.lang),
            font_size::BODY,
            ctx.palette.dim_text,
        ))
        .padding(spacing::PAGE_INSET)
        .into()
    } else {
        column(
            groups
                .iter()
                .map(|group| group_view(group, state, cursor, ctx)),
        )
        .width(Length::Fill)
        .into()
    };
    let has_cleanable = !is_run && !groups.is_empty();
    column![
        header,
        scrolling_list(
            &state.page,
            body,
            Padding::from([0.0, spacing::PAGE_INSET]),
            Message::Page
        ),
        has_cleanable.then(|| footnote(state, ctx)),
    ]
    .height(Length::Fill)
    .into()
}

/// The note under the list, cut with `…` where the list is too narrow for it.
fn footnote<'a>(state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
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
