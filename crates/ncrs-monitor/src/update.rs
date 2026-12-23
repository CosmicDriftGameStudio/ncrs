use std::time::Duration;

use iced::widget::operation;
use iced::{Point, Task};
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::layout::ROW_HEIGHT;
use ncrs_ui_kit::list_window::ListWindow;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::tab_stops::BarKey;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::ending::{self, EndDialog, EndFailure, EndFocus, EndForce, ASK_OFFERED};
use crate::head_data::HeadData;
use crate::layout::{Areas, SANDBOXED};
use crate::list_data::{Depth, Endable, ListData};
use crate::message::MonitorMessage;
use crate::page::{ListKind, RowKey, SortKey};
use crate::panes::{tab_stops, takes_the_keys_back, Area, Layout};
use crate::programs::ProgramKey;
use crate::recorder::Recorder;
use crate::refresh::{refresh, Why};
use crate::state::{
    folder_to_go_to, looking_for, CursorBy, Failure, Menu, MenuEntry, Notice, State,
};
use crate::view::FILTER_ID;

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
    use MonitorMessage as M;
    if takes_the_keys_back(&message) {
        state.focus.leave_bar();
    }
    let areas = Areas::of(state, ctx.window_size, ctx.panes);
    let visible = areas.visible_rows();
    if matches!(message, M::Move(_) | M::PageMove(_) | M::First | M::Last) {
        state.last_navigation = Some(ctx.now);
        state.cursor_by = CursorBy::User;
    }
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
        M::Move(by) => move_to(state, state.cursor_index.saturating_add_signed(by), ctx),
        M::PageMove(pages) => {
            let by = pages.saturating_mul(visible as isize);
            move_to(state, state.cursor_index.saturating_add_signed(by), ctx)
        }
        M::First => move_to(state, 0, ctx),
        M::Last => move_to(state, state.list.rows.len(), ctx),
        M::Scroll(delta) => {
            let mut cursor = state.cursor_index;
            state
                .window
                .scroll(delta, state.list.rows.len(), visible, &mut cursor);
            state.select_row(cursor);
            state.cursor_by = CursorBy::User;
            refresh(state, ctx, Why::Rows);
            none()
        }
        M::SelectRow(key) => {
            state.menu = None;
            state.focus.go_to(Area::List);
            select(state, &key);
            refresh(state, ctx, Why::Rows);
            (check_filter_focus(), None)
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
        M::ToggleDetail => match &state.selected {
            Some(RowKey::More(program)) => toggle_rest(state, program.clone(), ctx),
            _ => {
                state.detail_open = !state.detail_open;
                keep_cursor_in_view(state, ctx);
                refresh(state, ctx, Why::Resized);
                none()
            }
        },
        M::ToggleGroup(key) => toggle_group(state, key, ctx),
        M::ToggleRest(program) => toggle_rest(state, program, ctx),
        M::ClickedAway => (check_filter_focus(), None),
        M::FilterFocusChecked(focused) => {
            state.filter_focused = focused;
            none()
        }
        M::FilterChanged(filter) => {
            state.filter = filter;
            state.filter_focused = true;
            state.restart_list();
            looked(state, ctx)
        }
        M::FocusFilter => {
            state.filter_focused = true;
            (operation::focus(FILTER_ID), None)
        }
        M::FilterDone => {
            state.filter_focused = false;
            (release_focus(), None)
        }
        M::Escape => escape(state, ctx),
        M::AskEnd => {
            ask_end(state, ctx.unix_now);
            none()
        }
        M::ConfirmEnd(force) => confirm_end(state, force),
        M::CancelEnd => {
            state.end_dialog = None;
            none()
        }
        M::DialogEnter => match state.end_dialog.as_ref().map(|dialog| dialog.focus) {
            Some(EndFocus::Force) => confirm_end(state, EndForce::Force),
            Some(EndFocus::Ask) => confirm_end(state, EndForce::Ask),
            Some(EndFocus::Cancel) | None => {
                state.end_dialog = None;
                none()
            }
        },
        M::DialogFocus(forwards) => {
            if let Some(dialog) = state.end_dialog.as_mut() {
                dialog.next(forwards);
            }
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
        M::OpenMenu(key) => {
            if select(state, &key) {
                refresh(state, ctx, Why::Rows);
                open_menu(state, key, ctx.pointer, ctx);
            }
            (check_filter_focus(), None)
        }
        M::OpenMenuAtCursor => {
            if let Some(key) = state.selected.clone() {
                let row = state
                    .cursor_index
                    .saturating_sub(state.window.offset(state.list.rows.len(), visible));
                let width = areas.list().width;
                let at = Point::new(
                    ctx.window_size.width - width + width / 4.0,
                    (areas.rows_top() + ROW_HEIGHT * (row as f32 + 1.0))
                        .min(ctx.window_size.height),
                );
                open_menu(state, key, at, ctx);
            }
            none()
        }
        M::MenuKey => {
            if state.end_dialog.is_some() || state.filter_focused {
                none()
            } else if state.menu.is_some() {
                update(state, M::MenuClose, ctx)
            } else {
                update(state, M::OpenMenuAtCursor, ctx)
            }
        }
        M::MenuHover(entry) => {
            if let Some(menu) = state.menu.as_mut() {
                menu.selected = entry;
            }
            none()
        }
        M::MenuMove(by) => {
            let count = state.menu_entries().len() as isize;
            if let Some(menu) = state.menu.as_mut() {
                menu.selected = (menu.selected as isize + by).rem_euclid(count.max(1)) as usize;
            }
            none()
        }
        M::MenuChoose(entry) => choose_entry(state, entry, ctx),
        M::MenuActivate => match state.menu.as_ref().map(|menu| menu.selected) {
            Some(selected) => choose_entry(state, selected, ctx),
            None => none(),
        },
        M::MenuClose => {
            state.menu = None;
            (check_filter_focus(), None)
        }
        M::OpenDrive(folder) => open_drive(state, folder),
        M::AskWhyDiskFull | M::OpenSpace => (Task::none(), Some(Action::AskWhyDiskFull)),
        M::Page(key) => page_key_pressed(state, key, ctx),
        M::Split(moved) => {
            let layout = Layout::new(ctx.window_size, ctx.panes);
            let resized = state.split.update(moved, |split| layout.pane(split));
            keep_cursor_in_view(state, ctx);
            refresh(state, ctx, Why::Resized);
            (Task::none(), resized.map(Action::PaneResized))
        }
        M::DriveMove(by) => {
            let last = state.head.drives.len().saturating_sub(1);
            if state.drive_list_has_focus() {
                state.drive_at = state.drive_at.saturating_add_signed(by).min(last);
            }
            none()
        }
        M::DriveOpen => {
            let folder = state
                .drive_focus()
                .and_then(|at| state.head.drives.get(at))
                .map(|drive| drive.mount.clone());
            match folder {
                Some(mount) => open_drive(state, mount),
                None => none(),
            }
        }
    }
}

