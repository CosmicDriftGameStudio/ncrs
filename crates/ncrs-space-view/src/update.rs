use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use iced::Task;
use ncrs_fs::transfer::Tick;
use ncrs_i18n::Msg;
use ncrs_space::decide::DecideKind;
use ncrs_space::{Group, MeasureProgress, Scan};
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::{Asked, MenuItem, PageMessage};
use ncrs_ui_kit::page::question::Answer;
use ncrs_ui_kit::page::tab_stops::BarKey;
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_to_edge};
use ncrs_ui_kit::size_row::SIZE_ROW_COMPACT;
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::confirm::ConfirmKind;
use crate::ctx::Ctx;
use crate::decide::{self, DecideArea, DecideNotice};
use crate::delete_flow::{accept, open_confirm, retry, run_finished};
use crate::message::{DecideTarget, Done, Message, Ui};
use crate::panes::{self, tab_stops};
use crate::rows::{RowKind, SpaceStop};
use crate::shortcuts::Shortcut;
use crate::state::{Measuring, State};
use crate::tasks;

/// The id of the scrollable around the groups.
pub const LIST_ID: &str = "space-list";
/// The id of the scrollable around the rules of the delete.
pub const RULES_SCROLL_ID: &str = "space-rules";

/// How far an arrow scrolls the rules, and the share of the window Page Up and Page Down go.
const RULES_LINE_PX: f32 = 48.0;
const RULES_PAGE_SHARE: f32 = 0.9;

pub type Outcome = (Task<Message>, Vec<Action>);

fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

pub fn nothing() -> Outcome {
    quiet(Task::none())
}

/// Opens the tab and starts measuring the drive.
pub fn open(ctx: &Ctx) -> (State, Task<Message>) {
    let mut state = State::new();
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
    let outcome = match message {
        Message::Page(PageMessage::Key(pressed)) => key(state, pressed, ctx),
        Message::Page(page_message) => list(state, page_message, ctx),
        Message::Pane(pane_message) => {
            if pane_message.goes_to_the_list() {
                state.focus.go_to(DecideArea::List);
            }
            pane_list(state, pane_message)
        }
        Message::Side(side_message) => {
            if side_message.goes_to_the_list() {
                state.focus.go_to(DecideArea::Side);
            }
            decide::side_update(state, side_message, ctx)
        }
        Message::Split(bar) => panes::split(state, bar, ctx.window, ctx.panes),
        Message::Ui(asked) => ui(state, asked, ctx),
        Message::Done(reported) => done(state, reported, ctx),
    };
    settle(state);
    outcome
}

/// Brings the lists in line with what they show now. The overview and the lines beside the decide
/// pane wait while a measure fills them from nothing: the row of the cursor may still be found.
fn settle(state: &mut State) {
    state.page.set_row_height(if state.in_run_view() {
        SIZE_ROW_COMPACT
    } else {
        size::SIZE_ROW
    });
    if let Some(pane) = &mut state.decide {
        let stops = pane.stops();
        pane.page.settle(&stops);
    }
    let fills = |measuring: &Measuring| measuring.before.is_none();
    if state.measuring.as_ref().is_some_and(fills) {
        return;
    }
    let stops = state.stops();
    state.page.settle(&stops);
    let side_stops = decide::side_stops(state);
    if let Some(pane) = &mut state.decide {
        pane.side.settle(&side_stops);
    }
}

/// A key of the page: the question and the rules take every key, then the menu or the filter of
/// the list, then the bars, then the area with the keys.
fn key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if state.confirm.is_some() {
        return question_key(state, key, ctx);
    }
    if state.show_rules {
        return rules_key(state, key, ctx);
    }
    if key == PageKey::Find && state.decide.is_some() {
        return nothing();
    }
    let left = match (state.key_mode(), key) {
        (KeyMode::List, _) => Task::none(),
        (KeyMode::Field, PageKey::NextStop { .. }) => state.page.shut().map(Message::Page),
        _ => return list_key(state, key, ctx),
    };
    let stops = tab_stops(state);
    match state.focus.key(key, &stops) {
        BarKey::NotMine => {}
        BarKey::Done => return quiet(left),
        BarKey::Split(message) => return panes::split(state, message, ctx.window, ctx.panes),
    }
    match key {
        PageKey::Escape => escape(state, ctx),
        _ if state.focus.has_keys(DecideArea::Side, &stops) => {
            decide::side_update(state, PageMessage::Key(key), ctx)
        }
        _ => list_key(state, key, ctx),
    }
}

