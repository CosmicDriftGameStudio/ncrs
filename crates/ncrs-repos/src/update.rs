//! `open` and `update`: the list, the cursor and marks, the scan, the learned
//! repos and the bulk actions.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use iced::{Size, Task};
use ncrs_config::repos::ReposSettings;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::page::keys::{KeyMode, PageKey};
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};
use ncrs_ui_kit::page::tab_stops::BarKey;
use ncrs_ui_kit::repo_row::RepoColumn;
use ncrs_ui_kit::splitter::SplitMessage;

use crate::action::Action;
use crate::bulk::BulkAction;
use crate::cleanup;
use crate::cleanup_tasks;
use crate::ctx::Ctx;
use crate::menu::menu_items;
use crate::message::{AtCursor, Done, Message, Ui};
use crate::panes::{tab_stops, Area, Layout, Split};
use crate::rows::{self, is_hidden_worktree, GroupKey, RepoStop, Row, RowKind};
use crate::run;
use crate::scan::{ScanRequest, ScanResult};
use crate::state::{Scope, State};
use crate::store::{Origin, ScanStamp, Store};
use crate::summary::Reading;
use crate::tasks;
use crate::texts::store_error_text;

fn layout_of(state: &State, ctx: &Ctx) -> Layout {
    Layout::of(
        state,
        Size::new(ctx.window_width, ctx.window_height),
        ctx.panes,
    )
}

/// How often the tab reads the repositories again while it is in view.
pub const REFRESH_EVERY: Duration = Duration::from_secs(60);

pub type Outcome = (Task<Message>, Vec<Action>);

fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

/// Reads the list from `repos.toml` and starts what the tab needs: the state
/// of every repository and the scan of the project folders. A file that cannot
/// be read is named once and then left alone: the list stays in memory.
pub fn open(ctx: &Ctx) -> (State, Task<Message>) {
    let mut state = match ctx.file.as_deref().map(Store::read).transpose() {
        Ok(store) => State::new(store.unwrap_or_default(), ctx.file.clone()),
        Err(error) => {
            let mut unsaved = State::new(Store::default(), None);
            unsaved.failure = Some(store_error_text(&error, ctx.lang));
            unsaved
        }
    };
    state.open_roots.clone_from(&ctx.open_roots);
    state.show_worktrees = ctx.settings.show_worktrees;
    let reads = refresh(&mut state, ctx);
    let scan = start_scan(&mut state, ctx, false);
    (state, Task::batch([reads, scan]))
}

/// Reads every repository again, unless a run is going: its results are newer.
fn refresh(state: &mut State, ctx: &Ctx) -> Task<Message> {
    if state.run.as_ref().is_some_and(|run| !run.is_finished()) {
        return Task::none();
    }
    state.refreshed_at = Some(ctx.now);
    for path in state.store.paths() {
        enqueue_read(state, path);
    }
    pump_reads(state, ctx)
}

fn is_stale(state: &State, ctx: &Ctx) -> bool {
    state
        .refreshed_at
        .and_then(|last| ctx.now.duration_since(last).ok())
        .is_none_or(|age| age >= REFRESH_EVERY)
}

pub fn enqueue_read(state: &mut State, path: PathBuf) {
    if !state.read_queue.contains(&path) {
        state.read_queue.push_back(path);
    }
}

pub fn pump_reads(state: &mut State, ctx: &Ctx) -> Task<Message> {
    let limit = usize::from(ctx.settings.concurrency).max(1);
    let mut started = Vec::new();
    while state.reads_running < limit {
        let Some(path) = state.read_queue.pop_front() else {
            break;
        };
        state.reads_running += 1;
        started.push(tasks::read(path, Arc::clone(&state.stop)));
    }
    Task::batch(started)
}

/// Starts the scan. Without `manual` it only looks at the project folders,
/// and at `~` once; with it, at everything the settings name.
fn start_scan(state: &mut State, ctx: &Ctx, manual: bool) -> Task<Message> {
    if state.scanning.is_some() {
        return Task::none();
    }
    let mut settings = ctx.settings.clone();
    if !manual {
        settings.scan_home = settings.scan_home && !state.store.home_scanned;
    }
    if !settings.has_roots() {
        return Task::none();
    }
    let stop = Arc::new(AtomicBool::new(false));
    let request = ScanRequest::from_settings(
        &settings,
        ctx.home.as_deref(),
        ctx.sandbox_roots.clone(),
        Arc::clone(&stop),
    );
    state.scanning = Some(stop);
    tasks::scan(request)
}

