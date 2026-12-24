//! Which area has the keys, and what each area makes of a key every page knows.

use iced::Task;
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};
use ncrs_ui_kit::page::question::Answer;
use ncrs_ui_kit::page::tab_stops::{BarKey, TabStop};
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_to_edge};
use ncrs_ui_kit::row_scroll::{row_into_view, FOCUSED_ROW_ID};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::actions::{Dialog, MenuTarget, WipFocus};
use crate::cleanup;
use crate::commit_menu;
use crate::ctx::Ctx;
use crate::file_views::{self, middle, Middle};
use crate::handlers;
use crate::load;
use crate::menu;
use crate::message::Message;
use crate::navigate;
use crate::panes::{right_pane_of, RightPane, Split};
use crate::picker;
use crate::range_select;
use crate::state::{Area, CommitRow, Section, SideRow, State, PAGE};
use crate::sync_handlers;
use crate::update::{
    dispatch, load_more, open_diff, quiet, show_file_of_diff, step, Outcome, PAGE_ROWS,
};
use crate::view::{COMMITS_ID, CONFLICTS_ID, DETAIL_ID, DIFF_ID, HISTORY_DIFF_ID, SIDEBAR_ID};
use crate::wip;

/// How many lines an arrow scrolls a diff, and how many PageUp and PageDown do.
const SCROLL_LINES: f32 = 3.0;
const SCROLL_PAGE_LINES: f32 = 20.0;

/// The areas and bars in the order of Tab.
pub fn tab_stops(state: &State) -> Vec<TabStop<Area, Split>> {
    let bar = |split: Split| TabStop::Bar(split, split.axis(), split.side());
    let mut stops = vec![
        TabStop::Area(Area::Sidebar),
        bar(Split::Sidebar),
        TabStop::Area(Area::Commits),
        bar(Split::Detail),
    ];
    let changes_shown = right_pane_of(state) == RightPane::Changes;
    let Some(local) = state.actions.local.as_ref().filter(|_| changes_shown) else {
        stops.push(TabStop::Area(Area::Files));
        return stops;
    };
    let wip = |focus: WipFocus| TabStop::Area(Area::Wip(focus));
    stops.push(wip(WipFocus::Unstaged));
    if local.folded.is_empty() {
        stops.push(bar(Split::Unstaged));
    }
    stops.push(wip(WipFocus::Staged));
    stops.push(bar(Split::CommitBox));
    stops.extend(
        [
            WipFocus::Title,
            WipFocus::Body,
            WipFocus::Amend,
            WipFocus::PushAfter,
            WipFocus::Commit,
        ]
        .map(wip),
    );
    stops
}

/// What is on top answers first: a dialog, the menu of a row, a picker, the Pull/Push menu, the
/// filter field, a bar; then the area.
pub fn key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if state.actions.dialog_open() {
        return dialog_key(state, key, ctx);
    }
    if state.commits.mode() == KeyMode::Menu {
        return commits(state, PageMessage::Key(key), ctx);
    }
    if state.picker.is_some() {
        match key {
            PageKey::Move(step) => picker::move_cursor(state, step),
            PageKey::Escape => return quiet(picker::close(state)),
            _ => {}
        }
        return quiet(Task::none());
    }
    if state.actions.sync_menu.is_some() {
        match key {
            PageKey::Move(step) => return sync_handlers::step_menu(state, step),
            PageKey::Enter | PageKey::Space => return sync_handlers::run_cursor(state),
            PageKey::Escape => sync_handlers::close_menu(state),
            _ => {}
        }
        return quiet(Task::none());
    }
    let mut shut = Task::none();
    if state.commits.mode() == KeyMode::Field {
        // The arrows go to what is shown, not to a list nobody sees.
        let leaves_field = matches!(key, PageKey::NextStop { .. })
            || matches!(key, PageKey::Move(_)) && state.list_is_hidden();
        if !leaves_field {
            return commits(state, PageMessage::Key(key), ctx);
        }
        shut = state.commits.shut().map(Message::Commits);
    }
    if key == PageKey::Find {
        state.focus.go_to(Area::Commits);
        return commits(state, PageMessage::Key(key), ctx);
    }
    let stops = tab_stops(state);
    match state.focus.key(key, &stops) {
        BarKey::Done if matches!(key, PageKey::NextStop { .. }) => {
            let arrived = match state.focus.area(&stops) {
                Area::Wip(focus) if state.focus.bar(&stops).is_none() => wip::go_to(state, focus),
                _ => release_focus(),
            };
            quiet(shut.chain(arrived))
        }
        BarKey::Done => quiet(Task::none()),
        BarKey::Split(split) => navigate::handle(state, Message::Split(split), ctx),
        BarKey::NotMine => {
            let (task, action) = area_key(state, key, ctx);
            (shut.chain(task), action)
        }
    }
}

