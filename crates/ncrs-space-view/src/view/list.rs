//! The groups and their rows, the empty note, the summary under them and the detail pane
//! beside them. After a run the same list shows what the run did to each row.

use iced::widget::{column, container, mouse_area, row, Space};
use iced::{alignment, Color, Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::decide::DecideKind;
use ncrs_space::{CatalogId, Group};
use ncrs_ui_kit::folded_row::folded_row;
use ncrs_ui_kit::format::{shown_path, size_compact_gb};
use ncrs_ui_kit::git_state::RunOutcome;
use ncrs_ui_kit::kit::{self, Check};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, with_room};
use ncrs_ui_kit::page_scroll::page_scroll_floating;
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::size_row::{
    result_row_header, size_row_ext, CheckTone, ResultRowHeader, SizeRow, SizeRowExt,
};
use ncrs_ui_kit::space_group_head::{space_group_head, SpaceGroupHead};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use super::bar_between;
use crate::ctx::ViewCtx;
use crate::decide::DecideArea;
use crate::message::{Message, Ui};
use crate::panes::{size_of, tab_stops, Split};
use crate::rows::{matches_filter, DisplayRow, RowKind, SpaceStop, GROUP_ORDER};
use crate::shortcuts::Shortcut;
use crate::state::{RunStatus, State};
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

/// The column of the buttons exists when a row of the list has one: a folder the user decides
/// about. In a result and during a run it is there too, as the head of those columns has it.
fn has_actions(state: &State) -> bool {
    state.in_run_view()
        || state
            .rows()
            .iter()
            .any(|row| row.group == Group::Decide && row.can_trash())
}

/// The folders of the merged Rust-build row, after the shared folder they lie in.
fn build_folders(row: &DisplayRow, ctx: ViewCtx<'_>) -> String {
    let names: Vec<String> = row
        .members
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    let shared = row.path.parent().unwrap_or(&row.path);
    format!("{}/{}", shown_path(shared, ctx.home), names.join(", "))
}

/// The list that is drawn, with the line that has the cursor. While a bar has the keys no line
/// is green.
struct List<'a> {
    state: &'a State,
    ctx: ViewCtx<'a>,
    biggest: u64,
    cursor: Option<SpaceStop>,
}

impl<'a> List<'a> {
    fn of(state: &'a State, ctx: ViewCtx<'a>) -> Self {
        let has_keys = state.focus.has_keys(DecideArea::List, &tab_stops(state));
        let stops = state.stops();
        let cursor = state.page.list().cursor(&stops).filter(|_| has_keys);
        Self {
            state,
            ctx,
            biggest: state.rows().iter().map(|row| row.bytes).max().unwrap_or(0),
            cursor: cursor.map(|stop| stop.key.clone()),
        }
    }

    fn is_on(&self, line: &SpaceStop) -> bool {
        self.cursor.as_ref() == Some(line)
    }
}

fn sum_of(rows: &[&DisplayRow]) -> u64 {
    rows.iter()
        .fold(0, |sum: u64, row| sum.saturating_add(row.bytes))
}

/// What the list says about a row while a run is on the page, or after it.
enum RowRun<'a> {
    /// The run took the row: deleted.
    Done(u64),
    Skipped(&'a ncrs_space::Skip),
    Deleting,
    Waiting,
    /// The run did not reach the row.
    Untouched,
}

fn row_run<'a>(state: &'a State, row: &DisplayRow) -> Option<RowRun<'a>> {
    if let Some(running) = state.running() {
        return Some(match running.status_of(row) {
            RunStatus::Done(freed) => RowRun::Done(freed),
            RunStatus::Skipped(skip) => RowRun::Skipped(skip),
            RunStatus::Deleting => RowRun::Deleting,
            RunStatus::Waiting => RowRun::Waiting,
            RunStatus::NotInRun => RowRun::Untouched,
        });
    }
    let result = state.result()?;
    Some(match result.outcome_of(row) {
        Some(Ok(freed)) => RowRun::Done(freed),
        Some(Err(skip)) => RowRun::Skipped(skip),
        None => RowRun::Untouched,
    })
}