fn persist(state: &mut State, ctx: &Ctx) {
    let Some(file) = &state.file else {
        return;
    };
    state.failure = state
        .store
        .write(file)
        .err()
        .map(|error| store_error_text(&error, ctx.lang));
}

fn is_repo_row(state: &State, path: &Path) -> bool {
    state.store.contains(path) && !is_hidden_worktree(path, &state.store, &state.readings)
}

fn toggle_favourite(state: &mut State, path: &Path, ctx: &Ctx) {
    if state.store.toggle_favourite(path).is_some() {
        persist(state, ctx);
    }
}

fn remove(state: &mut State, path: &Path, ctx: &Ctx) {
    if state.store.remove(path) {
        forget(state, path);
        persist(state, ctx);
    }
}

/// What the tab knows of a repository that is off the list.
fn forget(state: &mut State, path: &Path) {
    state.readings.remove(path);
    state.cleanable.remove(path);
    state.read_queue.retain(|queued| queued != path);
    let gone = RepoStop::Row(path.to_path_buf());
    state.page.list_mut().retain(|marked| *marked != gone);
    // The last problem left the list: without its filter the others come back.
    if state.open_groups().is_empty() {
        if let Some(run) = state.run.as_mut() {
            run.only_problems = false;
        }
    }
}

fn open_tab(path: &Path, state: &State) -> Vec<Action> {
    match state.readings.get(path) {
        Some(reading) if reading.is_unreachable() => Vec::new(),
        _ => vec![Action::OpenGitTab(path.to_path_buf())],
    }
}

fn open_in_tabs(state: &State) -> Vec<Action> {
    let mut paths = state.marked_repos();
    if paths.is_empty() {
        paths.extend(state.cursor());
    }
    open_tabs(state, paths)
}

fn open_tabs(state: &State, mut paths: Vec<PathBuf>) -> Vec<Action> {
    paths.retain(|path| {
        state
            .readings
            .get(path)
            .is_none_or(|read| !read.is_unreachable())
    });
    if paths.is_empty() {
        Vec::new()
    } else {
        vec![Action::OpenGitTabs(paths)]
    }
}

pub fn learn(state: &mut State, path: PathBuf, origin: Origin, ctx: &Ctx) -> Task<Message> {
    if !state.store.add(path.clone(), origin, None) {
        return Task::none();
    }
    persist(state, ctx);
    enqueue_read(state, path);
    pump_reads(state, ctx)
}

/// Starts the scan of everything the settings name, after the one that runs.
fn rescan(state: &mut State, ctx: &Ctx) -> Task<Message> {
    if let Some(flag) = &state.scanning {
        flag.store(true, Ordering::Relaxed);
        state.scan_again = true;
        return Task::none();
    }
    start_scan(state, ctx, true)
}

/// The folders repositories are searched in.
fn sources(ctx: &Ctx) -> Vec<PathBuf> {
    let home = ctx.home.clone().filter(|_| ctx.settings.scan_home);
    ctx.settings.sources.iter().cloned().chain(home).collect()
}

fn drop_unfound(state: &mut State, result: &ScanResult, ctx: &Ctx) {
    for path in state.store.drop_unfound(result, &sources(ctx)) {
        forget(state, &path);
    }
}

fn scanned(state: &mut State, result: &ScanResult, ctx: &Ctx) -> Task<Message> {
    state.scanning = None;
    let known: Vec<PathBuf> = state
        .store
        .repos
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    state.store.merge_found(&result.found);
    if !result.stopped {
        drop_unfound(state, result, ctx);
        state.store.last_scan = Some(ScanStamp {
            at: ctx
                .now
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
            repos: u64::try_from(result.found.len()).unwrap_or(u64::MAX),
            millis: result.millis,
        });
        state.store.home_scanned = ctx.settings.scan_home && ctx.home.is_some();
    }
    persist(state, ctx);
    for (path, _) in &result.found {
        if !known.contains(path) {
            enqueue_read(state, path.clone());
        }
    }
    let reads = pump_reads(state, ctx);
    if std::mem::take(&mut state.scan_again) {
        return Task::batch([reads, start_scan(state, ctx, true)]);
    }
    reads
}