fn dialog_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if let Some(Dialog::Credential(ask)) = &state.actions.dialog {
        // The field of a login sends its own Enter with the id of its question; one from here
        // would also hit the question after it.
        return match key {
            PageKey::Escape => handlers::act(state, Message::CloseDialog, ctx),
            PageKey::Enter if ask.kind == ncrs_git::askpass::PromptKind::Confirm => {
                sync_handlers::credential_enter(state)
            }
            _ => quiet(Task::none()),
        };
    }
    if let Some(buttons) = state.actions.dialog.as_mut().and_then(Dialog::buttons_mut) {
        return match buttons.key(key) {
            Answer::Yes => handlers::act(state, Message::ConfirmDialog, ctx),
            Answer::No => handlers::act(state, Message::CloseDialog, ctx),
            Answer::Open => quiet(Task::none()),
        };
    }
    if matches!(state.actions.dialog, Some(Dialog::Cleanup(_))) {
        return cleanup::key(state, key, ctx);
    }
    match key {
        PageKey::Escape => handlers::act(state, Message::CloseDialog, ctx),
        // The text field sends Enter as well; the second one finds nothing to do.
        PageKey::Enter => match &state.actions.dialog {
            Some(Dialog::Tag(_)) => commit_menu::handle(state, Message::CreateTag, ctx),
            Some(_) => handlers::act(state, Message::ConfirmDialog, ctx),
            None => handlers::act(state, Message::CreateBranch, ctx),
        },
        _ => quiet(Task::none()),
    }
}

fn area_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if key == PageKey::Escape {
        return escape(state);
    }
    // A conflict in the middle hides the commits: their keys choose the conflict.
    let area = match state.focus.area(&tab_stops(state)) {
        Area::Commits
            if middle(state) == Middle::Conflict && !matches!(key, PageKey::Side { .. }) =>
        {
            Area::Files
        }
        area => area,
    };
    match area {
        Area::Sidebar => {
            let on_row = || {
                let stops = state.sidebar_stops();
                let cursor = state.sidebar.list().cursor(&stops);
                cursor.is_some_and(|stop| stop.is_row())
            };
            if matches!(key, PageKey::Side { right: true, .. }) && on_row() {
                state.focus.go_to(Area::Commits);
                return quiet(Task::none());
            }
            sidebar(state, PageMessage::Key(key), ctx)
        }
        Area::Commits => match key {
            PageKey::Side { right: false, .. } => {
                state.focus.go_to(Area::Sidebar);
                quiet(Task::none())
            }
            PageKey::Side { right: true, .. } => to_the_right(state),
            _ if state.list_is_covered() => covered(state, key, ctx),
            PageKey::Space => commit_menu::handle(state, Message::MarkCommit, ctx),
            _ => commits(state, PageMessage::Key(key), ctx),
        },
        Area::Files => match (right_pane_of(state), key) {
            (_, PageKey::Side { right: false, .. }) => {
                state.focus.go_to(Area::Commits);
                quiet(Task::none())
            }
            (RightPane::History, PageKey::Move(step)) => quiet(scroll_by(HISTORY_DIFF_ID, step)),
            (RightPane::Merge, PageKey::Move(moved)) => select_conflict(state, moved, ctx),
            (RightPane::Merge, PageKey::Menu) => quiet(menu_of_file(state, CONFLICTS_ID, ctx)),
            (RightPane::History | RightPane::Merge, _) => quiet(Task::none()),
            _ => files(state, PageMessage::Key(key), ctx),
        },
        Area::Wip(focus) => match key {
            PageKey::Move(step) if in_a_list(focus) => quiet(wip::move_selection(state, step)),
            PageKey::Space => wip::toggle_stage_selected(state),
            PageKey::Enter => wip::enter(state),
            PageKey::Side { right: false, .. } => {
                state.focus.go_to(Area::Commits);
                quiet(Task::none())
            }
            PageKey::Menu if in_a_list(focus) => {
                let chosen = state.actions.local.as_ref().and_then(wip::selected);
                let Some(side) = chosen.map(|(side, ..)| side) else {
                    return quiet(Task::none());
                };
                quiet(menu_of_file(state, wip::list_id_of(side), ctx))
            }
            _ => quiet(Task::none()),
        },
    }
}