fn one_row<'a>(row: &'a DisplayRow, list: &List<'a>) -> Element<'a, Message> {
    let (state, ctx) = (list.state, list.ctx);
    let line = row.stop();
    let is_cursor = list.is_on(&line);
    let in_run = state.in_run_view();
    let shown_run = row_run(state, row);
    let finished = matches!(shown_run, Some(RowRun::Done(_)));
    let check = if state.running().is_some() || finished {
        None
    } else if state.can_tick(row) {
        Some(if state.is_ticked(row) {
            Check::On
        } else {
            Check::Off
        })
    } else if in_run {
        None
    } else {
        Some(Check::Off)
    };
    let (name, path, chip) = match &row.kind {
        RowKind::Worktree(branch) => (
            crate::rows::folder_name(&row.path),
            row.path
                .parent()
                .map_or_else(String::new, |parent| shown_path(parent, ctx.home)),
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
        result_layout: in_run,
        slim: !in_run,
        page_edge: true,
        ..SizeRowExt::default()
    };
    let mut reason = row_reason(row, ctx.lang);
    let mut outcome = None;
    match shown_run {
        Some(RowRun::Done(freed)) => {
            ext.gone = true;
            outcome = Some((
                RunOutcome::Updated,
                fill_size(Msg::SpaceResultRowDeleted, freed, ctx.lang),
            ));
        }
        Some(RowRun::Skipped(skip)) => {
            let kind = if matches!(skip, ncrs_space::Skip::Failed(_)) {
                RunOutcome::Failed
            } else {
                RunOutcome::Skipped
            };
            outcome = Some((kind, skip_text(skip, ctx.lang)));
        }
        Some(RowRun::Deleting) => {
            outcome = Some((
                RunOutcome::Running,
                ctx.lang.text(Msg::SpaceRunRowDeleting).to_owned(),
            ));
        }
        Some(RowRun::Waiting) => {
            reason = ctx.lang.text(Msg::SpaceRunRowWaiting).to_owned();
        }
        Some(RowRun::Untouched) => {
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
        None => {
            ext.check = row_check(row, ctx.processes_known, ctx.lang).filter(|(tone, _)| {
                *tone != CheckTone::Ok || matches!(row.kind, RowKind::Worktree(_))
            });
        }
    }
    if state.running().is_none() && row.group == Group::Decide && row.can_trash() {
        ext.action = Some((
            ctx.lang.text(Msg::SpaceViewDetails).to_owned(),
            Message::Ui(Ui::OpenRow(row.path.clone())),
        ));
    }
    ext.action_column = has_actions(state);
    let built = size_row_ext(
        SizeRow {
            check,
            name,
            path,
            size_text: size_compact_gb(row.bytes, ctx.lang),
            fraction: row.bytes as f32 / list.biggest.max(1) as f32,
            color: group_color(row.group, ctx.palette),
            reason,
            outcome,
            cursor: is_cursor,
            // On the area below: a press taken in here would hide the double click from it.
            on_press: None,
            on_toggle: state
                .can_tick(row)
                .then(|| Message::Page(PageMessage::Ticked(line.clone()))),
        },
        ext,
        ctx.palette,
    );
    mouse_area(list_row(built, is_cursor))
        .on_press(Message::Page(PageMessage::Pressed(line.clone())))
        .on_right_press(Message::Page(PageMessage::MenuAt(line.clone())))
        .on_double_click(Message::Page(PageMessage::Opened(line)))
        .into()
}

/// The one line the small rows of a group fold into: their count and sum, the box that ticks
/// them all, and an arrow that says whether they are listed.
fn small_row<'a>(group: Group, small: &[&DisplayRow], list: &List<'a>) -> Element<'a, Message> {
    let (state, ctx) = (list.state, list.ctx);
    let line = SpaceStop::Small(group);
    let stops = state.stops_under(&line);
    let marks = state.page.list();
    let has_box = stops.iter().any(|row| marks.is_on(row).is_some());
    let is_cursor = list.is_on(&line);
    let arrow = if state.is_open(&line) {
        "\u{25be}"
    } else {
        "\u{25b8}"
    };
    let built = size_row_ext(
        SizeRow {
            check: Some(marks.check(&stops)),
            name: format!(
                "{arrow} {}",
                fill_count(Msg::SpaceSmallRows, small.len(), ctx.lang)
            ),
            path: String::new(),
            size_text: size_compact_gb(sum_of(small), ctx.lang),
            fraction: 0.0,
            color: group_color(group, ctx.palette),
            reason: String::new(),
            outcome: None,
            cursor: is_cursor,
            on_press: Some(Message::Page(PageMessage::Folded(line.clone()))),
            on_toggle: has_box.then_some(Message::Page(PageMessage::Ticked(line))),
        },
        SizeRowExt {
            slim: true,
            inline_path: true,
            unavailable: group == Group::InUse,
            page_edge: true,
            action_column: has_actions(state),
            ..SizeRowExt::default()
        },
        ctx.palette,
    );
    list_row(built, is_cursor)
}