/// Escape with no dialog, menu or field open: one layer for each press. A run and a clean-up that
/// are going stay, and the tab with them.
fn escape(state: &mut State) -> Vec<Action> {
    let closed_a_layer =
        cleanup::close(state) || state.run.take_if(|run| run.is_finished()).is_some();
    // A run that is going keeps the tab open.
    if state.page.leaves(closed_a_layer) && state.run.is_none() {
        vec![Action::Closed]
    } else {
        Vec::new()
    }
}

fn is_reachable(state: &State, path: &Path) -> bool {
    !state.reading(path).is_some_and(Reading::is_unreachable)
}

/// A shortcut acts on the row the user sees the cursor on, so it rests while the keys are elsewhere.
fn at_cursor(state: &mut State, shortcut: AtCursor, ctx: &Ctx) -> Vec<Action> {
    let row = state.cursor().filter(|_| state.has_keys(Area::List));
    let Some(path) = row.filter(|path| is_repo_row(state, path)) else {
        return Vec::new();
    };
    match shortcut {
        AtCursor::Favourite => toggle_favourite(state, &path, ctx),
        AtCursor::Remove if !is_reachable(state, &path) => remove(state, &path, ctx),
        AtCursor::ShowInFiles if is_reachable(state, &path) => {
            return vec![Action::ShowInFiles(path)];
        }
        AtCursor::OpenTerminal if is_reachable(state, &path) => {
            return vec![Action::OpenTerminal(path)];
        }
        AtCursor::CopyPath => return vec![Action::CopyPath(path)],
        AtCursor::Remove | AtCursor::ShowInFiles | AtCursor::OpenTerminal => {}
    }
    Vec::new()
}

fn toggle_group(state: &mut State, key: &GroupKey) {
    let mut groups = state.open_groups().into_iter();
    if let Some(group) = groups.find(|group| group.key == *key) {
        let rows: Vec<_> = group.rows.iter().map(Row::stop).collect();
        state.page.list_mut().toggle_rows(&rows);
    }
}

/// The box of the whole list has unticked what is shown: a mark that is hidden goes with it.
fn drop_hidden_marks(state: &mut State, shown: &[Stop<RepoStop>]) {
    let mut boxes = shown
        .iter()
        .filter_map(|stop| state.page.list().is_on(stop));
    let has_unticked = boxes.next().is_some_and(|is_on| !is_on);
    if has_unticked {
        state.page.list_mut().retain(|_| false);
    }
}

/// An entry is checked again when it is picked: the repository may have changed since the menu opened.
fn still_offered(state: &State, picked: &Message, ctx: &Ctx) -> bool {
    let row = state.cursor();
    let items = row.map(|path| menu_items(state, &path, ctx));
    items
        .into_iter()
        .flatten()
        .flatten()
        .any(|item| item.message.as_ref() == Some(picked))
}

/// The keys, the pointer and the filter of the list.
fn list(state: &mut State, message: PageMessage<RepoStop>, ctx: &Ctx) -> Outcome {
    if message.goes_to_the_list() || matches!(message, PageMessage::Typed(_)) {
        state.focus.go_to(Area::List);
    }
    let is_box_of_the_list = message == PageMessage::AllTicked;
    // The box takes the rows of the folded groups along, as the box of a group does.
    let stops = if is_box_of_the_list {
        rows::stops(&state.open_groups())
    } else {
        state.stops()
    };
    let (task, asked) = state.page.update(message, &stops);
    if is_box_of_the_list {
        drop_hidden_marks(state, &stops);
    }
    let heard = task.map(Message::Page);
    match asked {
        Asked::Open(RepoStop::Row(path)) => (heard, open_tab(&path, state)),
        Asked::MarkGroup(RepoStop::Group(key)) => {
            toggle_group(state, &key);
            quiet(heard)
        }
        Asked::MenuFor(RepoStop::Row(path)) => {
            let items = menu_items(state, &path, ctx);
            let shown = state.page.show_menu(items).map(Message::Page);
            quiet(Task::batch([heard, shown]))
        }
        Asked::Send(picked) if still_offered(state, &picked, ctx) => {
            let (started, actions) = update(state, picked, ctx);
            (Task::batch([heard, started]), actions)
        }
        Asked::Escape => (heard, escape(state)),
        Asked::Send(_)
        | Asked::Nothing
        | Asked::Open(_)
        | Asked::MarkGroup(_)
        | Asked::MenuFor(_) => quiet(heard),
    }
}

