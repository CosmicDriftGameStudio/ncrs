//! The middle: the commit grid with its graph.

use std::time::{Duration, UNIX_EPOCH};

use iced::widget::{column, container, Column};
use iced::{Element, Length};
use ncrs_git::{LogCommit, RefKind, SegmentHalf};
use ncrs_i18n::Msg;
use ncrs_ui_kit::action_rows::context_area;
use ncrs_ui_kit::commit_graph::{graph_cell, GraphCell, GraphLine, LineHalf, LANE_WIDTH};
use ncrs_ui_kit::format;
use ncrs_ui_kit::git_lines::{summarize_refs, wip_row, WipRow};
use ncrs_ui_kit::git_rows::{
    commit_header, commit_message_width, commit_row, CommitRow, RefChipKind, ShownColumns,
};
use ncrs_ui_kit::kit::{button, Tone};
use ncrs_ui_kit::page_scroll::page_scroll_tracked;
use ncrs_ui_kit::theme::{self, font_size, spacing};

use super::{notice, COMMITS_ID};
use crate::actions::MenuTarget;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::range_select;
use crate::state::{Area, State};

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(log) = &state.log else {
        return notice(ctx, Msg::GitViewLoading);
    };
    if state.row_count() == 0 {
        return notice(ctx, Msg::GitViewNoCommits);
    }
    let columns = state.columns_in_view(ctx.columns);
    // The column is at least as wide as its own title.
    let title_lanes = (format::estimated_width(
        ctx.lang.text(Msg::GitViewColumnGraph),
        font_size::COLUMN_HEADER,
    ) / LANE_WIDTH)
        .ceil() as usize;
    let lanes = log.lane_count.max(title_lanes).max(1);
    let graph_width = LANE_WIDTH * lanes as f32;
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
        wip_row(
            WipRow {
                changed: u32::try_from(changed).unwrap_or(u32::MAX),
                staged,
                chosen: state.area == Area::Commits && state.commit_cursor == 0,
                marked: state.changes_shown() || rests_on(state, 0),
                selected: range_select::contains(state, 0),
                lanes,
                columns,
                shown,
                message_width,
                on_press: Message::CommitPressed(0),
            },
            ctx.lang,
            palette,
        )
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
                chosen: state.area == Area::Commits && state.commit_cursor == row,
                marked: rests_on(state, row),
                selected: range_select::contains(state, row),
                dimmed: commit.is_merge,
                is_head: log.head.as_deref() == Some(commit.id.as_str()),
                on_press: Message::CommitPressed(row),
            },
            palette,
        );
        context_area(
            commit_line,
            Message::OpenMenu(MenuTarget::Commit(commit.id.clone())),
        )
    });
    let mut rows = Column::new();
    rows = rows.extend(working);
    rows = rows.extend(commits);
    if log.has_more {
        rows = rows.push(
            container(button(
                ctx.lang.text(Msg::GitViewLoadMore),
                Some(Message::LoadMore),
                Tone::Secondary,
                palette,
            ))
            .padding(spacing::M),
        );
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
        Some(Box::new(Message::ResizePressed)),
        palette,
    );
    column![
        header,
        theme::horizontal_rule(palette.border_inactive),
        page_scroll_tracked(
            COMMITS_ID,
            rows.width(Length::Fill).into(),
            Message::CommitsScrolled
        )
    ]
    .into()
}

/// The cursor row while the keys are elsewhere: it stays in view as a grey row.
fn rests_on(state: &State, row: usize) -> bool {
    state.area != Area::Commits && state.commit_cursor == row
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
