use std::time::Duration;

use iced::{Size, Task};
use ncrs_ui_kit::layout::ROW_HEIGHT;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};
use ncrs_ui_kit::page::tab_stops::BarKey;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::ending::{self, EndDialog, EndFailure, EndFocus, EndForce, ASK_OFFERED};
use crate::head_data::HeadData;
use crate::layout::{Areas, SANDBOXED};
use crate::list_data::{Depth, Endable, ListData};
use crate::menu::menu_items;
use crate::message::MonitorMessage;
use crate::page::{ListKind, RowKey, SortKey};
use crate::panes::{tab_stops, takes_the_keys_back, Area, Layout};
use crate::programs::ProgramKey;
use crate::recorder::Recorder;
use crate::refresh::{refresh, Why};
use crate::state::{folder_to_go_to, looking_for, CursorBy, Failure, Notice, State};

/// How often the page asks while it waits for the first measurement.
const FIRST_MEASUREMENT_POLL: Duration = Duration::from_millis(150);
/// Steps of the arrow keys across the time shown.
const STEPS_PER_SPAN: u64 = 60;

type Outcome = (Task<MonitorMessage>, Option<Action>);

/// How long between two ticks, or `None` for no tick at all.
pub fn tick_every(state: &State) -> Option<Duration> {
    if state.open && state.awaiting_since.is_some() {
        Some(FIRST_MEASUREMENT_POLL)
    } else {
        state.shows_values().then(|| state.refresh_every())
    }
}

pub fn update(state: &mut State, message: MonitorMessage, ctx: &Ctx) -> Outcome {
    // Another page has the keys while this one is closed.
    let released = if state.open && takes_the_keys_back(&message) {
        state.focus.leave_bar();
        state.page.shut().map(MonitorMessage::Page)
    } else {
        Task::none()
    };
    let (task, action) = act(state, message, ctx);
    (Task::batch([released, task]), action)
}

