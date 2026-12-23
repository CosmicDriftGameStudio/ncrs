use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use iced::widget::operation;
use iced::Task;
use ncrs_fs::transfer::Tick;
use ncrs_i18n::Msg;
use ncrs_space::decide::DecideKind;
use ncrs_space::{Group, MeasureProgress, Scan};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::row_scroll::{row_into_view, FOCUSED_ROW_ID};

use crate::action::Action;
use crate::confirm::ConfirmKind;
use crate::ctx::Ctx;
use crate::decide::{self, DecideMessage};
use crate::delete_flow::{accept, open_confirm, retry, run_finished};
use crate::menu::{menu_items, next_enabled};
use crate::message::{DecideTarget, MenuEntry, Message};
use crate::panes;
use crate::rows::RowKind;
use crate::state::{CursorKey, Measuring, MenuState, State};
use crate::tasks;

/// The id of the scrollable around the groups.
pub const LIST_ID: &str = "space-list";
/// The id of the filter field.
pub const FILTER_ID: &str = "space-filter";

const PAGE_ROWS: usize = 10;

pub type Outcome = (Task<Message>, Vec<Action>);

fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

fn nothing() -> Outcome {
    quiet(Task::none())
}

fn scroll_to_cursor() -> Task<Message> {
    row_into_view(LIST_ID, FOCUSED_ROW_ID)
}

/// Opens the tab and starts measuring the drive.
pub fn open(ctx: &Ctx) -> (State, Task<Message>) {
    let mut state = State::default();
    if let Some(last) = &ctx.last_scan {
        state.take_scan(Arc::clone(last), &ctx.home, ctx.store_build);
    }
    let before = state.scan.clone();
    let task = start_measure(&mut state, ctx, before);
    (state, task)
}