/// What the head of a group says next to its title.
fn head_hint(group: Group, state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let in_result = state.in_run_view();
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

/// The box of a head: on, off or partly, of the rows the group lets the user tick. In a result
/// the worktrees are two summary lines and have no box; while a run goes nothing can be ticked.
fn head_box<'a>(group: Group, state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    if state.running().is_some() || (state.result().is_some() && group == Group::Worktrees) {
        return None;
    }
    let head = SpaceStop::Head(group);
    let rows = state.stops_under(&head);
    let marks = state.page.list();
    let has_box = rows.iter().any(|row| marks.is_on(row).is_some());
    let tick = Message::Page(PageMessage::Ticked(head));
    let on_press = match group {
        _ if has_box => Some(tick),
        Group::InUse | Group::Decide => None,
        Group::Safe | Group::Worktrees if state.result().is_none() => Some(tick),
        Group::Safe | Group::Worktrees => return None,
    };
    let shown = marks.check(&rows);
    Some(kit::checkbox(shown, on_press, ctx.palette))
}

fn group_view<'a>(group: Group, list: &List<'a>) -> Option<Element<'a, Message>> {
    let (state, ctx) = (list.state, list.ctx);
    let rows: Vec<&DisplayRow> = state
        .group_rows(group)
        .filter(|row| matches_filter(row, state.filter()))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let in_result = state.in_run_view();
    let title = if in_result && group == Group::Safe {
        ctx.lang.text(Msg::SpaceGroupSafeResult).to_owned()
    } else {
        group_title(group, ctx.lang)
    };
    let bytes = sum_of(&rows);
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
    let line = SpaceStop::Head(group);
    let (is_open, is_cursor) = (state.is_open(&line), list.is_on(&line));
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
            open: is_open,
            has_focus: is_cursor,
            on_toggle: Message::Page(PageMessage::Folded(line)),
        },
        head_box(group, state, ctx),
        ctx.palette,
    );
    let mut body = column![list_row(head, is_cursor)];
    if !is_open {
        return Some(body.into());
    }
    if state.lists_apart(group) {
        return Some(body.push(worktree_summary(list)).into());
    }
    let parts = state.group_parts(group);
    for row in parts.shown {
        body = body.push(one_row(row, list));
    }
    if !parts.more.is_empty() {
        let more_stop = SpaceStop::More(group);
        let at_more = list.is_on(&more_stop);
        let more = folded_row(
            &fill_count_size(
                Msg::SpaceGroupMoreWorktrees,
                parts.more.len(),
                sum_of(&parts.more),
                ctx.lang,
            ),
            "\u{2192}",
            ctx.lang.text(Msg::SpaceGroupExpand),
            Message::Page(PageMessage::Folded(more_stop)),
            at_more,
            ctx.palette,
        );
        body = body.push(list_row(more, at_more));
    }
    if !parts.small.is_empty() {
        body = body.push(small_row(group, &parts.small, list));
        if state.is_open(&SpaceStop::Small(group)) {
            for row in parts.small {
                body = body.push(one_row(row, list));
            }
        }
    }
    Some(body.into())
}