/// A key for the list in the middle: the items of the decide pane, or the overview.
fn list_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if state.decide.is_some() {
        pane_list(state, PageMessage::Key(key))
    } else {
        list(state, PageMessage::Key(key), ctx)
    }
}

fn pane_list(state: &mut State, message: PageMessage<decide::DecideKey>) -> Outcome {
    match &mut state.decide {
        Some(pane) => decide::list(pane, message),
        None => nothing(),
    }
}

/// Space sets the box of the question, whatever the focus is on.
fn question_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if key == PageKey::Space {
        toggle_question_box(state, ctx);
        return nothing();
    }
    let answer = state
        .confirm
        .as_mut()
        .map_or(Answer::Open, |confirm| confirm.focus.key(key));
    match answer {
        Answer::Yes => accept(state, ctx),
        Answer::No => {
            state.confirm = None;
            nothing()
        }
        Answer::Open => nothing(),
    }
}

fn toggle_question_box(state: &mut State, ctx: &Ctx) {
    if let Some(confirm) = &mut state.confirm {
        if confirm.offers_worktrees(ctx.store_build) {
            confirm.with_worktrees = !confirm.with_worktrees;
            // With both boxes on screen Space walks through all four combinations.
            if confirm.with_worktrees && confirm.asks_about_in_use() {
                confirm.with_in_use = !confirm.with_in_use;
            }
        } else if confirm.asks_about_in_use() {
            confirm.with_in_use = !confirm.with_in_use;
        }
    }
}

/// The list rests behind the rules: the keys scroll the page, Escape goes back.
fn rules_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let page = ctx.window.height * RULES_PAGE_SHARE;
    let step = match key {
        PageKey::Escape => return escape(state, ctx),
        PageKey::Move(step) => step,
        _ => return nothing(),
    };
    quiet(match step {
        Step::Up => scroll_page_by(RULES_SCROLL_ID, -RULES_LINE_PX),
        Step::Down => scroll_page_by(RULES_SCROLL_ID, RULES_LINE_PX),
        Step::PageUp => scroll_page_by(RULES_SCROLL_ID, -page),
        Step::PageDown => scroll_page_by(RULES_SCROLL_ID, page),
        Step::First => scroll_page_to_edge(RULES_SCROLL_ID, false),
        Step::Last => scroll_page_to_edge(RULES_SCROLL_ID, true),
    })
}

/// A run works through what was ticked when it began: no tick changes until it ends.
fn while_a_run_goes(message: PageMessage<SpaceStop>) -> Option<PageMessage<SpaceStop>> {
    match message {
        PageMessage::Key(PageKey::Space | PageKey::MarkAll)
        | PageMessage::Ticked(_)
        | PageMessage::AllTicked => None,
        PageMessage::Key(PageKey::Extend(step)) => Some(PageMessage::Key(PageKey::Move(step))),
        other => Some(other),
    }
}

