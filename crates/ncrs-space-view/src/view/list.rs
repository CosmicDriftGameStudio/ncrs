//! The groups and their rows, the empty note, the summary under them and the detail pane
//! beside them. After a run the same list shows what the run did to each row.

use iced::widget::{column, container, mouse_area, row, Space};
use iced::{alignment, Color, Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::decide::DecideKind;
use ncrs_space::{CatalogId, Group};
use ncrs_ui_kit::folded_row::folded_row;
use ncrs_ui_kit::format::{ellipsize_end, shown_path, size_compact_gb};
use ncrs_ui_kit::git_state::RunOutcome;
use ncrs_ui_kit::kit::{self, Check};
use ncrs_ui_kit::page_scroll::page_scroll_tracked_padded;
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
use ncrs_ui_kit::size_row::{
    result_row_header, size_row_ext, CheckTone, ResultRowHeader, SizeRow, SizeRowExt,
};
use ncrs_ui_kit::space_group_head::{space_group_head, SpaceGroupHead};
use ncrs_ui_kit::theme::{self, font_size, size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::rows::{matches_filter, DisplayRow, RowKind, GROUP_ORDER};
use crate::state::{CursorKey, State};
use crate::texts::{
    fill_count, fill_count_size, fill_size, group_title, row_check, row_name, row_reason, skip_text,
};
use crate::update::LIST_ID;

pub fn group_color(group: Group, palette: &Palette) -> Color {
    match group {
        Group::Safe => theme::space::safe(palette),
        Group::Worktrees => theme::space::worktrees(),
        Group::Decide => theme::space::decide(),
        Group::InUse => theme::space::in_use(palette),
    }
}

/// The column of the buttons exists only when a row of the list has one: a row a run skipped,
/// or, outside a result, a folder the user decides about.
fn has_actions(state: &State) -> bool {
    match state.result() {
        Some(done) => done.log.rows.iter().any(|row| row.outcome.is_err()),
        None => state
            .rows()
            .iter()
            .any(|row| row.group == Group::Decide && row.can_trash()),
    }
}

/// How many characters of the folder list of the merged row fit under its name.
const BUILD_FOLDERS_CHARS: usize = 44;

/// The folders of the merged Rust-build row, after the shared folder they lie in.
fn build_folders(row: &DisplayRow, ctx: ViewCtx<'_>) -> String {
    let names: Vec<String> = row
        .members
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    let shared = row.path.parent().unwrap_or(&row.path);
    let all = format!("{}/{}", shown_path(shared, ctx.home), names.join(", "));
    ellipsize_end(&all, BUILD_FOLDERS_CHARS)
}

/// The folders under the merged Rust-build row, once opened; the row itself is one line.
fn build_parts<'a>(
    row: &'a DisplayRow,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let entries = state
        .scan()
        .map(|scan| scan.entries.as_slice())
        .unwrap_or_default();
    let parts: Vec<(String, u64)> = row
        .entries
        .iter()
        .filter_map(|place| entries.get(*place))
        .map(|entry| (row_part_name(&entry.path), entry.size.bytes))
        .collect();
    let in_result = state.result().is_some();
    column(parts.into_iter().map(|(name, bytes)| {
        size_row_ext(
            SizeRow {
                check: None,
                name,
                path: String::new(),
                size_text: size_compact_gb(bytes, ctx.lang),
                fraction: bytes as f32 / row.bytes.max(1) as f32,
                color: group_color(row.group, ctx.palette),
                reason: String::new(),
                outcome: None,
                cursor: false,
                on_press: None,
                on_toggle: None,
            },
            SizeRowExt {
                check_column: in_result,
                slim: !in_result,
                action_column: has_actions(state),
                ..SizeRowExt::default()
            },
            ctx.palette,
        )
    }))
    .into()
}

fn row_part_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn one_row<'a>(
    row: &'a DisplayRow,
    biggest: u64,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let is_cursor = state.cursor == Some(CursorKey::Row(row.path.clone()));
    let in_result = state.result().is_some();
    let check = if in_result {
        None
    } else if row.is_deletable() {
        Some(if state.is_ticked(row) {
            Check::On
        } else {
            Check::Off
        })
    } else {
        Some(Check::Off)
    };
    let (name, path, chip) = match &row.kind {
        RowKind::Worktree(branch) => (
            shown_path(&row.path, ctx.home),
            String::new(),
            Some(branch.clone()),
        ),
        RowKind::Catalog(CatalogId::CargoTargetHome) => {
            (row_name(row, ctx.lang), build_folders(row, ctx), None)
        }
        _ => (
            row_name(row, ctx.lang),
            shown_path(&row.path, ctx.home),
            None,
        ),
    };
    let mut ext = SizeRowExt {
        chip,
        inline_path: true,
        result_layout: in_result,
        unavailable: row.group == Group::InUse,
        slim: !in_result,
        ..SizeRowExt::default()
    };
    let mut reason = row_reason(row, ctx.lang);
    let mut outcome = None;
    if let Some(result) = state.result() {
        match result.outcome_of(row) {
            Some(Ok(freed)) => {
                ext.gone = true;
                outcome = Some((
                    RunOutcome::Updated,
                    fill_size(Msg::SpaceResultRowDeleted, freed, ctx.lang),
                ));
            }
            Some(Err(skip)) => {
                let kind = if matches!(skip, ncrs_space::Skip::Failed(_)) {
                    RunOutcome::Failed
                } else {
                    RunOutcome::Skipped
                };
                outcome = Some((kind, skip_text(skip, ctx.lang)));
                ext.action_column = true;
                ext.action = Some((ctx.lang.text(Msg::SpaceRetry).to_owned(), Message::Retry));
            }
            None => {
                reason = match (&row.kind, row.group) {
                    (_, Group::InUse) => row.held_by.first().map_or(reason, |holder| {
                        fill_template(
                            ctx.lang.text(Msg::SpaceResultRowInUse),
                            &[("{tool}", &holder.name)],
                        )
                    }),
                    (RowKind::Place(DecideKind::ModelCache), _) => {
                        ctx.lang.text(Msg::SpaceResultRowUntouchedModels).to_owned()
                    }
                    _ => ctx.lang.text(Msg::SpaceResultRowUntouched).to_owned(),
                };
            }
        }
    } else {
        ext.check = row_check(row, ctx.processes_known, ctx.lang)
            .filter(|(tone, _)| *tone != CheckTone::Ok || matches!(row.kind, RowKind::Worktree(_)));
        if row.group == Group::Decide && row.can_trash() {
            ext.action = Some((
                ctx.lang.text(Msg::SpaceViewDetails).to_owned(),
                Message::RowOpened(row.path.clone()),
            ));
        }
    }
    ext.action_column = has_actions(state);
    let built = size_row_ext(
        SizeRow {
            check,
            name,
            path,
            size_text: size_compact_gb(row.bytes, ctx.lang),
            fraction: row.bytes as f32 / biggest.max(1) as f32,
            color: group_color(row.group, ctx.palette),
            reason,
            outcome,
            cursor: is_cursor,
            on_press: Some(Message::RowPressed(row.path.clone())),
            on_toggle: row
                .is_deletable()
                .then(|| Message::RowToggled(row.path.clone())),
        },
        ext,
        ctx.palette,
    );
    let framed = if is_cursor {
        container(built).id(FOCUSED_ROW_ID).into()
    } else {
        built
    };
    mouse_area(framed)
        .on_right_press(Message::OpenMenuAt(row.path.clone()))
        .on_double_click(Message::Enter)
        .into()
}