fn act(state: &mut State, message: MonitorMessage, ctx: &Ctx) -> Outcome {
    use MonitorMessage as M;
    match message {
        M::Toggle if state.open => close(state),
        M::Toggle => open(state, ctx),
        M::Close => close(state),
        M::Tick if state.is_navigating(ctx.now) => none(),
        M::Tick => {
            if state.shows_values() {
                refresh(state, ctx, Why::Measured);
            }
            none()
        }
        // The menu acts on the row under the cursor, so that row stays.
        M::Scroll(_) if state.menu_is_open() => none(),
        M::Scroll(delta) => {
            let visible = visible_rows(state, ctx);
            let held = state.cursor_index();
            let mut cursor = held;
            state
                .window
                .scroll(delta, state.list.rows.len(), visible, &mut cursor);
            // A movement that leaves the cursor where it is chooses no row.
            let carried = state.list.rows.get(cursor).filter(|_| cursor != held);
            if let Some(key) = carried.map(|row| row.key.clone()) {
                choose(state, key);
            }
            state.settle_list(visible);
            refresh(state, ctx, Why::Rows);
            none()
        }
        M::LookBack(steps) => {
            look_back(state, steps, ctx.unix_now);
            looked(state, ctx)
        }
        M::LookAt { at, sort } => {
            state.looking.at = (at < ctx.unix_now).then_some(at);
            if let Some(key) = sort.filter(|key| *key != state.looking.sort) {
                state.looking.sort = key;
                state.restart_list();
            }
            looked(state, ctx)
        }
        M::LookNow => {
            state.looking.at = None;
            looked(state, ctx)
        }
        M::PreviousPeak => {
            state.seeks_peak = true;
            looked(state, ctx)
        }
        M::SetSpan(span) => {
            state.looking.span = span;
            looked(state, ctx)
        }
        M::CloserSpan => {
            state.looking.span = state.looking.span.closer();
            looked(state, ctx)
        }
        M::WiderSpan => {
            state.looking.span = state.looking.span.wider();
            looked(state, ctx)
        }
        M::SetKind(kind) => show_kind(state, kind, ctx),
        M::NextKind => show_kind(state, state.looking.kind.next(), ctx),
        M::SortBy(sort) => sort_by(state, sort, ctx),
        M::NextMemorySort => {
            let sort = match state.looking.sort {
                SortKey::Memory => SortKey::Growth,
                _ => SortKey::Memory,
            };
            sort_by(state, sort, ctx)
        }
        M::NextDiskSort => {
            let sort = match state.looking.sort {
                SortKey::Read => SortKey::Written,
                _ => SortKey::Read,
            };
            sort_by(state, sort, ctx)
        }
        M::ToggleDetail => toggle_detail(state, ctx),
        M::ToggleGroup(key) => toggle_group(state, key, ctx),
        M::ToggleRest(program) => toggle_rest(state, program, ctx),
        M::ClickedAway => none(),
        M::AskEnd => {
            ask_end(state, ctx.unix_now);
            none()
        }
        M::ConfirmEnd(force) => confirm_end(state, force),
        M::CancelEnd => {
            state.end_dialog = None;
            none()
        }
        M::Ended { name, part, result } => {
            report_end(state, name, part, result);
            if let Some(recorder) = &state.recorder {
                recorder.measure_now();
            }
            none()
        }
        M::GoToSelectedFolder => go_to_folder(state),
        M::CopySelectedCommand => copy_command(state),
        M::OpenActivityMonitor => (Task::none(), Some(Action::OpenActivityMonitor)),
        M::OpenDrive(folder) => open_drive(state, folder),
        M::AskWhyDiskFull | M::OpenSpace => (Task::none(), Some(Action::AskWhyDiskFull)),
        M::Page(heard) => {
            if heard.goes_to_the_list() || heard.goes_to_the_filter() {
                state.focus.go_to(Area::List);
            }
            match heard {
                PageMessage::Key(key) => key_pressed(state, key, ctx),
                other => listed(state, other, ctx),
            }
        }
        M::Split(moved) => {
            let layout = Layout::new(ctx.window_size, ctx.panes);
            let resized = state.split.update(moved, |split| layout.pane(split));
            state.settle_list(visible_rows(state, ctx));
            refresh(state, ctx, Why::Resized);
            (Task::none(), resized.map(Action::PaneResized))
        }
    }
}

fn open_drive(state: &mut State, folder: std::path::PathBuf) -> Outcome {
    let (close_task, _) = close(state);
    (close_task, Some(Action::GoToFolder { folder, file: None }))
}

fn visible_rows(state: &State, ctx: &Ctx) -> usize {
    Areas::of(state, ctx.window_size, ctx.panes).visible_rows()
}

fn none() -> Outcome {
    (Task::none(), None)
}

/// Another time, span, view or order: everything is read again.
fn looked(state: &mut State, ctx: &Ctx) -> Outcome {
    let shut = if state.menu_is_open() {
        state.page.shut().map(MonitorMessage::Page)
    } else {
        Task::none()
    };
    // Another time shown names another program; a row chosen by hand stays chosen.
    if state.cursor_by != CursorBy::User {
        state.restart_list();
    }
    refresh(state, ctx, Why::Looked);
    (shut, None)
}

fn show_kind(state: &mut State, kind: ListKind, ctx: &Ctx) -> Outcome {
    state.looking.kind = kind;
    // Only the list of processes has a column for the CPU time.
    if kind != ListKind::Processes && state.looking.sort == SortKey::CpuTime {
        state.looking.sort = SortKey::Cpu;
    }
    state.looking.opened.clear();
    state.looking.unfolded = None;
    state.restart_list();
    looked(state, ctx)
}

/// Enter on the row that stands for the rest of a group shows or folds that rest.
fn toggle_detail(state: &mut State, ctx: &Ctx) -> Outcome {
    if let Some(RowKey::More(program)) = state.selected_row().map(|row| &row.key) {
        return toggle_rest(state, program.clone(), ctx);
    }
    state.detail_open = !state.detail_open;
    state.settle_list(visible_rows(state, ctx));
    refresh(state, ctx, Why::Resized);
    none()
}