/// Starts a measure; `before` are the rows the list keeps until the measure replaces them.
pub fn start_measure(state: &mut State, ctx: &Ctx, before: Option<Arc<Scan>>) -> Task<Message> {
    if let Some(measuring) = &state.measuring {
        measuring.stop.store(true, Ordering::Relaxed);
    }
    state.scan_run += 1;
    let stop = Arc::new(AtomicBool::new(false));
    state.measuring = Some(Measuring {
        run: state.scan_run,
        stop: Arc::clone(&stop),
        progress: MeasureProgress::default(),
        started: ctx.now,
        found: Vec::new(),
        before,
    });
    state.measure_unfinished = true;
    state.failure = None;
    tasks::measure(state.scan_run, tasks::request_of(ctx), stop)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    if let Some(handled) = panes::bar_key(state, &message, ctx.window, ctx.panes) {
        return handled;
    }
    if panes::takes_the_keys_back(&message) {
        state.set_bar(None);
    }
    if state.decide.is_some() {
        if let Some(handled) = update_decide_keys(state, &message, ctx) {
            return handled;
        }
    }
    match message {
        Message::Up => move_cursor(state, -1),
        Message::Down => move_cursor(state, 1),
        Message::PageUp => move_cursor(state, -(PAGE_ROWS as isize)),
        Message::PageDown => move_cursor(state, PAGE_ROWS as isize),
        Message::First => jump(state, false),
        Message::Last => jump(state, true),
        Message::Left => {
            left(state);
            quiet(scroll_to_cursor())
        }
        Message::Right => {
            if let Some(CursorKey::Head(group)) = state.cursor.clone() {
                if !state.folded.remove(&group) && group == Group::Worktrees {
                    state.worktrees_expanded = true;
                }
            } else if let Some(CursorKey::Small(group)) = state.cursor.clone() {
                state.small_open.insert(group);
            }
            nothing()
        }
        Message::Toggle => {
            toggle_at_cursor(state);
            nothing()
        }
        Message::Enter => enter(state, ctx),
        Message::Escape => escape(state, ctx),
        Message::FocusFilter => {
            state.filter_focused = true;
            quiet(operation::focus(FILTER_ID))
        }
        Message::FilterChanged(text) => {
            state.filter_focused = true;
            state.filter = text;
            keep_cursor_in_view(state);
            nothing()
        }
        Message::FilterSubmitted => {
            state.filter_focused = false;
            nothing()
        }
        Message::OpenMenuKey => {
            if let Some(row) = state.cursor_row() {
                state.menu = Some(MenuState {
                    path: row.path.clone(),
                    cursor: 0,
                });
            }
            nothing()
        }
        Message::DeleteSafe => open_confirm(state, ConfirmKind::Safe, ctx),
        Message::RemoveWorktrees => open_confirm(state, ConfirmKind::Worktrees, ctx),
        Message::DeleteOnlyThis => open_confirm(state, ConfirmKind::One, ctx),
        Message::Rescan => {
            if state.running.is_some() {
                return nothing();
            }
            // A new measure starts from nothing: no row of the earlier one stays until it is
            // found again, and the drive is read fresh.
            state.result = None;
            state.forget_rows();
            let measure = start_measure(state, ctx, None);
            let sort = state
                .decide
                .as_ref()
                .map_or_else(Task::none, |pane| decide::reload(pane, ctx));
            quiet(Task::batch([measure, sort]))
        }
        Message::Retry => retry(state, ctx),
        Message::GrantHome => (Task::none(), vec![Action::GrantHome]),
        Message::ShowInPanelAtCursor => show_in_panel(state),
        Message::RowPressed(path) => {
            state.cursor = Some(CursorKey::Row(path));
            nothing()
        }
        Message::RowToggled(path) => {
            state.cursor = Some(CursorKey::Row(path.clone()));
            toggle_row(state, &path);
            nothing()
        }
        Message::RowOpened(path) => {
            state.cursor = Some(CursorKey::Row(path));
            enter(state, ctx)
        }
        Message::OpenDecide(target) => open_decide(state, target, ctx),
        Message::ExpandWorktrees => {
            state.worktrees_expanded = true;
            nothing()
        }
        Message::LogToggled => {
            state.log_folded = !state.log_folded;
            nothing()
        }
        Message::SmallToggled(group) => {
            state.cursor = Some(CursorKey::Small(group));
            toggle_small_open(state, group);
            nothing()
        }
        Message::SmallTicked(group) => {
            state.cursor = Some(CursorKey::Small(group));
            toggle_small_ticks(state, group);
            nothing()
        }
        Message::ExpandBuilds => {
            state.builds_expanded = true;
            nothing()
        }
        Message::HeadToggled(group) => {
            state.cursor = Some(CursorKey::Head(group));
            toggle_fold(state, group);
            nothing()
        }
        Message::OpenMenuAt(path) => {
            state.cursor = Some(CursorKey::Row(path.clone()));
            state.menu = Some(MenuState { path, cursor: 0 });
            nothing()
        }
        Message::CloseMenu => {
            state.menu = None;
            nothing()
        }
        Message::MenuCursor(index) => {
            if let Some(menu) = &mut state.menu {
                menu.cursor = index;
            }
            nothing()
        }
        Message::MenuUp => step_menu(state, -1),
        Message::MenuDown => step_menu(state, 1),
        Message::MenuEnter => {
            let picked = state.menu.as_ref().and_then(|menu| {
                menu_items(state)
                    .into_iter()
                    .nth(menu.cursor)
                    .filter(|item| item.enabled)
                    .map(|item| item.entry)
            });
            match picked {
                Some(entry) => update(state, Message::MenuPicked(entry), ctx),
                None => nothing(),
            }
        }
        Message::MenuPicked(entry) => {
            state.menu = None;
            match entry {
                MenuEntry::ShowInPanel => show_in_panel(state),
                MenuEntry::DeleteOnlyThis => open_confirm(state, ConfirmKind::One, ctx),
            }
        }
        Message::ListScrolled(offset) => {
            state.list_scroll = offset;
            nothing()
        }
        Message::ScanProgress { run, progress } => {
            if let Some(measuring) = state.measuring.as_mut().filter(|m| m.run == run) {
                measuring.progress = progress;
            }
            nothing()
        }
        Message::ScanFound { run, entry } => {
            if let Some(measuring) = state.measuring.as_mut().filter(|m| m.run == run) {
                measuring.found.push(*entry);
                if state.result.is_none() {
                    state.show_found(&ctx.home, ctx.store_build);
                }
            }
            nothing()
        }
        Message::Scanned { run, scan } => scanned(state, ctx, run, scan),
        Message::ConfirmCancel => {
            state.confirm = None;
            nothing()
        }
        Message::ConfirmAccept => accept(state, ctx),
        Message::ConfirmEnter => match state.confirm.as_ref().map(|confirm| confirm.focus) {
            Some(ConfirmFocus::Confirm) => accept(state, ctx),
            Some(ConfirmFocus::Cancel) => {
                state.confirm = None;
                nothing()
            }
            None => nothing(),
        },
        Message::ConfirmSwitchFocus => {
            if let Some(confirm) = &mut state.confirm {
                confirm.focus = match confirm.focus {
                    ConfirmFocus::Cancel => ConfirmFocus::Confirm,
                    ConfirmFocus::Confirm => ConfirmFocus::Cancel,
                };
            }
            nothing()
        }
        Message::ConfirmWithWorktreesToggled => {
            if let Some(confirm) = state.confirm.as_mut() {
                if confirm.offers_worktrees(ctx.store_build) {
                    confirm.with_worktrees = !confirm.with_worktrees;
                } else if confirm.asks_about_in_use() {
                    confirm.with_in_use = !confirm.with_in_use;
                }
            }
            nothing()
        }
        Message::ConfirmInUseToggled => {
            if let Some(confirm) = state.confirm.as_mut().filter(|c| c.asks_about_in_use()) {
                confirm.with_in_use = !confirm.with_in_use;
            }
            nothing()
        }
        Message::RunProgress { run, done } => {
            let Some(running) = state.running.as_mut().filter(|r| r.run == run) else {
                return nothing();
            };
            running.done = done;
            let tick = Tick::items(done, running.total);
            (Task::none(), vec![Action::SetJobProgress(tick)])
        }
        Message::RunRow { run, row } => {
            let Some(running) = state.running.as_mut().filter(|r| r.run == run) else {
                return nothing();
            };
            running.rows.push(*row);
            running.done = running.rows.len();
            let tick = Tick::items(running.done, running.total);
            (Task::none(), vec![Action::SetJobProgress(tick)])
        }
        Message::RunFinished(finished) => run_finished(state, ctx, finished),
        Message::CloseResult => {
            state.settle_result(&ctx.home, ctx.store_build);
            nothing()
        }
        Message::LogRead(lines) => {
            if let Some(result) = state.result.as_mut() {
                result.log_run = ncrs_space::parse_log(&lines.join("\n")).pop();
            }
            nothing()
        }
        Message::ShowRules => {
            state.show_rules = true;
            nothing()
        }
        Message::HideRules => {
            state.show_rules = false;
            nothing()
        }
        Message::HeadTicked(group) => {
            state.cursor = Some(CursorKey::Head(group));
            toggle_at_cursor(state);
            nothing()
        }
        Message::Decide(inner) => update_decide(state, inner, ctx),
        Message::Split(bar) => panes::split(state, bar, ctx.window, ctx.panes),
        Message::NextStop => panes::move_stop(state, true),
        Message::PreviousStop => panes::move_stop(state, false),
        Message::BarCoarse(_) => nothing(),
    }
}