/// The one line the small rows of a group fold into: their count and sum, the box that ticks
/// them all, and an arrow that says whether they are listed.
fn small_row<'a>(group: Group, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let rows = state.small_rows(group);
    let bytes = rows
        .iter()
        .fold(0, |sum: u64, row| sum.saturating_add(row.bytes));
    let (ticked, tickable) = state.small_ticks(group);
    let check = if tickable == 0 || ticked == 0 {
        Check::Off
    } else if ticked == tickable {
        Check::On
    } else {
        Check::Mixed
    };
    let is_cursor = state.cursor == Some(CursorKey::Small(group));
    let arrow = if state.small_open.contains(&group) {
        "\u{25be}"
    } else {
        "\u{25b8}"
    };
    let built = size_row_ext(
        SizeRow {
            check: Some(check),
            name: format!(
                "{arrow} {}",
                fill_count(Msg::SpaceSmallRows, rows.len(), ctx.lang)
            ),
            path: String::new(),
            size_text: size_compact_gb(bytes, ctx.lang),
            fraction: 0.0,
            color: group_color(group, ctx.palette),
            reason: String::new(),
            outcome: None,
            cursor: is_cursor,
            on_press: Some(Message::SmallToggled(group)),
            on_toggle: (tickable > 0).then_some(Message::SmallTicked(group)),
        },
        SizeRowExt {
            slim: true,
            inline_path: true,
            unavailable: group == Group::InUse,
            action_column: has_actions(state),
            ..SizeRowExt::default()
        },
        ctx.palette,
    );
    if is_cursor {
        container(built).id(FOCUSED_ROW_ID).into()
    } else {
        built
    }
}