/// The cursor stays on the row that stands for the rest of a group.
fn toggle_rest(state: &mut State, program: ProgramKey, ctx: &Ctx) -> Outcome {
    choose(state, RowKey::More(program.clone()));
    if !state.looking.opened.remove(&program) {
        state.looking.opened.insert(program);
    }
    looked(state, ctx)
}

/// The cursor goes to the group that was opened or closed.
fn toggle_group(state: &mut State, key: Option<ProgramKey>, ctx: &Ctx) -> Outcome {
    if !state.groups_fold() {
        return none();
    }
    if key.is_none() {
        if let Some(RowKey::More(program)) = state.selected_row().map(|row| &row.key) {
            return toggle_rest(state, program.clone(), ctx);
        }
    }
    let leading = key.or_else(|| {
        state
            .list
            .rows
            .iter()
            .take(state.cursor_index().saturating_add(1))
            .rev()
            .find_map(|row| match (&row.key, row.depth) {
                (RowKey::Program(found), Depth::Program) => Some(found.clone()),
                _ => None,
            })
    });
    let Some(group) = leading else {
        return none();
    };
    let row = RowKey::Program(group.clone());
    let folds = state
        .list
        .rows
        .iter()
        .any(|listed| listed.key == row && listed.open.is_some());
    if !folds {
        return none();
    }
    choose(state, row);
    let open = state.looking.unfolded.get_or_insert_default();
    if !open.remove(&group) {
        open.insert(group);
    }
    looked(state, ctx)
}

fn sort_by(state: &mut State, sort: SortKey, ctx: &Ctx) -> Outcome {
    state.looking.sort = sort;
    if sort == SortKey::CpuTime {
        state.looking.kind = ListKind::Processes;
    }
    state.restart_list();
    looked(state, ctx)
}

fn look_back(state: &mut State, steps: isize, now: u64) {
    let step = state
        .looking
        .span
        .seconds()
        .checked_div(STEPS_PER_SPAN)
        .unwrap_or(0)
        .max(state.refresh_every().as_secs());
    let at = state
        .looking
        .at
        .unwrap_or(now)
        .saturating_add_signed((steps as i64).saturating_mul(step as i64));
    state.looking.at = (at < now).then_some(at);
}

/// Puts the cursor on `key` as if by hand.
fn choose(state: &mut State, key: RowKey) {
    if state.selected_row().is_some_and(|row| row.key != key) {
        forget_answer(state);
    }
    state.cursor_by = CursorBy::User;
    state.page.list_mut().move_to(key);
}

fn open(state: &mut State, ctx: &Ctx) -> Outcome {
    state.open = true;
    state.looking = looking_for(state.settings.sort);
    state.page.start_over();
    state.restart_list();
    state.head = HeadData::default();
    state.list = ListData::default();
    state.end_dialog = None;
    state.failure = None;
    state.notice = None;
    state.seeks_peak = false;
    state.full_at = None;
    state.opened_at = Some(ctx.now);
    state.detail_open = Areas::of(state, ctx.window_size, ctx.panes).opens_with_detail();
    state.pace_recorder();
    // What the background measured shows at once.
    state.seen_round = 0;
    state.awaiting_since = state.recorder.as_ref().map(Recorder::round);
    refresh(state, ctx, Why::Looked);
    (Task::none(), Some(Action::Opened))
}

fn close(state: &mut State) -> Outcome {
    if !state.open {
        return none();
    }
    state.open = false;
    state.end_dialog = None;
    state.head = HeadData::default();
    state.list = ListData::default();
    state.focus.go_to(Area::List);
    state.awaiting_since = None;
    state.pace_recorder();
    state.forget_if_idle();
    let released = state.page.shut().map(MonitorMessage::Page);
    (released, Some(Action::Closed))
}

/// The rest of Esc, once dialog, menu, handle, drive list and filter field had no use for it: the
/// look back, the text of the filter, the page.
fn escape(state: &mut State, ctx: &Ctx) -> Outcome {
    let ended_look_back = state.looking.at.take().is_some();
    if state.page.leaves(ended_look_back) {
        close(state)
    } else {
        looked(state, ctx)
    }
}