/// A key goes to what lies on top: a dialog, the menu or the filter, a bar, then the area that has
/// the keys.
fn key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if state.credential.is_some() {
        crate::credential::key(state, key);
        return quiet(Task::none());
    }
    if state.key_mode() == KeyMode::Question {
        return cleanup::question_key(state, key, ctx);
    }
    if state.clone.is_some() {
        if key == PageKey::Escape {
            crate::clone::close(state);
        }
        return quiet(Task::none());
    }
    let left = match (state.page.mode(), key) {
        (KeyMode::List, _) => Task::none(),
        (KeyMode::Field, PageKey::NextStop { .. }) => state.page.shut().map(Message::Page),
        _ => return list(state, PageMessage::Key(key), ctx),
    };
    let stops = tab_stops(state);
    match state.focus.key(key, &stops) {
        BarKey::NotMine => {}
        BarKey::Done => return quiet(left),
        BarKey::Split(message) => return pane_split(state, message, ctx),
    }
    match key {
        PageKey::Escape => (Task::none(), escape(state)),
        PageKey::Find => {
            state.focus.go_to(Area::List);
            list(state, PageMessage::Key(key), ctx)
        }
        _ if state.has_keys(Area::Cleanup) => quiet(cleanup::pane(state, PageMessage::Key(key))),
        _ => list(state, PageMessage::Key(key), ctx),
    }
}

fn pane_split(state: &mut State, message: SplitMessage<Split>, ctx: &Ctx) -> Outcome {
    let layout = layout_of(state, ctx);
    let resized = state.panes.update(message, |bar| layout.pane(bar));
    let actions = resized.map(Action::PaneResized).into_iter().collect();
    (Task::none(), actions)
}

fn column_split(state: &mut State, message: SplitMessage<RepoColumn>, ctx: &Ctx) -> Outcome {
    let cleanup_room = layout_of(state, ctx).cleanup_room();
    let resized = state.split.update(message, |column| {
        crate::resize::pane_of(column, &ctx.settings, ctx.window_width, cleanup_room)
    });
    let changed = resized.map(|split| ReposSettings {
        columns: crate::resize::widths_after(split, ctx.settings.columns),
        ..ctx.settings.clone()
    });
    let actions = changed.map(Action::SettingsChanged).into_iter().collect();
    (Task::none(), actions)
}

fn toggle_worktrees(state: &mut State, ctx: &Ctx) -> Outcome {
    let owner_of_worktree = state
        .cursor()
        .and_then(|path| state.row(&path))
        .filter(|row| row.kind == RowKind::Worktree)
        .map(|row| row.owner);
    state.show_worktrees = !state.show_worktrees;
    if let Some(owner) = owner_of_worktree.filter(|_| !state.show_worktrees) {
        state.page.list_mut().move_to(RepoStop::Row(owner));
    }
    (
        state.page.into_view().map(Message::Page),
        vec![Action::SettingsChanged(ReposSettings {
            show_worktrees: state.show_worktrees,
            ..ctx.settings.clone()
        })],
    )
}

fn repo_picked(state: &mut State, folder: &Path, ctx: &Ctx) -> Task<Message> {
    let Some(root) = ncrs_git::repository_root_of(folder) else {
        state.notice = Some(fill_template(
            ctx.lang.text(Msg::ReposNotARepo),
            &[("{folder}", &folder.to_string_lossy())],
        ));
        return Task::none();
    };
    learn(state, root, Origin::Manual, ctx)
}