fn list(state: &mut State, message: PageMessage<SpaceStop>, ctx: &Ctx) -> Outcome {
    if message.goes_to_the_list() || message.goes_to_the_filter() {
        state.focus.go_to(DecideArea::List);
    }
    let offered = if state.running.is_some() {
        while_a_run_goes(message)
    } else {
        Some(message)
    };
    let Some(accepted) = offered else {
        return nothing();
    };
    let hidden = state.group_parts(Group::Worktrees).more;
    let first_hidden = hidden.first().map(|row| row.stop());
    let stops = state.stops();
    let (heard, asked) = state.page.update(accepted, &stops);
    let path_at = |shown: &State, stop: &SpaceStop| shown.row_at(stop).map(|row| row.path.clone());
    let (then, actions) = match asked {
        Asked::Open(stop) => match path_at(state, &stop) {
            Some(path) => open_row(state, &path, ctx),
            None => nothing(),
        },
        Asked::MarkGroup(line @ SpaceStop::More(_)) => {
            state.page.list_mut().flip(line);
            nothing()
        }
        Asked::MarkGroup(head) => {
            toggle_group(state, &head);
            nothing()
        }
        Asked::MenuFor(stop) => match path_at(state, &stop) {
            Some(path) => {
                let items = menu_items(state, &path, ctx);
                quiet(state.page.show_menu(items).map(Message::Page))
            }
            None => nothing(),
        },
        Asked::Send(picked) if still_offered(state, &picked, ctx) => update(state, picked, ctx),
        Asked::Escape => escape(state, ctx),
        Asked::Send(_) | Asked::Nothing => nothing(),
    };
    let more = SpaceStop::More(Group::Worktrees);
    let first_new = first_hidden.filter(|_| state.is_open(&more));
    let shown = first_new.map_or_else(Task::none, |row| {
        state.page.list_mut().move_to(row);
        state.page.into_view().map(Message::Page)
    });
    (
        Task::batch([heard.map(Message::Page), then, shown]),
        actions,
    )
}

/// The box of a head: all rows it stands for, or none when all were ticked. It ticks also what
/// a running program holds, which no other key takes along.
fn toggle_group(state: &mut State, head: &SpaceStop) {
    let rows = state.stops_under(head);
    let list = state.page.list_mut();
    let all_on = !rows.iter().any(|row| list.is_on(row) == Some(false));
    for row in &rows {
        if list.is_on(row) == Some(all_on) {
            list.toggle_row(row);
        }
    }
}

fn menu_items(state: &State, path: &Path, ctx: &Ctx) -> Vec<Vec<MenuItem<Message>>> {
    let Some(row) = state.row_by_path(path) else {
        return Vec::new();
    };
    let owned = path.to_path_buf();
    let show = MenuItem {
        label: Msg::SpaceShowInPanel.into(),
        key: ctx.keys.label(Shortcut::ShowInPanel),
        message: Some(Message::Ui(Ui::ShowInPanel(owned.clone()))),
        is_danger: false,
    };
    let delete = MenuItem {
        label: Msg::SpaceDeleteOnlyThis.into(),
        key: ctx.keys.label(Shortcut::DeleteOnlyThis),
        message: (state.running.is_none() && state.is_offered(row))
            .then_some(Message::Ui(Ui::DeleteOnly(owned))),
        is_danger: true,
    };
    vec![vec![show], vec![delete]]
}

/// The list may have changed under the open menu: the row it was opened on must still be there.
fn still_offered(state: &State, picked: &Message, ctx: &Ctx) -> bool {
    let Message::Ui(Ui::ShowInPanel(path) | Ui::DeleteOnly(path)) = picked else {
        return false;
    };
    let offered = menu_items(state, path, ctx);
    offered
        .iter()
        .flatten()
        .any(|item| item.message.as_ref() == Some(picked))
}

fn show_in_panel(path: &Path) -> Outcome {
    let shown = Action::ShowInPanel(path.to_path_buf());
    (Task::none(), vec![shown])
}

/// Enter on a row: a result shows its folder in the file panel, the overview opens a folder to
/// decide on.
fn open_row(state: &mut State, path: &Path, ctx: &Ctx) -> Outcome {
    if state.result.is_some() {
        return show_in_panel(path);
    }
    let left = state.page.shut().map(Message::Page);
    let (opened, actions) = decide::open_row(state, path, ctx);
    (Task::batch([left, opened]), actions)
}