/// How far Shift+arrow goes back, in single steps.
const LONG_STEP: isize = 10;

/// A key goes to the first of these that has the keyboard: the question, the menu, a handle, the
/// drive list, the list of programs.
fn key_pressed(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    use MonitorMessage as M;
    let mode = state.key_mode();
    if mode == KeyMode::Question {
        return dialog_key(state, key);
    }
    if mode == KeyMode::Menu {
        return listed(state, PageMessage::Key(key), ctx);
    }
    let left = if mode == KeyMode::Field && matches!(key, PageKey::NextStop { .. }) {
        state.page.shut().map(M::Page)
    } else {
        Task::none()
    };
    let has_detail = Areas::of(state, ctx.window_size, ctx.panes)
        .detail_pane()
        .is_some();
    let had_drives = state.drive_list_has_focus();
    let stops = tab_stops(state, has_detail, SANDBOXED);
    let taken = state.focus.key(key, &stops);
    if !had_drives && state.drive_list_has_focus() {
        state.drive_at = 0;
    }
    match taken {
        BarKey::Split(moved) => return update(state, M::Split(moved), ctx),
        BarKey::Done => return (left, None),
        BarKey::NotMine => {}
    }
    match key {
        PageKey::Side { right, coarse } => {
            let steps = if coarse { LONG_STEP } else { 1 };
            update(state, M::LookBack(if right { steps } else { -steps }), ctx)
        }
        // The App Store build has no list and so no filter field to focus.
        PageKey::Find if SANDBOXED => none(),
        PageKey::Find => {
            state.focus.go_to(Area::List);
            listed(state, PageMessage::Key(key), ctx)
        }
        _ if state.drive_list_has_focus() => drive_key(state, key),
        PageKey::Space => toggle_group(state, None, ctx),
        _ => listed(state, PageMessage::Key(key), ctx),
    }
}

fn dialog_key(state: &mut State, key: PageKey) -> Outcome {
    let Some(dialog) = &mut state.end_dialog else {
        return none();
    };
    match (key, dialog.focus) {
        (PageKey::Side { right, .. }, _) => dialog.next(right),
        (PageKey::NextStop { back }, _) => dialog.next(!back),
        (PageKey::Enter, EndFocus::Force) => return confirm_end(state, EndForce::Force),
        (PageKey::Enter, EndFocus::Ask) => return confirm_end(state, EndForce::Ask),
        (PageKey::Enter, EndFocus::Cancel) | (PageKey::Escape, _) => state.end_dialog = None,
        _ => {}
    }
    none()
}

fn drive_key(state: &mut State, key: PageKey) -> Outcome {
    let last = state.head.drives.len().saturating_sub(1);
    let at = state.drive_at.min(last);
    match key {
        PageKey::Move(step) => {
            state.drive_at = match step {
                Step::Up => at.saturating_sub(1),
                Step::Down => at.saturating_add(1).min(last),
                Step::First | Step::PageUp => 0,
                Step::Last | Step::PageDown => last,
            };
        }
        PageKey::Enter => {
            let drive = state.head.drives.get(at);
            if let Some(mount) = drive.map(|found| found.mount.clone()) {
                return open_drive(state, mount);
            }
        }
        PageKey::Escape => state.focus.go_to(Area::List),
        _ => {}
    }
    none()
}