fn bulk(state: &mut State, action: BulkAction, ctx: &Ctx) -> Task<Message> {
    let targets = state.targets();
    let on_worktree_row = state
        .cursor()
        .is_some_and(|path| state.is_worktree_row(&path));
    if action == BulkAction::Push && targets.0 == Scope::Row && on_worktree_row {
        return Task::none();
    }
    run::start(state, action, targets, ctx)
}

fn ui(state: &mut State, incoming: Ui, ctx: &Ctx) -> Outcome {
    let message = match crate::clone::update(state, incoming, ctx) {
        Ok(outcome) => return outcome,
        Err(other) => other,
    };
    let mut actions = Vec::new();
    let mut task = Task::none();
    match message {
        Ui::AtCursor(_) | Ui::Bulk(_) | Ui::BulkOn(..) if state.credential.is_some() => {}
        Ui::Bulk(_) | Ui::BulkOn(..) | Ui::RetryFailed if state.cleanup.is_some() => {}
        Ui::AtCursor(shortcut) => actions = at_cursor(state, shortcut, ctx),
        Ui::FavouriteClicked(path) => toggle_favourite(state, &path, ctx),
        Ui::RowRemoved(path) => remove(state, &path, ctx),
        Ui::ShowInFiles(path) => actions.push(Action::ShowInFiles(path)),
        Ui::OpenTerminal(path) => actions.push(Action::OpenTerminal(path)),
        Ui::CopyPath(path) => actions.push(Action::CopyPath(path)),
        Ui::OnlyNeedingActionToggled => state.only_needing_action = !state.only_needing_action,
        Ui::ShowWorktreesToggled => return toggle_worktrees(state, ctx),
        Ui::ScanNow => {
            state.scan_again = false;
            if let Some(flag) = &state.scanning {
                flag.store(true, Ordering::Relaxed);
            } else {
                task = start_scan(state, ctx, true);
            }
        }
        Ui::AddRepo => actions.push(Action::PickFolder),
        Ui::RepoPicked(folder) => task = repo_picked(state, &folder, ctx),
        Ui::Bulk(action) => task = bulk(state, action, ctx),
        Ui::BulkOn(action, path) => {
            let targets = state.targets_of_row(&path);
            task = run::start(state, action, targets, ctx);
        }
        Ui::RetryFailed => task = run::retry_failed(state, ctx),
        Ui::OnlyProblemsToggled => {
            if let Some(run) = state.run.as_mut() {
                run.only_problems = !run.only_problems;
            }
        }
        Ui::CloseResult => {
            state.run.take_if(|run| run.is_finished());
        }
        Ui::OpenInTabs => actions = open_in_tabs(state),
        Ui::OpenInTabsFrom(path) if state.is_marked(&path) => actions = open_in_tabs(state),
        Ui::OpenInTabsFrom(path) => actions = open_tabs(state, vec![path]),
        Ui::ShowInGitTab(path) => actions = open_tab(&path, state),
        Ui::ShowDetails(path) => {
            if let Some(run) = state.run.as_mut() {
                run.details = (run.details.as_ref() != Some(&path)).then_some(path);
            }
        }
        Ui::AskWhyDiskFull => actions.push(Action::AskWhyDiskFull),
        Ui::Cleanup(pressed) => return cleanup::update(state, pressed, ctx),
        // Taken by `clone::update` above.
        Ui::CloneOpen
        | Ui::CloneUrlChanged(_)
        | Ui::ClonePickTarget
        | Ui::CloneTargetPicked(_)
        | Ui::CloneRun
        | Ui::CloneClose => {}
    }
    (task, actions)
}