/// What the head of a group says next to its title.
fn head_hint(group: Group, state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let in_result = state.result().is_some();
    Some(match group {
        Group::Safe if in_result => ctx.lang.text(Msg::SpaceGroupSafeResultHint).to_owned(),
        Group::Safe => return None,
        Group::Worktrees => {
            let roots = state.scan().map(|scan| scan.worktree_roots.as_slice())?;
            let first = roots.first()?;
            let total_count: usize = roots.iter().map(|root| root.total.count).sum();
            let total_bytes: u64 = roots.iter().map(|root| root.total.bytes).sum();
            let kept: usize = roots.iter().map(|root| root.kept.count).sum();
            let (message, place) = if roots.len() == 1 {
                (
                    Msg::SpaceGroupWorktreesHint,
                    ("{folder}", shown_path(&first.folder, ctx.home)),
                )
            } else {
                (
                    Msg::SpaceGroupWorktreesManyHint,
                    ("{folders}", roots.len().to_string()),
                )
            };
            fill_template(
                ctx.lang.text(message),
                &[
                    (place.0, &place.1),
                    ("{total}", &total_count.to_string()),
                    ("{size}", &size_compact_gb(total_bytes, ctx.lang)),
                    ("{kept}", &kept.to_string()),
                ],
            )
        }
        Group::Decide if in_result => ctx.lang.text(Msg::SpaceGroupDecideResultHint).to_owned(),
        Group::Decide => ctx.lang.text(Msg::SpaceGroupDecideHint).to_owned(),
        Group::InUse => ctx.lang.text(Msg::SpaceGroupInUseHint).to_owned(),
    })
}

/// The box of a head: on, off or partly, of the rows the group lets the user tick.
fn head_box<'a>(group: Group, state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    if state.result().is_some() {
        return None;
    }
    match group {
        Group::Safe | Group::Worktrees => {
            let rows = state.group_rows(group).count();
            let ticked = state.ticked_count(group);
            let shown = if ticked == 0 {
                Check::Off
            } else if ticked == rows {
                Check::On
            } else {
                Check::Mixed
            };
            Some(kit::checkbox(
                shown,
                Some(Message::HeadTicked(group)),
                ctx.palette,
            ))
        }
        Group::InUse => Some(kit::checkbox_unavailable(ctx.palette)),
        Group::Decide => Some(kit::checkbox(Check::Off, None, ctx.palette)),
    }
}