/// Says on the line of the removed worktrees how many branches Git did not delete.
fn branch_kept_note(state: &State, ctx: ViewCtx<'_>) -> String {
    match state.result().map_or(0, |done| done.log.branch_kept.len()) {
        0 => String::new(),
        1 => ctx
            .lang
            .text(Msg::SpaceResultWorktreesBranchKeptOne)
            .to_owned(),
        kept => fill_count(Msg::SpaceResultWorktreesBranchKept, kept, ctx.lang),
    }
}

/// After a run the worktrees are two lines: those removed or still there, and those that stay.
fn worktree_summary<'a>(list: &List<'a>) -> Element<'a, Message> {
    let (state, ctx) = (list.state, list.ctx);
    let removed: Vec<&DisplayRow> = state
        .group_rows(Group::Worktrees)
        .filter(|row| state.is_done(row))
        .collect();
    let there: Vec<&DisplayRow> = state
        .group_rows(Group::Worktrees)
        .filter(|row| !state.is_done(row))
        .collect();
    let biggest = list.biggest.max(1) as f32;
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
                page_edge: true,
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
                    ("{size}", &size_compact_gb(sum_of(&removed), ctx.lang)),
                ],
            ),
            folder.clone(),
            branch_kept_note(state, ctx),
            sum_of(&removed),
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
                &[("{key}", &ctx.keys.label(Shortcut::RemoveWorktrees))],
            ),
            sum_of(&there),
            false,
            (!ctx.store_build).then(|| {
                (
                    ctx.lang.text(Msg::SpaceRemoveRow).to_owned(),
                    Message::Ui(Ui::RemoveWorktrees),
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

/// Why the list is empty, and what brings something into it.
fn empty_text(state: &State, ctx: ViewCtx<'_>) -> String {
    let word = |msg: Msg| ctx.lang.text(msg);
    if !state.rows().is_empty() {
        let typed = [("{filter}", state.filter())];
        fill_template(word(Msg::SpaceEmptyFilter), &typed)
    } else if state.is_measuring() {
        word(Msg::SpaceEmptyMeasuring).to_owned()
    } else if state.scan().is_none() || state.measure_unfinished {
        let key = ctx.keys.label(Shortcut::Rescan);
        fill_template(word(Msg::SpaceEmptyStopped), &[("{key}", &key)])
    } else {
        word(Msg::SpaceEmpty).to_owned()
    }
}

fn groups<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let list = List::of(state, ctx);
    let shown: Vec<Element<'a, Message>> = GROUP_ORDER
        .iter()
        .filter_map(|group| group_view(*group, &list))
        .collect();
    if shown.is_empty() {
        let note = empty_text(state, ctx);
        return container(page_line(note, font_size::BODY, ctx.palette.dim_text))
            .padding(spacing::PAGE_INSET)
            .into();
    }
    column(shown).width(Length::Fill).into()
}

fn column_header<'a>(state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let word = |msg: Msg| ctx.lang.text(msg).to_owned();
    if state.in_run_view() {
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
    let note = if state.in_run_view() {
        Msg::SpaceResultNote
    } else {
        Msg::SpacePermanentNote
    };
    line = line.push(page_line(
        ctx.lang.text(note),
        font_size::SMALL,
        palette.dim_text,
    ));
    if !state.in_run_view() {
        line = line
            .push(Space::new().width(Length::Fill))
            .push(kit::text_link(
                ctx.lang.text(Msg::SpaceRulesOpen),
                Message::Ui(Ui::ShowRules),
                palette,
            ));
    }
    container(line)
        .padding([spacing::M, spacing::PAGE_INSET])
        .width(Length::Fill)
        .height(crate::panes::LIST_FOOT)
        .into()
}

/// The scrolling groups with their column header and summary, and the Hermes pane beside them.
pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let scroll = with_room(
        page_scroll_floating(LIST_ID, groups(state, ctx), Padding::ZERO),
        Message::Page,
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
        page = page.push(bar_between(Split::Detail, state, ctx)).push(
            container(super::pane::view(state, ctx))
                .width(size_of(state, ctx.window, ctx.panes, Split::Detail))
                .height(Length::Fill),
        );
    }
    page.into()
}