const fn in_a_list(focus: WipFocus) -> bool {
    matches!(focus, WipFocus::Unstaged | WipFocus::Staged)
}

fn menu_of_file(state: &mut State, list_id: &'static str, ctx: &Ctx) -> Task<Message> {
    match file_views::menu_of_current(state) {
        Some(target) => menu::show_menu(state, list_id, target, ctx),
        None => Task::none(),
    }
}

fn to_the_right(state: &mut State) -> Outcome {
    if state.changes_shown() {
        wip::enter_pane(state);
    } else {
        state.focus.go_to(Area::Files);
    }
    quiet(Task::none())
}

/// The keys of what lies over the commit list: a blame, a history or a diff.
fn covered(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let list = file_views::has_keys(state);
    quiet(match key {
        PageKey::Move(step) if list => file_views::key(state, step),
        PageKey::Enter if list => file_views::enter(state),
        PageKey::Move(step) if state.blame.is_none() => scroll_by(DIFF_ID, step),
        PageKey::Menu if !list => {
            let (_, _) = to_the_right(state);
            return area_key(state, key, ctx);
        }
        _ => Task::none(),
    })
}

fn scroll_by(list_id: &'static str, step: Step) -> Task<Message> {
    let lines = match step {
        Step::First => return scroll_page_to_edge(list_id, false),
        Step::Last => return scroll_page_to_edge(list_id, true),
        Step::Up => -SCROLL_LINES,
        Step::Down => SCROLL_LINES,
        Step::PageUp => -SCROLL_PAGE_LINES,
        Step::PageDown => SCROLL_PAGE_LINES,
    };
    scroll_page_by(list_id, lines * size::ROW)
}

fn select_conflict(state: &mut State, moved: Step, ctx: &Ctx) -> Outcome {
    let Some(merge) = &state.actions.merge else {
        return quiet(Task::none());
    };
    let next = step(merge.selected, moved.rows(PAGE_ROWS), merge.conflicts.len());
    let (read, action) = handlers::act(state, Message::SelectConflict(next), ctx);
    let shown = row_into_view(CONFLICTS_ID, FOCUSED_ROW_ID);
    (Task::batch([read, shown]), action)
}

/// One layer for each press: what lies over the list, the area at the right, the range or the
/// marks, the text of the filter, and last the tab.
fn escape(state: &mut State) -> Outcome {
    let mut task = Task::none();
    let closed = if file_views::escape_step(state) {
        true
    } else if let Some(left) = wip::escape_step(state) {
        task = left;
        true
    } else if state.diff.take().is_some() {
        state.loads.diff.cancel();
        true
    } else if state.has_keys(Area::Files) {
        state.focus.go_to(Area::Commits);
        true
    } else {
        range_select::escape_step(state)
    };
    if state.commits.leaves(closed) {
        state.close();
        return (Task::none(), Some(Action::Close));
    }
    if closed {
        return quiet(task);
    }
    state.limit = PAGE;
    quiet(load::log(state))
}

/// What the commit list, its filter field and the menu of a row ask for.
pub fn commits(state: &mut State, message: PageMessage<CommitRow>, ctx: &Ctx) -> Outcome {
    let list_key = match &message {
        PageMessage::Key(key) if state.commits.mode() != KeyMode::Menu => Some(*key),
        _ => None,
    };
    let is_press = matches!(message, PageMessage::Pressed(_));
    let is_typed = matches!(message, PageMessage::Typed(_));
    let extends = matches!(list_key, Some(PageKey::Extend(_))) || is_press && ctx.modifiers.shift();
    if extends {
        if state.commit_anchor.is_none() {
            state.commit_anchor = state.row_at(state.commit_place());
        }
    } else if is_press || is_typed || matches!(list_key, Some(PageKey::Move(_))) {
        state.commit_anchor = None;
    }
    if let PageMessage::MenuAt(row) = &message {
        let place = state.place_of(row);
        range_select::keep_if_inside(state, place);
    }
    if message.goes_to_the_filter() || message.goes_to_the_list() {
        state.focus.go_to(Area::Commits);
    }
    state.refresh_commit_stops();
    let place_before = state.commit_place();
    let (heard, asked) = state.commits.update(message, &state.commit_stops);
    let mut task = heard.map(Message::Commits);
    if is_typed {
        state.limit = PAGE;
        task = Task::batch([task, load::log(state)]);
    }
    let goes_down = match list_key {
        Some(PageKey::Move(step) | PageKey::Extend(step)) => step.rows(1) > 0,
        _ => false,
    };
    // A held arrow on the last row must not restart the read it is waiting for.
    let has_moved = state.commit_place() != place_before;
    if goes_down && has_moved && state.commit_place() + 1 >= state.row_count() {
        task = Task::batch([task, load_more(state)]);
    }
    let (answer, action) = match asked {
        Asked::Open(_) => to_the_right(state),
        Asked::MenuFor(CommitRow::Commit(sha)) => quiet(menu::show_menu(
            state,
            COMMITS_ID,
            MenuTarget::Commit(sha),
            ctx,
        )),
        // The menu of every list is this page's: what it asks for can be about any of them.
        Asked::Send(chosen) => dispatch(state, chosen, ctx),
        Asked::Nothing
        | Asked::MarkGroup(_)
        | Asked::MenuFor(CommitRow::Working)
        | Asked::Escape => quiet(Task::none()),
    };
    (Task::batch([task, answer]), action)
}