/// While the decide pane is open the keys of the list drive it.
fn update_decide_keys(state: &mut State, message: &Message, ctx: &Ctx) -> Option<Outcome> {
    let inner = match message {
        Message::Up => DecideMessage::Up,
        Message::Down => DecideMessage::Down,
        Message::PageUp => DecideMessage::PageUp,
        Message::PageDown => DecideMessage::PageDown,
        Message::First => DecideMessage::First,
        Message::Last => DecideMessage::Last,
        Message::Toggle => DecideMessage::Toggle,
        Message::Enter => DecideMessage::Enter,
        Message::Left | Message::Right => return Some(nothing()),
        Message::Escape => {
            state.decide = None;
            return Some(nothing());
        }
        Message::DeleteSafe | Message::RemoveWorktrees | Message::DeleteOnlyThis => {
            return Some(nothing());
        }
        _ => return None,
    };
    Some(update_decide(state, inner, ctx))
}

fn update_decide(state: &mut State, message: DecideMessage, ctx: &Ctx) -> Outcome {
    if let Some(handled) = decide::side_update(state, &message, ctx) {
        return handled;
    }
    match &message {
        DecideMessage::Trashed { paths, .. } => {
            state.remove_entries(paths, &ctx.home, ctx.store_build);
        }
        DecideMessage::Undone(_) => state.restored_unshown = true,
        _ => {}
    }
    let undone = matches!(message, DecideMessage::Undone(_));
    let (task, actions) = match state.decide.as_mut() {
        Some(pane) => decide::update(pane, message, ctx),
        // The list and a result have no pane, yet the undo key and its answer are theirs too.
        None if ctx.can_undo_trash && matches!(message, DecideMessage::Undo) => {
            (Task::none(), vec![Action::UndoTrash])
        }
        None => nothing(),
    };
    if !undone || state.running().is_some() {
        return (task, actions);
    }
    let before = state.scan_without_deleted().or_else(|| state.scan.clone());
    let measure = start_measure(state, ctx, before);
    (Task::batch([task, measure]), actions)
}

