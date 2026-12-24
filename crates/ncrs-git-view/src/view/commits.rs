//! The middle: the commit grid with its graph.

use std::time::{Duration, UNIX_EPOCH};

use iced::widget::{column, container, Column};
use iced::{Element, Length};
use ncrs_git::{LogCommit, RefKind, SegmentHalf};
use ncrs_i18n::Msg;
use ncrs_ui_kit::action_rows::context_area;
use ncrs_ui_kit::column_grip::ColumnGrips;
use ncrs_ui_kit::commit_graph::{graph_cell, GraphCell, GraphLine, LineHalf, LANE_WIDTH};
use ncrs_ui_kit::format;
use ncrs_ui_kit::git_lines::{summarize_refs, wip_row, WipRow};
use ncrs_ui_kit::git_rows::{
    commit_header, commit_message_width, commit_row, CommitRow, RefChipKind, ShownColumns,
};
use ncrs_ui_kit::kit::{button, Tone};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, with_room};
use ncrs_ui_kit::page_scroll::page_scroll;
use ncrs_ui_kit::theme::{self, spacing};

use super::{line_for_a_list, why_empty, COMMITS_ID};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::range_select;
use crate::state::{Area, CommitRow as Row, State};

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(log) = state.log.as_ref().filter(|_| state.row_count() > 0) else {
        let why = why_empty(state, state.log.is_some(), Msg::GitViewNoCommits, ctx.lang);
        return line_for_a_list(&why, ctx);
    };
    let has_keys = state.has_keys(Area::Commits);
    let cursor = state.commit_place();
    let range = range_select::rows(state);
    let in_range = |row: usize| range.as_ref().is_some_and(|rows| rows.contains(&row));
    let graph_width = crate::columns::graph_width(state, ctx.lang);
    let lanes = (graph_width / LANE_WIDTH).round() as usize;
    let columns = super::columns_in_view(state, ctx, graph_width);
    let pane_width = super::commits_pane_width(state, ctx);
    let shown = ShownColumns::fitting(pane_width, graph_width, columns, !super::is_narrow(ctx));
    let message_width = commit_message_width(pane_width, graph_width, columns, shown);
    let working = state.has_working_row().then(|| {
        let changed = state.local_change_count();
        // Without the lists nobody knows which files are staged.
        let staged = state
            .actions
            .local
            .as_ref()
            .map(|local| u32::try_from(local.staged.len()).unwrap_or(u32::MAX));
        let line = wip_row(
            WipRow {
                changed: u32::try_from(changed).unwrap_or(u32::MAX),
                staged,
                chosen: has_keys && cursor == 0,
                // Grey while the keys are elsewhere: the row stays in view.
                marked: state.changes_shown() || (!has_keys && cursor == 0),
                selected: in_range(0),
                lanes,
                columns,
                shown,
                message_width,
                on_press: Message::Commits(PageMessage::Pressed(Row::Working)),
            },
            ctx.lang,
            palette,
        );
        list_row(line, has_keys && cursor == 0)
    });
    let offset = usize::from(working.is_some());
    let commits = log.commits.iter().enumerate().map(|(index, commit)| {
        let row = index + offset;
        let mut chips = summarize_refs(
            commit
                .refs
                .iter()
                .map(|label| (label.name.clone(), chip_kind(label.kind)))
                .collect(),
        );
        if state.marked_commit.as_deref() == Some(commit.id.as_str()) {
            chips.push((
                ctx.lang.text(Msg::GitViewCommitMarked).to_owned(),
                RefChipKind::Tag,
            ));
        }
        let commit_line = commit_row(
            CommitRow {
                graph: graph_cell(graph_of(commit), lanes, palette),
                chips,
                message: commit.summary.clone(),
                author: commit.author.clone(),
                date: date_of(commit, ctx),
                sha: commit.short.clone(),
                columns,
                message_width,
                shown,
                chosen: has_keys && cursor == row,
                marked: !has_keys && cursor == row,
                selected: in_range(row),
                dimmed: commit.is_merge,
                is_head: log.head.as_deref() == Some(commit.id.as_str()),
                on_press: Message::Commits(PageMessage::Pressed(Row::Commit(commit.id.clone()))),
            },
            palette,
        );
        let with_menu = context_area(
            commit_line,
            Message::Commits(PageMessage::MenuAt(Row::Commit(commit.id.clone()))),
        );
        list_row(with_menu, has_keys && cursor == row)
    });
    let mut rows = Column::new();
    rows = rows.extend(working);
    rows = rows.extend(commits);
    if log.commits.is_empty() {
        let why = why_empty(state, true, Msg::GitViewNoCommits, ctx.lang);
        rows = rows.push(line_for_a_list(&why, ctx));
    }
    if log.has_more {
        rows = rows.push(load_more(Message::LoadMore, ctx));
    }
    let header = commit_header(
        graph_width,
        [
            ctx.lang.text(Msg::GitViewColumnGraph),
            ctx.lang.text(Msg::GitViewColumnMessage),
            ctx.lang.text(Msg::GitViewColumnAuthor),
            ctx.lang.text(Msg::GitViewColumnDate),
            ctx.lang.text(Msg::GitViewColumnSha),
        ],
        columns,
        shown,
        Some(ColumnGrips {
            state: &state.column_split,
            map: &Message::ColumnSplit,
            lang: ctx.lang,
        }),
        palette,
    );
    column![
        header,
        theme::horizontal_rule(palette.border_inactive),
        with_room(
            page_scroll(COMMITS_ID, rows.width(Length::Fill).into()),
            Message::Commits
        )
    ]
    .into()
}

pub fn chip_kind(kind: RefKind) -> RefChipKind {
    match kind {
        RefKind::Branch => RefChipKind::Branch,
        RefKind::Remote => RefChipKind::Remote,
        RefKind::Tag => RefChipKind::Tag,
    }
}

fn graph_of(commit: &LogCommit) -> GraphCell {
    GraphCell {
        lane: commit.graph.lane,
        lines: commit
            .graph
            .segments
            .iter()
            .map(|segment| GraphLine {
                half: match segment.half {
                    SegmentHalf::Upper => LineHalf::Upper,
                    SegmentHalf::Lower => LineHalf::Lower,
                    SegmentHalf::Through => LineHalf::Through,
                },
                from: segment.from,
                to: segment.to,
            })
            .collect(),
        merge: commit.is_merge,
        dimmed: commit.is_merge,
    }
}

pub(in crate::view) fn date_of(commit: &LogCommit, ctx: ViewCtx<'_>) -> String {
    moment(commit.time, ctx)
}

pub(in crate::view) fn moment(seconds: i64, ctx: ViewCtx<'_>) -> String {
    let at = UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).unwrap_or_default());
    format::time_in(Some(at), ctx.date_format, ctx.lang)
}

/// The button under a list that has more commits than were read.
pub fn load_more<'a>(message: Message, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let words = ctx.lang.text(Msg::GitViewLoadMore);
    container(button(words, Some(message), Tone::Secondary, ctx.palette))
        .padding(spacing::M)
        .into()
}
