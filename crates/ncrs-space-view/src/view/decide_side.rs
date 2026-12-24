//! The narrow overview beside the decide list: the groups of the tab with their rows, the
//! folder that is open marked, and the note that Hermes deletes nothing here by itself.

use std::path::Path;

use iced::widget::{column, container};
use iced::{Element, Length, Padding};
use ncrs_i18n::Msg;
use ncrs_space::decide::DecideKind;
use ncrs_space::{CatalogId, Group};
use ncrs_ui_kit::decide_row::{side_head, side_row, SideLook, SideRow};
use ncrs_ui_kit::format::{shown_path, size_compact_gb};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, scrolling_list};
use ncrs_ui_kit::theme::spacing;

use super::list::group_color;
use crate::ctx::ViewCtx;
use crate::decide::{side_stops, DecideArea, DecideState};
use crate::message::Message;
use crate::panes::tab_stops;
use crate::rows::{DisplayRow, RowKind, GROUP_ORDER};
use crate::state::State;
use crate::texts::{fill_count, row_name};

/// The short name of a group, the one of its legend.
fn short_title(group: Group, ctx: ViewCtx<'_>) -> &'static str {
    ctx.lang.text(match group {
        Group::Safe => Msg::SpaceLegendSafe,
        Group::Worktrees => Msg::SpaceLegendWorktrees,
        Group::Decide => Msg::SpaceLegendDecide,
        Group::InUse => Msg::SpaceLegendInUse,
    })
}

pub fn view<'a>(pane: &'a DecideState, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let biggest = state.rows().iter().map(|row| row.bytes).max().unwrap_or(0);
    let line_of = |path: &Path| PageMessage::Pressed(path.to_path_buf());
    let stops = side_stops(state);
    let has_keys = state.focus.has_keys(DecideArea::Side, &tab_stops(state));
    let cursor = pane.side.list().cursor(&stops).filter(|_| has_keys);
    let is_on = |path: &Path| cursor.is_some_and(|stop| stop.key == path);
    let mut list = column![];
    for group in GROUP_ORDER {
        let Some(first) = state.group_rows(group).next() else {
            continue;
        };
        list = list.push(side_head(
            &short_title(group, ctx).to_uppercase(),
            size_compact_gb(state.group_bytes(group), ctx.lang),
            palette,
        ));
        if group == Group::Worktrees && state.group_rows(group).count() > 1 {
            let is_cursor = is_on(&first.path);
            let press = Message::Side(line_of(&first.path));
            let merged = merged_worktrees(is_cursor, press, state, ctx, biggest);
            list = list.push(list_row(merged, is_cursor));
            if let Some(kept) = kept_worktrees(state, ctx, biggest) {
                list = list.push(kept);
            }
            continue;
        }
        for row in state.group_rows(group) {
            let is_open = row.path == pane.folder();
            let look = if is_open {
                SideLook::Current
            } else if group == Group::InUse {
                SideLook::Dim
            } else {
                SideLook::Normal
            };
            let is_cursor = is_on(&row.path);
            let line = side_row(
                SideRow {
                    name: side_name(row, ctx),
                    size_text: size_compact_gb(row.bytes, ctx.lang),
                    fraction: row.bytes as f32 / biggest.max(1) as f32,
                    color: group_color(group, palette),
                    look,
                    focused: is_cursor,
                    on_press: Some(Message::Side(line_of(&row.path))),
                },
                palette,
            );
            list = list.push(list_row(line, is_cursor));
        }
    }
    column![
        container(scrolling_list(
            &pane.side,
            list.width(Length::Fill).into(),
            Padding::ZERO,
            Message::Side,
        ))
        .height(Length::Fill),
        container(kit::dim(ctx.lang.text(Msg::SpaceDecideNote), palette))
            .padding(Padding {
                left: spacing::PAGE_INSET,
                ..Padding::new(spacing::PANE_INSET)
            })
            .width(Length::Fill),
    ]
    .into()
}

/// The merged worktrees are one line of the side list, as long as none of them is open here.
fn merged_worktrees<'a>(
    is_cursor: bool,
    press: Message,
    state: &'a State,
    ctx: ViewCtx<'a>,
    biggest: u64,
) -> Element<'a, Message> {
    let bytes = state.group_bytes(Group::Worktrees);
    side_row(
        SideRow {
            name: fill_count(
                Msg::SpaceSideWorktrees,
                state.group_rows(Group::Worktrees).count(),
                ctx.lang,
            ),
            size_text: size_compact_gb(bytes, ctx.lang),
            fraction: (bytes as f32 / biggest.max(1) as f32).min(1.0),
            color: group_color(Group::Worktrees, ctx.palette),
            look: SideLook::Normal,
            focused: is_cursor,
            on_press: Some(press),
        },
        ctx.palette,
    )
}

/// The worktrees that stay, dim under the merged ones and not openable.
fn kept_worktrees<'a>(
    state: &'a State,
    ctx: ViewCtx<'a>,
    biggest: u64,
) -> Option<Element<'a, Message>> {
    let roots = state.scan()?.worktree_roots.as_slice();
    let count: usize = roots.iter().map(|root| root.kept.count).sum();
    let bytes: u64 = roots.iter().map(|root| root.kept.bytes).sum();
    (count > 0).then(|| {
        side_row(
            SideRow {
                name: fill_count(Msg::SpaceResultWorktreesStay, count, ctx.lang),
                size_text: size_compact_gb(bytes, ctx.lang),
                fraction: (bytes as f32 / biggest.max(1) as f32).min(1.0),
                color: group_color(Group::Worktrees, ctx.palette),
                look: SideLook::Dim,
                focused: false,
                on_press: None,
            },
            ctx.palette,
        )
    })
}

/// The short name of a row in the overview: the old builds fold behind their count, own folders
/// show their path.
fn side_name(row: &DisplayRow, ctx: ViewCtx<'_>) -> String {
    match &row.kind {
        RowKind::Catalog(CatalogId::CargoTargetHome) if row.members.len() > 1 => {
            fill_count(Msg::SpaceSideOldBuilds, row.members.len(), ctx.lang)
        }
        RowKind::Catalog(CatalogId::UnavailableSimulators) => {
            ctx.lang.text(Msg::SpaceSideOldSimulators).to_owned()
        }
        RowKind::Place(DecideKind::Simulators) => {
            ctx.lang.text(Msg::SpaceSideSimulators).to_owned()
        }
        RowKind::Place(DecideKind::Backups) | RowKind::Downloads => shown_path(&row.path, ctx.home),
        _ => row_name(row, ctx.lang),
    }
}