fn group_view<'a>(
    group: Group,
    biggest: u64,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let rows: Vec<&DisplayRow> = state
        .group_rows(group)
        .filter(|row| matches_filter(row, state.filter()))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let in_result = state.result().is_some();
    let title = if in_result && group == Group::Safe {
        ctx.lang.text(Msg::SpaceGroupSafeResult).to_owned()
    } else {
        group_title(group, ctx.lang)
    };
    let bytes: u64 = rows
        .iter()
        .fold(0, |sum: u64, row| sum.saturating_add(row.bytes));
    let sum_text = if in_result && group == Group::Safe {
        fill_template(
            ctx.lang.text(Msg::SpaceGroupSafeResultSum),
            &[
                ("{freed}", &size_compact_gb(state.freed_in(group), ctx.lang)),
                (
                    "{left}",
                    &size_compact_gb(bytes.saturating_sub(state.freed_in(group)), ctx.lang),
                ),
            ],
        )
    } else {
        size_compact_gb(bytes, ctx.lang)
    };
    let run_sum = in_result && group == Group::Safe;
    let head = space_group_head(
        SpaceGroupHead {
            title,
            tint: group_color(group, ctx.palette),
            subtitle: head_hint(group, state, ctx).unwrap_or_default(),
            trailing: if run_sum {
                sum_text.clone()
            } else {
                String::new()
            },
            count: if run_sum { 0 } else { rows.len() },
            sum: if run_sum { String::new() } else { sum_text },
            open: !state.is_folded(group),
            has_focus: state.cursor == Some(CursorKey::Head(group)),
            on_toggle: Message::HeadToggled(group),
        },
        head_box(group, state, ctx),
        ctx.palette,
    );
    let mut body = column![head];
    if in_result && group == Group::Worktrees {
        if !state.is_folded(group) {
            body = body.push(worktree_summary(state, ctx));
        }
    } else if !state.is_folded(group) {
        let (big_places, small) = state.split_small(group);
        let big: Vec<&DisplayRow> = big_places
            .into_iter()
            .filter_map(|place| state.rows().get(place))
            .collect();
        let shown = state.row_limit(group);
        let hidden: Vec<&DisplayRow> = big.iter().skip(shown).copied().collect();
        for row in big.into_iter().take(shown) {
            body = body.push(one_row(row, biggest, state, ctx));
            let opened =
                row.kind == RowKind::Catalog(CatalogId::CargoTargetHome) && state.builds_expanded;
            if opened && !in_result {
                body = body.push(build_parts(row, state, ctx));
            }
        }
        if !hidden.is_empty() {
            let hidden_bytes = hidden
                .iter()
                .fold(0, |sum: u64, row| sum.saturating_add(row.bytes));
            body = body.push(folded_row(
                &fill_count_size(
                    Msg::SpaceGroupMoreWorktrees,
                    hidden.len(),
                    hidden_bytes,
                    ctx.lang,
                ),
                "\u{2192}",
                ctx.lang.text(Msg::SpaceGroupExpand),
                Message::ExpandWorktrees,
                ctx.palette,
            ));
        }
        if !small.is_empty() {
            body = body.push(small_row(group, state, ctx));
            if state.small_open.contains(&group) {
                for row in state.small_rows(group) {
                    body = body.push(one_row(row, biggest, state, ctx));
                }
            }
        }
    }
    Some(body.into())
}

/// After a run the worktrees are two lines: those removed or still there, and those that stay.
fn worktree_summary<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let removed: Vec<&DisplayRow> = state
        .group_rows(Group::Worktrees)
        .filter(|row| state.is_done(row))
        .collect();
    let there: Vec<&DisplayRow> = state
        .group_rows(Group::Worktrees)
        .filter(|row| !state.is_done(row))
        .collect();
    let bytes_of = |rows: &[&DisplayRow]| rows.iter().fold(0, |sum, row| sum + row.bytes);
    let biggest = state
        .rows()
        .iter()
        .map(|row| row.bytes)
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let line = |name: String,
                path: String,
                reason: String,
                bytes: u64,
                gone: bool,
                action: Option<(String, Message)>,
                palette: &Palette| {
        size_row_ext(
            SizeRow {
                check: None,
                name,
                path,
                size_text: size_compact_gb(bytes, ctx.lang),
                fraction: bytes as f32 / biggest,
                color: group_color(Group::Worktrees, palette),
                reason,
                outcome: None,
                cursor: false,
                on_press: None,
                on_toggle: None,
            },
            SizeRowExt {
                gone,
                result_layout: true,
                action_column: true,
                action,
                ..SizeRowExt::default()
            },
            palette,
        )
    };
    let folder = state
        .scan()
        .and_then(|scan| scan.worktree_roots.first())
        .map(|root| shown_path(&root.folder, ctx.home))
        .unwrap_or_default();
    let mut lines = column![];
    if !removed.is_empty() {
        lines = lines.push(line(
            fill_template(
                ctx.lang.text(Msg::SpaceResultWorktreesDone),
                &[
                    ("{count}", &removed.len().to_string()),
                    ("{size}", &size_compact_gb(bytes_of(&removed), ctx.lang)),
                ],
            ),
            folder.clone(),
            String::new(),
            bytes_of(&removed),
            true,
            None,
            ctx.palette,
        ));
    }
    if !there.is_empty() {
        lines = lines.push(line(
            fill_count(Msg::SpaceResultWorktreesClean, there.len(), ctx.lang),
            folder.clone(),
            fill_template(
                ctx.lang.text(Msg::SpaceResultRowStillThere),
                &[(
                    "{key}",
                    &ctx.keys.label(crate::shortcuts::Shortcut::RemoveWorktrees),
                )],
            ),
            bytes_of(&there),
            false,
            (!ctx.store_build).then(|| {
                (
                    ctx.lang.text(Msg::SpaceRemoveRow).to_owned(),
                    Message::RemoveWorktrees,
                )
            }),
            ctx.palette,
        ));
    }
    if let Some(scan) = state.scan() {
        let kept: usize = scan.worktree_roots.iter().map(|root| root.kept.count).sum();
        let kept_bytes: u64 = scan.worktree_roots.iter().map(|root| root.kept.bytes).sum();
        if kept > 0 {
            lines = lines.push(line(
                fill_count(Msg::SpaceResultWorktreesStay, kept, ctx.lang),
                ctx.lang.text(Msg::SpaceResultWorktreesStayWhy).to_owned(),
                ctx.lang.text(Msg::SpaceResultRowStay).to_owned(),
                kept_bytes,
                false,
                None,
                ctx.palette,
            ));
        }
    }
    lines.into()
}