/// Settles a result that is up, then opens the folder now, or when the measure that runs ends.
fn open_decide(state: &mut State, target: DecideTarget, ctx: &Ctx) -> Outcome {
    state.show_rules = false;
    state.settle_result(&ctx.home, ctx.store_build);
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
    let row = SpaceStop::Row(path.clone());
    state.page.list_mut().move_to(row);
    open_row(state, &path, ctx)
}

/// One layer goes with each press: the rules, the decide pane, the result, a run or measure
/// that goes on, a filter text. Nothing left: the tab may close.
fn escape(state: &mut State, ctx: &Ctx) -> Outcome {
    let closed_a_view = if state.show_rules {
        state.show_rules = false;
        true
    } else if state.decide.take().is_some() {
        true
    } else if state.result.is_some() {
        state.settle_result(&ctx.home, ctx.store_build);
        true
    } else {
        false
    };
    let goes_on = state.running.is_some() || state.measuring.is_some();
    if closed_a_view {
        state.focus.go_to(DecideArea::List);
    } else if goes_on {
        state.stop_all();
    }
    if state.page.leaves(closed_a_view || goes_on) {
        return (Task::none(), vec![Action::Closed]);
    }
    quiet(state.page.into_view().map(Message::Page))
}

fn ui(state: &mut State, asked: Ui, ctx: &Ctx) -> Outcome {
    if matches!(asked, Ui::DeleteOnlyAtCursor | Ui::ShowInPanelAtCursor) {
        // The cursor rests while the rules are up or a bar has the keys.
        if state.show_rules || state.focus.bar(&tab_stops(state)).is_some() {
            return nothing();
        }
    } else {
        state.focus.leave_bar();
    }
    match asked {
        Ui::DeleteSafe => open_confirm(state, ConfirmKind::Safe, None, ctx),
        Ui::RemoveWorktrees => open_confirm(state, ConfirmKind::Worktrees, None, ctx),
        Ui::DeleteOnlyAtCursor => {
            let row = state.cursor_path().map(Path::to_path_buf);
            open_confirm(state, ConfirmKind::One, row.as_deref(), ctx)
        }
        Ui::DeleteOnly(path) => open_confirm(state, ConfirmKind::One, Some(&path), ctx),
        Ui::Rescan => rescan(state, ctx),
        Ui::Retry => retry(state, ctx),
        Ui::ShowInPanelAtCursor => {
            let path = match &state.decide {
                Some(pane) => Some(pane.panel_path()),
                None => state.cursor_path(),
            };
            path.map_or_else(nothing, show_in_panel)
        }
        Ui::ShowInPanel(path) => show_in_panel(&path),
        Ui::OpenRow(path) => {
            let row = SpaceStop::Row(path.clone());
            state.page.list_mut().move_to(row);
            open_row(state, &path, ctx)
        }
        Ui::OpenDecide(target) => open_decide(state, target, ctx),
        Ui::CloseDecide => {
            state.decide = None;
            state.focus.go_to(DecideArea::List);
            quiet(state.page.into_view().map(Message::Page))
        }
        Ui::StopRun => {
            state.stop_all();
            nothing()
        }
        Ui::CloseResult => {
            state.settle_result(&ctx.home, ctx.store_build);
            quiet(state.page.into_view().map(Message::Page))
        }
        Ui::LogToggled => {
            state.log_folded = !state.log_folded;
            nothing()
        }
        Ui::ShowRules => {
            state.show_rules = true;
            quiet(state.page.shut().map(Message::Page))
        }
        Ui::HideRules => {
            state.show_rules = false;
            quiet(state.page.into_view().map(Message::Page))
        }
        Ui::ConfirmWithWorktreesToggled => {
            if let Some(confirm) = state
                .confirm
                .as_mut()
                .filter(|c| c.offers_worktrees(ctx.store_build))
            {
                confirm.with_worktrees = !confirm.with_worktrees;
            }
            nothing()
        }
        Ui::ConfirmInUseToggled => {
            if let Some(confirm) = state.confirm.as_mut().filter(|c| c.asks_about_in_use()) {
                confirm.with_in_use = !confirm.with_in_use;
            }
            nothing()
        }
        Ui::Answered(true) => accept(state, ctx),
        Ui::Answered(false) => {
            state.confirm = None;
            nothing()
        }
        Ui::Trash => match &mut state.decide {
            Some(pane) => decide::trash(pane, ctx),
            None => nothing(),
        },
        // The list and a result have no pane, yet the undo key is theirs too.
        Ui::UndoTrash if ctx.can_undo_trash => (Task::none(), vec![Action::UndoTrash]),
        Ui::UndoTrash => nothing(),
        Ui::ToggleEmptyTrash => {
            if let Some(pane) = state.decide.as_mut().filter(|_| ctx.trash_can_purge) {
                pane.empty_after = !pane.empty_after;
            }
            nothing()
        }
    }
}