fn open_drive(state: &mut State, folder: std::path::PathBuf) -> Outcome {
    let (close_task, _) = close(state);
    (close_task, Some(Action::GoToFolder { folder, file: None }))
}

/// A click can take the focus from the filter field without telling anyone, so
/// the flag is read back from the toolkit instead of being kept in step.
fn check_filter_focus() -> Task<MonitorMessage> {
    operation::is_focused(FILTER_ID).map(MonitorMessage::FilterFocusChecked)
}

fn none() -> Outcome {
    (Task::none(), None)
}

/// Another time, span, view or order: everything is read again.
fn looked(state: &mut State, ctx: &Ctx) -> Outcome {
    state.menu = None;
    // Another time shown names another program; a row chosen by hand stays chosen.
    if state.cursor_by != CursorBy::User {
        state.cursor_by = CursorBy::Nobody;
        state.cursor_index = 0;
        state.last_navigation = None;
        state.window = ListWindow::default();
    }
    refresh(state, ctx, Why::Looked);
    (check_filter_focus(), None)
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

/// The cursor stays on the row that stands for the rest of a group.
fn toggle_rest(state: &mut State, program: ProgramKey, ctx: &Ctx) -> Outcome {
    select(state, &RowKey::More(program.clone()));
    if !state.looking.opened.remove(&program) {
        state.looking.opened.insert(program);
    }
    looked(state, ctx)
}

/// The cursor goes to the group that was opened or closed. A filter keeps all of them open.
fn toggle_group(state: &mut State, key: Option<ProgramKey>, ctx: &Ctx) -> Outcome {
    if !state.looking.is_tree() || !state.filter.trim().is_empty() {
        return none();
    }
    if let (None, Some(RowKey::More(program))) = (&key, &state.selected) {
        return toggle_rest(state, program.clone(), ctx);
    }
    let leading = key.or_else(|| {
        state
            .list
            .rows
            .iter()
            .take(state.cursor_index.saturating_add(1))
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
    select(state, &row);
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

fn select(state: &mut State, key: &RowKey) -> bool {
    let row = state.list.rows.iter().position(|row| row.key == *key);
    if let Some(position) = row {
        state.select_row(position);
        state.cursor_by = CursorBy::User;
        forget_answer(state);
    }
    row.is_some()
}

fn move_to(state: &mut State, row: usize, ctx: &Ctx) -> Outcome {
    state.select_row(row);
    forget_answer(state);
    keep_cursor_in_view(state, ctx);
    refresh(state, ctx, Why::Rows);
    none()
}

fn keep_cursor_in_view(state: &mut State, ctx: &Ctx) {
    let visible = Areas::of(state, ctx.window_size, ctx.panes).visible_rows();
    state
        .window
        .ensure_visible(state.cursor_index, state.list.rows.len(), visible);
}

fn open(state: &mut State, ctx: &Ctx) -> Outcome {
    state.open = true;
    state.looking = looking_for(state.settings.sort);
    state.filter.clear();
    state.filter_focused = false;
    state.restart_list();
    state.head = HeadData::default();
    state.list = ListData::default();
    state.menu = None;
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
    state.menu = None;
    state.end_dialog = None;
    state.filter_focused = false;
    state.head = HeadData::default();
    state.list = ListData::default();
    state.focus.go_to(Area::List);
    state.awaiting_since = None;
    state.pace_recorder();
    state.forget_if_idle();
    (release_focus(), Some(Action::Closed))
}

/// Esc closes one layer: the dialog, the menu, the drive list or handle, the
/// filter, the look back, the page.
fn escape(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.end_dialog.take().is_some() || state.menu.take().is_some() {
        none()
    } else if state.bar_has_focus() {
        state.focus.leave_bar();
        none()
    } else if state.drive_list_has_focus() {
        state.focus.go_to(Area::List);
        none()
    } else if state.filter_focused || !state.filter.is_empty() {
        state.filter_focused = false;
        state.filter.clear();
        state.restart_list();
        refresh(state, ctx, Why::Looked);
        (release_focus(), None)
    } else if state.looking.at.take().is_some() {
        looked(state, ctx)
    } else {
        close(state)
    }
}

/// How far Shift+arrow goes back, in single steps.
const LONG_STEP: isize = 10;

/// Tab moves the keys on; the filter field has to let go of them too.
fn page_key_pressed(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let leaves_filter =
        state.key_mode() == KeyMode::Field && matches!(key, PageKey::NextStop { .. });
    let (task, action) = match page_message(state, key, ctx) {
        Some(meant) => update(state, meant, ctx),
        None => none(),
    };
    let released = if leaves_filter {
        release_focus()
    } else {
        Task::none()
    };
    (Task::batch([task, released]), action)
}

/// What a key of the shared pages means here: a dialog and the menu first, then the handles,
/// then the drive list, else the list of programs.
fn page_message(state: &mut State, key: PageKey, ctx: &Ctx) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    match state.key_mode() {
        KeyMode::Question => return dialog_message(key),
        KeyMode::Menu => return menu_message(state, key),
        KeyMode::Field if matches!(key, PageKey::NextStop { .. }) => {
            state.filter_focused = false;
        }
        KeyMode::List | KeyMode::Field | KeyMode::Text => {}
    }
    let has_detail = Areas::of(state, ctx.window_size, ctx.panes)
        .detail_pane()
        .is_some();
    let had_drives = state.drive_list_has_focus();
    let taken = state
        .focus
        .key(key, &tab_stops(state, has_detail, SANDBOXED));
    if !had_drives && state.drive_list_has_focus() {
        state.drive_at = 0;
    }
    match taken {
        BarKey::Split(moved) => return Some(M::Split(moved)),
        BarKey::Done => {
            return matches!(key, PageKey::NextStop { .. }).then_some(M::FilterFocusChecked(false))
        }
        BarKey::NotMine => {}
    }
    if state.drive_list_has_focus() {
        match key {
            PageKey::Move(Step::Up) => return Some(M::DriveMove(-1)),
            PageKey::Move(Step::Down) => return Some(M::DriveMove(1)),
            PageKey::Enter => return Some(M::DriveOpen),
            _ => {}
        }
    }
    match key {
        PageKey::Move(step) | PageKey::Extend(step) => Some(match step {
            Step::Up => M::Move(-1),
            Step::Down => M::Move(1),
            Step::PageUp => M::PageMove(-1),
            Step::PageDown => M::PageMove(1),
            Step::First => M::First,
            Step::Last => M::Last,
        }),
        PageKey::Side { right, coarse } => {
            let steps = if coarse { LONG_STEP } else { 1 };
            Some(M::LookBack(if right { steps } else { -steps }))
        }
        PageKey::Enter if state.filter_focused => Some(M::FilterDone),
        PageKey::Enter => Some(M::ToggleDetail),
        PageKey::Escape => Some(M::Escape),
        // The App Store build has no list and so no filter field to focus.
        PageKey::Find if !SANDBOXED => Some(M::FocusFilter),
        PageKey::Menu => Some(M::OpenMenuAtCursor),
        PageKey::Space if state.looking.is_tree() => Some(M::ToggleGroup(None)),
        PageKey::Find | PageKey::Space | PageKey::MarkAll | PageKey::NextStop { .. } => None,
    }
}

fn dialog_message(key: PageKey) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    match key {
        PageKey::Side { right, .. } => Some(M::DialogFocus(right)),
        PageKey::NextStop { back } => Some(M::DialogFocus(!back)),
        PageKey::Enter => Some(M::DialogEnter),
        PageKey::Escape => Some(M::Escape),
        _ => None,
    }
}

fn menu_message(state: &State, key: PageKey) -> Option<MonitorMessage> {
    use MonitorMessage as M;
    let at = state.menu.as_ref().map_or(0, |menu| menu.selected) as isize;
    let end = state.menu_entries().len().saturating_sub(1) as isize;
    match key {
        PageKey::Move(Step::Up) => Some(M::MenuMove(-1)),
        PageKey::Move(Step::Down) => Some(M::MenuMove(1)),
        PageKey::Move(Step::First) => Some(M::MenuMove(-at)),
        PageKey::Move(Step::Last) => Some(M::MenuMove(end - at)),
        PageKey::Enter => Some(M::MenuActivate),
        PageKey::Escape => Some(M::Escape),
        PageKey::Menu => Some(M::MenuClose),
        _ => None,
    }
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

fn open_menu(state: &mut State, key: RowKey, at: Point, ctx: &Ctx) {
    let entries = state.menu_entries().len();
    let height = ncrs_ui_kit::popup_menu::popup_menu_height(entries);
    let origin = Point::new(
        at.x.min(ctx.window_size.width - ncrs_ui_kit::popup_menu::POPUP_MENU_WIDTH)
            .max(0.0),
        at.y.min(ctx.window_size.height - height).max(0.0),
    );
    state.menu = Some(Menu {
        key,
        origin,
        selected: 0,
    });
}

fn choose_entry(state: &mut State, selected: usize, ctx: &Ctx) -> Outcome {
    let Some(menu) = state.menu.take() else {
        return none();
    };
    let Some(&entry) = state.menu_entries().get(selected) else {
        return none();
    };
    if !state.entry_is_enabled(entry, &menu.key) || !select(state, &menu.key) {
        return none();
    }
    match entry {
        MenuEntry::Kill => {
            ask_end(state, ctx.unix_now);
            none()
        }
        MenuEntry::CopyCommandLine => copy_command(state),
        MenuEntry::GoToFolder => go_to_folder(state),
    }
}