fn groups<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let biggest = state.rows().iter().map(|row| row.bytes).max().unwrap_or(0);
    let shown: Vec<Element<'a, Message>> = GROUP_ORDER
        .iter()
        .filter_map(|group| group_view(*group, biggest, state, ctx))
        .collect();
    if shown.is_empty() {
        let note = if state.is_measuring() || state.scan().is_none() {
            String::new()
        } else {
            ctx.lang.text(Msg::SpaceEmpty).to_owned()
        };
        return container(page_line(note, font_size::BODY, ctx.palette.dim_text))
            .padding(spacing::XXL)
            .into();
    }
    column(shown).width(Length::Fill).into()
}

fn column_header<'a>(state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let word = |msg: Msg| ctx.lang.text(msg).to_owned();
    if state.result().is_some() {
        return result_row_header(
            ResultRowHeader {
                name: word(Msg::SpaceColumnName),
                folder: word(Msg::SpaceColumnPlace),
                size: word(Msg::SpaceColumnSize),
                result: word(Msg::SpaceColumnResult),
                action_column: true,
            },
            ctx.palette,
        );
    }
    Space::new().into()
}

/// Where the safe things go, and the way to the rules.
fn footer<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut line = row![]
        .spacing(spacing::XL)
        .align_y(alignment::Vertical::Center);
    let note = if state.result().is_some() {
        Msg::SpaceResultNote
    } else {
        Msg::SpacePermanentNote
    };
    line = line.push(page_line(
        ctx.lang.text(note),
        font_size::SMALL,
        palette.dim_text,
    ));
    if state.result().is_none() {
        line = line
            .push(Space::new().width(Length::Fill))
            .push(kit::text_link(
                ctx.lang.text(Msg::SpaceRulesOpen),
                Message::ShowRules,
                palette,
            ));
    }
    column![
        theme::horizontal_rule(palette.border_inactive),
        container(line)
            .padding([spacing::M, spacing::XL])
            .width(Length::Fill),
    ]
    .into()
}

/// The scrolling groups with their column header and summary, and the Hermes pane beside them.
pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let scroll = page_scroll_tracked_padded(
        LIST_ID,
        groups(state, ctx),
        Padding::ZERO,
        Message::ListScrolled,
    );
    let list = column![
        column_header(state, ctx),
        container(scroll).width(Length::Fill).height(Length::Fill),
        footer(state, ctx),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    let mut page = row![list].height(Length::Fill);
    if state.result().is_some() {
        page = page.push(
            container(super::pane::view(state, ctx))
                .width(size::DETAIL_PANE)
                .height(Length::Fill),
        );
    }
    page.into()
}