/// A new measure starts from nothing: no row of the earlier one stays until it is found again,
/// and the drive is read fresh. What the user ticked is kept for the rows that come back.
fn rescan(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.running.is_some() {
        return nothing();
    }
    state.result = None;
    state.forget_rows();
    let measure = start_measure(state, ctx, None);
    let sort = state
        .decide
        .as_ref()
        .map_or_else(Task::none, |pane| decide::load(pane, ctx));
    quiet(Task::batch([measure, sort]))
}

fn done(state: &mut State, reported: Done, ctx: &Ctx) -> Outcome {
    match reported {
        Done::ScanProgress { run, progress } => {
            if let Some(measuring) = state.measuring.as_mut().filter(|m| m.run == run) {
                measuring.progress = progress;
            }
            nothing()
        }
        Done::ScanFound { run, entry } => {
            if let Some(measuring) = state.measuring.as_mut().filter(|m| m.run == run) {
                measuring.found.push(*entry);
                if state.result.is_none() {
                    state.show_found(&ctx.home, ctx.store_build);
                }
            }
            nothing()
        }
        Done::Scanned { run, scan } => scanned(state, ctx, run, scan),
        Done::RunRow { run, row } => {
            let Some(running) = state.running.as_mut().filter(|r| r.run == run) else {
                return nothing();
            };
            running.rows.push(*row);
            running.done = running.rows.len();
            let tick = Tick::items(running.done, running.total);
            (Task::none(), vec![Action::SetJobProgress(tick)])
        }
        Done::RunFinished(finished) => run_finished(state, ctx, finished),
        Done::LogRead(lines) => {
            if let Some(result) = state.result.as_mut() {
                result.log_run = ncrs_space::parse_log(&lines.join("\n")).pop();
            }
            nothing()
        }
        Done::DecideLoaded { folder, groups } => {
            if let Some(pane) = state.decide.as_mut().filter(|pane| pane.folder == folder) {
                decide::fill(pane, *groups);
            }
            nothing()
        }
        Done::Trashed { paths, emptied } => {
            state.remove_entries(&paths, &ctx.home, ctx.store_build);
            if let Some(pane) = &mut state.decide {
                decide::trashed(pane, &paths, emptied);
            }
            nothing()
        }
        Done::Undone(count) => {
            state.restored_unshown = true;
            let mut reload = Task::none();
            if let Some(pane) = &mut state.decide {
                pane.notice = Some(DecideNotice::Undone { count });
                reload = decide::load(pane, ctx);
            }
            if state.running.is_some() {
                return quiet(reload);
            }
            let before = state.scan_without_deleted().or_else(|| state.scan.clone());
            let measure = start_measure(state, ctx, before);
            quiet(Task::batch([reload, measure]))
        }
    }
}

/// Whether nothing the user opened since lies over the list or has its keys.
fn list_is_free(state: &State) -> bool {
    state.confirm.is_none()
        && !state.show_rules
        && !state.in_run_view()
        && state.page.mode() == KeyMode::List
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
            if state.result.is_none() {
                state.forget_gone_ticks();
            }
            let (task, mut actions) = match state.pending_decide.take() {
                Some(target) if list_is_free(state) => open_target(state, target, ctx),
                Some(_) | None => nothing(),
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