fn move_cursor(state: &mut State, step: isize) -> Outcome {
    let count = state.items().len();
    if count == 0 {
        return nothing();
    }
    let at = state.cursor_index().unwrap_or(0);
    state.set_cursor_index(at.saturating_add_signed(step));
    quiet(scroll_to_cursor())
}

fn jump(state: &mut State, to_end: bool) -> Outcome {
    let count = state.items().len();
    state.set_cursor_index(if to_end { count.saturating_sub(1) } else { 0 });
    quiet(scroll_to_cursor())
}

fn keep_cursor_in_view(state: &mut State) {
    if state.cursor_index().is_none() {
        state.set_cursor_index(0);
    }
}

/// On a head: closes the group. On a row: goes to the head of its group.
fn left(state: &mut State) {
    match state.cursor.clone() {
        Some(CursorKey::Head(group)) => {
            state.folded.insert(group);
        }
        Some(CursorKey::Small(group)) => {
            if !state.small_open.remove(&group) {
                state.cursor = Some(CursorKey::Head(group));
            }
        }
        Some(CursorKey::Row(path)) => {
            if let Some(group) = state.row_by_path(&path).map(|row| row.group) {
                let in_small = state.small_rows(group).iter().any(|row| row.path == path);
                state.cursor = Some(if in_small {
                    CursorKey::Small(group)
                } else {
                    CursorKey::Head(group)
                });
            }
        }
        None => {}
    }
}

fn toggle_fold(state: &mut State, group: Group) {
    if !state.folded.remove(&group) {
        state.folded.insert(group);
    }
}

fn toggle_row(state: &mut State, path: &std::path::Path) {
    let on = state.is_path_ticked(path);
    state.set_ticked(path, !on);
}

/// On a row: ticks or unticks it. On a head: ticks the whole group, or unticks it when all of it was ticked.
fn toggle_at_cursor(state: &mut State) {
    match state.cursor.clone() {
        Some(CursorKey::Row(path)) => toggle_row(state, &path),
        Some(CursorKey::Small(group)) => toggle_small_ticks(state, group),
        Some(CursorKey::Head(group)) => {
            let paths: Vec<PathBuf> = state
                .group_rows(group)
                .filter(|row| state.can_tick(row) && !state.is_done(row))
                .map(|row| row.path.clone())
                .collect();
            toggle_paths(state, paths);
        }
        None => {}
    }
}

/// Ticks all the paths, or unticks them when all of them were ticked.
fn toggle_paths(state: &mut State, paths: Vec<PathBuf>) {
    let all_ticked = paths.iter().all(|path| state.is_path_ticked(path));
    for path in paths {
        state.set_ticked(&path, !all_ticked);
    }
}

fn toggle_small_ticks(state: &mut State, group: Group) {
    let paths: Vec<PathBuf> = state
        .small_rows(group)
        .into_iter()
        .filter(|row| state.can_tick(row))
        .map(|row| row.path.clone())
        .collect();
    toggle_paths(state, paths);
}

fn toggle_small_open(state: &mut State, group: Group) {
    if !state.small_open.remove(&group) {
        state.small_open.insert(group);
    }
}

fn enter(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.result.is_some() {
        if let Some(CursorKey::Head(group)) = state.cursor.clone() {
            toggle_fold(state, group);
            return nothing();
        }
        return show_in_panel(state);
    }
    match state.cursor.clone() {
        Some(CursorKey::Head(group)) => {
            toggle_fold(state, group);
            nothing()
        }
        Some(CursorKey::Small(group)) => {
            toggle_small_open(state, group);
            nothing()
        }
        Some(CursorKey::Row(path)) => {
            let Some(row) = state.row_by_path(&path) else {
                return nothing();
            };
            if row.group != Group::Decide || !row.can_trash() {
                return nothing();
            }
            let is_downloads = row.kind == RowKind::Downloads;
            let (pane, task) = decide::open(path, is_downloads, ctx);
            state.decide = Some(pane);
            quiet(task)
        }
        None => nothing(),
    }
}