/// What the list, its filter and its menu hear.
fn listed(state: &mut State, heard: PageMessage<RowKey>, ctx: &Ctx) -> Outcome {
    let visible = visible_rows(state, ctx);
    let walks = !state.menu_is_open()
        && matches!(
            heard,
            PageMessage::Key(PageKey::Move(_) | PageKey::Extend(_))
        );
    let by_hand = walks || (heard.goes_to_the_list() && heard != PageMessage::Submitted);
    let is_typed = matches!(heard, PageMessage::Typed(_));
    let before = state.selected_row().map(|row| row.key.clone());
    // Nothing on the page measures the room, and PageUp and PageDown count with it.
    let room = Size::new(0.0, visible as f32 * ROW_HEIGHT);
    drop(state.page.update(PageMessage::Sized(room), &[]));
    let (paged, asked) = state.page.update(heard, &state.list.stops);
    let task = paged.map(MonitorMessage::Page);
    if walks {
        state.last_navigation = Some(ctx.now);
    }
    if by_hand {
        state.cursor_by = CursorBy::User;
        state.settle_list(visible);
        if state.selected_row().map(|row| &row.key) != before.as_ref() {
            forget_answer(state);
        }
        refresh(state, ctx, Why::Rows);
    }
    let (next, action) = match asked {
        Asked::Open(_) => {
            state.cursor_by = CursorBy::User;
            toggle_detail(state, ctx)
        }
        Asked::MenuFor(_) => {
            state.cursor_by = CursorBy::User;
            let entries = state.selected_row().map(menu_items).unwrap_or_default();
            let shown = state.page.show_menu(entries);
            (shown.map(MonitorMessage::Page), None)
        }
        Asked::Send(message) => update(state, message, ctx),
        Asked::Escape => escape(state, ctx),
        Asked::Nothing if is_typed => {
            state.restart_list();
            looked(state, ctx)
        }
        Asked::MarkGroup(_) | Asked::Nothing => none(),
    };
    (Task::batch([task, next]), action)
}

/// Opens the question, or says why this row cannot be ended.
fn ask_end(state: &mut State, now: u64) {
    if SANDBOXED {
        return;
    }
    let Some(row) = state.selected_row() else {
        return;
    };
    if matches!(row.key, RowKey::More(_)) {
        return;
    }
    let (name, end) = (row.name.clone(), row.end.clone());
    forget_answer(state);
    match end {
        Endable::Yes(request) => state.end_dialog = Some(EndDialog::new(request, now)),
        why => state.notice = Some(Notice::Refused { name, why }),
    }
}

/// Takes back what the last ending came to.
fn forget_answer(state: &mut State) {
    state.notice = None;
    if matches!(state.failure, Some(Failure::End { .. })) {
        state.failure = None;
    }
}

fn confirm_end(state: &mut State, force: EndForce) -> Outcome {
    if force == EndForce::Ask && !ASK_OFFERED {
        return none();
    }
    let Some(dialog) = state.end_dialog.take() else {
        return none();
    };
    let name = dialog.request.name.clone();
    let part = (dialog.request.left_running > 0).then_some(dialog.request.targets.len());
    let task = Task::perform(
        async move { tokio::task::spawn_blocking(move || ending::end(&dialog.request, force)).await },
        move |joined| MonitorMessage::Ended {
            name: name.clone(),
            part,
            result: joined.unwrap_or(Err(EndFailure::Changed)),
        },
    );
    (task, None)
}

fn report_end(
    state: &mut State,
    name: String,
    part: Option<usize>,
    result: Result<ending::Ended, EndFailure>,
) {
    state.failure = None;
    state.notice = None;
    match result {
        Ok(how) => state.notice = Some(Notice::Ended { name, how, part }),
        Err(failure) => state.failure = Some(Failure::End { name, failure }),
    }
}

fn go_to_folder(state: &mut State) -> Outcome {
    let Some(folder) = state.selected_row().and_then(folder_to_go_to) else {
        return none();
    };
    open_drive(state, folder)
}

fn copy_command(state: &State) -> Outcome {
    let command = state
        .selected_row()
        .map(|row| one_line(&row.command))
        .filter(|command| !command.is_empty());
    (Task::none(), command.map(Action::CopyToClipboard))
}

/// A pasted command line must not run by itself, and must not steer the terminal.
pub fn one_line(command: &str) -> String {
    command.replace(
        |glyph: char| {
            glyph.is_control()
                || matches!(glyph, '\u{2028}' | '\u{2029}')
                || ncrs_ui_kit::format::is_hidden_format_glyph(glyph)
        },
        " ",
    )
}