fn done(state: &mut State, message: Done, ctx: &Ctx) -> Outcome {
    quiet(match message {
        Done::Rescan => rescan(state, ctx),
        Done::Scanned(result) => scanned(state, &result, ctx),
        Done::Learn(root) if ctx.settings.learn_from_panel => {
            learn(state, root, Origin::Learned, ctx)
        }
        Done::WorktreeRemoved(folder) => {
            remove(state, &folder, ctx);
            Task::none()
        }
        Done::SummaryRead(path, reading) => {
            state.reads_running = state.reads_running.saturating_sub(1);
            if state.store.contains(&path) {
                state.readings.insert(path, *reading);
            }
            pump_reads(state, ctx)
        }
        Done::CleanableRead(path, count) => {
            match count {
                Some(branches) => state.cleanable.insert(path, branches),
                None => state.cleanable.remove(&path),
            };
            Task::none()
        }
        Done::Tick => refresh(state, ctx),
        Done::Shown if is_stale(state, ctx) => refresh(state, ctx),
        Done::Learn(_) | Done::Shown => Task::none(),
        Done::StepDone(job, path, executed) => {
            let has_new_state = executed.after.is_some();
            run::finish(state, ctx, job, path.clone(), *executed);
            let next = run::pump(state, ctx);
            if !has_new_state {
                return quiet(next);
            }
            let counted = cleanup_tasks::cleanable(path.clone(), Arc::clone(&state.stop));
            return (
                Task::batch([next, counted]),
                vec![Action::RepoChanged(path)],
            );
        }
        Done::CredentialAsked(request) => crate::credential::asked(state, request),
        Done::CloneDone(result) => crate::clone::done(state, result, ctx),
        Done::Cleanup(result) => return cleanup::done(state, result, ctx),
    })
}

fn routed(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    match message {
        Message::Page(PageMessage::Key(pressed)) | Message::Pane(PageMessage::Key(pressed)) => {
            key(state, pressed, ctx)
        }
        Message::Page(incoming) => list(state, incoming, ctx),
        Message::Pane(incoming) => {
            let left_the_filter = if incoming.goes_to_the_list() {
                state.focus.go_to(Area::Cleanup);
                state.page.shut().map(Message::Page)
            } else {
                Task::none()
            };
            quiet(left_the_filter.chain(cleanup::pane(state, incoming)))
        }
        Message::Split(incoming) => column_split(state, incoming, ctx),
        Message::PaneSplit(incoming) => pane_split(state, incoming, ctx),
        Message::Credential(incoming) => {
            crate::credential::update(state, incoming);
            quiet(Task::none())
        }
        Message::Ui(incoming) => {
            if !matches!(incoming, Ui::AtCursor(_)) {
                state.focus.leave_bar();
            }
            ui(state, incoming, ctx)
        }
        Message::Done(incoming) => done(state, incoming, ctx),
    }
}

/// Whether `message` can bring the rows into another order or change which are shown, by the
/// person's own doing: a background read must not move the view.
const fn may_move_rows(message: &Message) -> bool {
    matches!(
        message,
        Message::Ui(_) | Message::Page(PageMessage::Typed(_) | PageMessage::Key(PageKey::Escape))
    )
}

fn place_of_cursor(state: &State) -> Option<usize> {
    let stops = state.stops();
    let cursor = state.page.list().cursor(&stops)?;
    stops.iter().position(|stop| stop.key == cursor.key)
}

/// Whether the person did something in the list, the pane or the bars.
const fn is_a_press(message: &Message) -> bool {
    match message {
        Message::Ui(_) | Message::Page(PageMessage::Key(_) | PageMessage::Typed(_)) => true,
        Message::Pane(PageMessage::Key(_)) => true,
        Message::Page(pointed) => pointed.goes_to_the_list(),
        Message::Pane(pointed) => pointed.goes_to_the_list(),
        _ => false,
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    state.open_roots.clone_from(&ctx.open_roots);
    if is_a_press(&message) {
        state.notice = None;
    }
    let place = may_move_rows(&message).then(|| place_of_cursor(state));
    let (task, actions) = routed(state, message, ctx);
    let stops = state.stops();
    state.page.settle(&stops);
    let has_moved = place.is_some_and(|before| before != place_of_cursor(state));
    let scrolled = if has_moved {
        state.page.into_view().map(Message::Page)
    } else {
        Task::none()
    };
    let outcome = (Task::batch([task, scrolled]), actions);
    if let Some(cleanup) = state.cleanup.as_mut() {
        let lines = cleanup.stops();
        cleanup.page.settle(&lines);
    }
    outcome
}