/// Settles a result that is up, then opens the folder now, or when the measure that runs ends.
fn open_decide(state: &mut State, target: DecideTarget, ctx: &Ctx) -> Outcome {
    if state.result.is_some() {
        state.settle_result(&ctx.home, ctx.store_build);
    }
    if state.measuring.is_some() {
        state.pending_decide = Some(target);
        return nothing();
    }
    open_target(state, target, ctx)
}

fn open_target(state: &mut State, target: DecideTarget, ctx: &Ctx) -> Outcome {
    let found = state.rows.iter().find(|row| match target {
        DecideTarget::Downloads => row.kind == RowKind::Downloads,
        DecideTarget::SessionLogs => row.kind == RowKind::Place(DecideKind::SessionLogs),
    });
    let Some(path) = found.map(|row| row.path.clone()) else {
        return nothing();
    };
    state.cursor = Some(CursorKey::Row(path));
    enter(state, ctx)
}

/// The first of: the menu, the dialog, the filter, the decide pane, the log, the result, a
/// run or measure that goes on, a filter text. Nothing left: the tab may close.
fn escape(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.menu.take().is_some() || state.confirm.take().is_some() {
        return nothing();
    }
    if state.show_rules {
        state.show_rules = false;
        return nothing();
    }
    if state.filter_focused {
        state.filter_focused = false;
        return nothing();
    }
    if state.decide.take().is_some() {
        return nothing();
    }
    if state.result.is_some() {
        state.settle_result(&ctx.home, ctx.store_build);
        return nothing();
    }
    if state.running.is_some() || state.measuring.is_some() {
        state.stop_all();
        return nothing();
    }
    if !state.filter.is_empty() {
        state.filter.clear();
        keep_cursor_in_view(state);
        return nothing();
    }
    (Task::none(), vec![Action::Closed])
}

fn step_menu(state: &mut State, step: isize) -> Outcome {
    let items = menu_items(state);
    if let Some(menu) = &mut state.menu {
        menu.cursor = next_enabled(&items, menu.cursor, step);
    }
    nothing()
}

fn show_in_panel(state: &State) -> Outcome {
    if let Some(pane) = state.decide() {
        return (
            Task::none(),
            vec![Action::ShowInPanel(pane.panel_path().to_path_buf())],
        );
    }
    match state.menu_path().or_else(|| state.cursor_path()) {
        Some(path) => (Task::none(), vec![Action::ShowInPanel(path.to_path_buf())]),
        None => nothing(),
    }
}

fn scanned(state: &mut State, ctx: &Ctx, run: u64, scan: Option<Arc<ncrs_space::Scan>>) -> Outcome {
    if state
        .measuring
        .as_ref()
        .is_none_or(|measuring| measuring.run != run)
    {
        return nothing();
    }
    let stopped = state
        .measuring
        .as_ref()
        .is_some_and(|measuring| measuring.stop.load(Ordering::Relaxed));
    let before = state
        .measuring
        .take()
        .and_then(|measuring| measuring.before);
    match scan {
        Some(measured) => {
            state.measure_unfinished = false;
            if std::mem::take(&mut state.restored_unshown) {
                state.take_scan_under_result(Arc::clone(&measured), &ctx.home, ctx.store_build);
            } else {
                state.take_scan(Arc::clone(&measured), &ctx.home, ctx.store_build);
            }
            let (task, mut actions) = match state.pending_decide.take() {
                Some(target) => open_target(state, target, ctx),
                None => nothing(),
            };
            actions.insert(0, Action::Measured(measured));
            (task, actions)
        }
        None => {
            state.pending_decide = None;
            if state.result.is_none() {
                state.show_before(before, &ctx.home, ctx.store_build);
            }
            if !stopped {
                state.failure = Some(ncrs_i18n::fill_template(
                    ctx.lang.text(Msg::SpaceFailed),
                    &[("{reason}", ctx.lang.text(Msg::SpaceFailedUnknown))],
                ));
            }
            nothing()
        }
    }
}