pub fn sidebar(state: &mut State, message: PageMessage<SideRow>, ctx: &Ctx) -> Outcome {
    if message.goes_to_the_list() {
        state.focus.go_to(Area::Sidebar);
    }
    let remotes = SideRow::Section(Section::Remotes);
    let (folded, remotes_open) = (state.folded_keys(), state.is_head_open(&remotes));
    let stops = state.sidebar_stops();
    let (heard, asked) = state.sidebar.update(message, &stops);
    let task = heard.map(Message::Sidebar);
    state.remotes_chosen |= state.is_head_open(&remotes) != remotes_open;
    let now = state.folded_keys();
    if now != folded {
        let root = state.root.clone();
        let changed = root.map(|folder| Action::FoldsChanged {
            root: folder,
            folded: now,
        });
        return (task, changed);
    }
    let (answer, action) = match asked {
        Asked::Open(SideRow::Worktree(path)) => (Task::none(), Some(Action::OpenWorktreeTab(path))),
        Asked::Open(SideRow::Stash(sha)) => {
            state.close_layers();
            quiet(load::stash_files(state, sha))
        }
        Asked::MarkGroup(SideRow::Section(Section::Local)) => {
            let rows = crate::branch_marks::all_stops(state);
            state.sidebar.list_mut().toggle_rows(&rows);
            quiet(Task::none())
        }
        Asked::MenuFor(row) => quiet(match menu::target_of(&row) {
            Some(target) => menu::show_menu(state, SIDEBAR_ID, target, ctx),
            None => Task::none(),
        }),
        Asked::Nothing | Asked::Open(_) | Asked::MarkGroup(_) | Asked::Send(_) | Asked::Escape => {
            quiet(Task::none())
        }
    };
    (Task::batch([task, answer]), action)
}

pub fn files(state: &mut State, message: PageMessage<String>, ctx: &Ctx) -> Outcome {
    if message.goes_to_the_list() {
        state.focus.go_to(Area::Files);
    }
    let moves = matches!(message, PageMessage::Key(PageKey::Move(_)));
    let stops = state.file_stops();
    let (task, asked) = state.files.update(message, &stops);
    let answer = match asked {
        Asked::Open(path) => open_file(state, &path),
        // The clicked file, not the one a diff or a blame shows.
        Asked::MenuFor(path) => {
            let shown = state.diff.as_ref().map(|diff| &diff.subject);
            let subject = shown.or_else(|| state.detail.as_ref().map(|detail| &detail.subject));
            let at = subject.and_then(file_views::commit_of);
            menu::show_menu(state, DETAIL_ID, MenuTarget::File { path, at }, ctx)
        }
        // The diff follows the cursor of the list.
        _ if moves && state.diff.is_some() => show_file_of_diff(state, state.file_place()),
        _ => Task::none(),
    };
    quiet(Task::batch([task.map(Message::Files), answer]))
}

/// The diff of a file of the list; the diff that lists its files itself goes to that file.
fn open_file(state: &mut State, path: &str) -> Task<Message> {
    let Some(place) = state.place_of_file(path) else {
        return Task::none();
    };
    file_views::close_blame(state);
    if state.diff_has_own_list() {
        show_file_of_diff(state, place)
    } else {
        open_diff(state, place)
    }
}
