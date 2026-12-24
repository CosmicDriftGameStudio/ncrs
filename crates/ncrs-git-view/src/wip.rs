//! The pane of the local changes: the keys that move through it, stage a file,
//! commit and push, and the ignore question.

use iced::widget::operation;
use iced::Task;
use ncrs_git::ChangedFile;
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::page::keys::Step;
use ncrs_ui_kit::page_scroll::scroll_to_child;
use ncrs_ui_kit::row_scroll::{row_into_view, FOCUSED_ROW_ID};

use crate::actions::{ChangeSide, Dialog, IgnoreChoice, LocalChanges, Question, WipFocus};
use crate::diff_layout::hunk_id;
use crate::file_views;
use crate::handlers::{ask, commit, start};
use crate::job::Job;
use crate::load;
use crate::message::Message;
use crate::page_keys::tab_stops;
use crate::state::{Area, CommitRow, State};
use crate::update::{quiet, Outcome};
use crate::view::{BODY_ID, HUNKS_ID, STAGED_ID, TITLE_ID, UNSTAGED_ID};

/// How many rows PageUp and PageDown go: the lists are short and do not say how high they are.
const PAGE_ROWS: isize = 10;

pub fn selected(local: &LocalChanges) -> Option<(ChangeSide, usize, &ChangedFile)> {
    let (side, index) = local.selected?;
    let files = match side {
        ChangeSide::Unstaged => &local.unstaged,
        ChangeSide::Staged => &local.staged,
    };
    files.get(index).map(|file| (side, index, file))
}

pub fn selected_path(local: &LocalChanges) -> Option<&str> {
    selected(local).map(|(_, _, file)| file.path.as_str())
}

pub fn focus_of(side: ChangeSide) -> WipFocus {
    match side {
        ChangeSide::Unstaged => WipFocus::Unstaged,
        ChangeSide::Staged => WipFocus::Staged,
    }
}

/// The scrollable of the files of one side.
pub fn list_id_of(side: ChangeSide) -> &'static str {
    match side {
        ChangeSide::Unstaged => UNSTAGED_ID,
        ChangeSide::Staged => STAGED_ID,
    }
}

fn focus_task(focus: WipFocus) -> Task<Message> {
    match focus {
        WipFocus::Title => operation::focus(TITLE_ID),
        WipFocus::Body => operation::focus(BODY_ID),
        _ => release_focus(),
    }
}

/// The stop of the file list the chosen file is on.
fn file_focus(local: &LocalChanges) -> WipFocus {
    local
        .selected
        .map_or(WipFocus::Unstaged, |(side, _)| focus_of(side))
}

/// Enter or the arrow into the pane: the keys act on the files.
pub fn enter_pane(state: &mut State) {
    if let Some(local) = state.actions.local.as_ref() {
        state.focus.go_to(Area::Wip(file_focus(local)));
    }
}

/// ⌘L: the commit title, from wherever the user is.
pub fn focus_title(state: &mut State) -> Task<Message> {
    // The conflicts of a merge are where the title would be.
    let has_title = state.actions.local.is_some() && state.actions.merge.is_none();
    if !has_title || !state.has_working_row() {
        return Task::none();
    }
    state.close_layers();
    state.commits.list_mut().move_to(CommitRow::Working);
    state.focus.go_to(Area::Wip(WipFocus::Title));
    let shut = state.commits.shut().map(Message::Commits);
    shut.chain(focus_task(WipFocus::Title))
}

pub fn focused(state: &mut State, focus: WipFocus) -> Task<Message> {
    if state.actions.local.is_none() {
        return Task::none();
    }
    state.focus.go_to(Area::Wip(focus));
    focus_task(focus)
}

/// n and p (and the arrows of the toolbar) through the changes of the open diff.
pub fn step_hunk(state: &mut State, forward: bool) -> Task<Message> {
    let Some(local) = state.actions.local.as_mut() else {
        return Task::none();
    };
    let Some(diff) = local.diff.as_ref().filter(|_| local.diff_open) else {
        return Task::none();
    };
    let last = diff.hunks.len().saturating_sub(1);
    local.hunk = if forward {
        (local.hunk + 1).min(last)
    } else {
        local.hunk.saturating_sub(1)
    };
    scroll_to_child(HUNKS_ID, hunk_id(HUNKS_ID, local.hunk))
}

/// The arrows through the unstaged files, then the staged ones. A folded list is passed by.
pub fn move_selection(state: &mut State, step: Step) -> Task<Message> {
    let Some(local) = state.actions.local.as_mut() else {
        return Task::none();
    };
    let of_side = |side: ChangeSide, count: usize| {
        let shown = if local.folded.contains(&side) {
            0
        } else {
            count
        };
        (0..shown).map(move |index| (side, index))
    };
    let all: Vec<(ChangeSide, usize)> = of_side(ChangeSide::Unstaged, local.unstaged.len())
        .chain(of_side(ChangeSide::Staged, local.staged.len()))
        .collect();
    let last = all.len().saturating_sub(1);
    let at = local
        .selected
        .and_then(|chosen| all.iter().position(|place| *place == chosen));
    let next = match at {
        Some(at) => at.saturating_add_signed(step.rows(PAGE_ROWS)).min(last),
        // The chosen file is in a list that is shut.
        None if step == Step::Last => last,
        None => 0,
    };
    let Some(&(side, index)) = all.get(next) else {
        return Task::none();
    };
    choose(local, side, index);
    state.focus.go_to(Area::Wip(focus_of(side)));
    read_chosen(state, side)
}

/// Reads the diff of the file that was chosen and shows its row.
fn read_chosen(state: &mut State, side: ChangeSide) -> Task<Message> {
    Task::batch([
        load::actions(state),
        row_into_view(list_id_of(side), FOCUSED_ROW_ID),
    ])
}

fn choose(local: &mut LocalChanges, side: ChangeSide, index: usize) {
    local.selected = Some((side, index));
    local.diff = None;
    local.preview = None;
}

/// A right click chooses the file like the arrows do, and answers with its path.
pub fn choose_for_menu(
    state: &mut State,
    side: ChangeSide,
    index: usize,
) -> Option<(String, Task<Message>)> {
    let local = state.actions.local.as_mut()?;
    let files = match side {
        ChangeSide::Unstaged => &local.unstaged,
        ChangeSide::Staged => &local.staged,
    };
    let path = files.get(index)?.path.clone();
    state.focus.go_to(Area::Wip(focus_of(side)));
    if local.selected == Some((side, index)) {
        return Some((path, Task::none()));
    }
    choose(local, side, index);
    Some((path, load::actions(state)))
}

/// Tab came to `focus`; a file list takes the first file when the
/// chosen one is on the other side.
pub fn go_to(state: &mut State, focus: WipFocus) -> Task<Message> {
    let Some(local) = state.actions.local.as_mut() else {
        return Task::none();
    };
    let wanted = match focus {
        WipFocus::Unstaged => Some((ChangeSide::Unstaged, !local.unstaged.is_empty())),
        WipFocus::Staged => Some((ChangeSide::Staged, !local.staged.is_empty())),
        _ => None,
    };
    let reselect = wanted
        .filter(|(side, has_files)| {
            *has_files && local.selected.map(|(chosen, _)| chosen) != Some(*side)
        })
        .map(|(side, _)| side);
    if let Some(side) = reselect {
        choose(local, side, 0);
        return Task::batch([focus_task(focus), read_chosen(state, side)]);
    }
    focus_task(focus)
}

/// Enter in the pane: the diff of the chosen file, or the press of the stop.
pub fn enter(state: &mut State) -> Outcome {
    let Area::Wip(focus) = state.focus.area(&tab_stops(state)) else {
        return quiet(Task::none());
    };
    match focus {
        WipFocus::Unstaged | WipFocus::Staged => {
            if let Some(local) = state.actions.local.as_mut() {
                local.diff_open = local.selected.is_some();
            }
            quiet(Task::none())
        }
        WipFocus::Amend | WipFocus::PushAfter | WipFocus::Commit => press_stop(state, focus),
        WipFocus::Title | WipFocus::Body => quiet(Task::none()),
    }
}

/// Space: stages or unstages the chosen file, or presses the stop Tab is on.
pub fn toggle_stage_selected(state: &mut State) -> Outcome {
    let Area::Wip(focus) = state.focus.area(&tab_stops(state)) else {
        return quiet(Task::none());
    };
    match focus {
        WipFocus::Unstaged | WipFocus::Staged => {
            let chosen = state.actions.local.as_ref().and_then(selected);
            let job = chosen.map(|(side, _, file)| match side {
                ChangeSide::Unstaged => Job::Stage(vec![file.path.clone()]),
                ChangeSide::Staged => Job::Unstage(vec![file.path.clone()]),
            });
            match job {
                Some(toggle) => start(state, toggle),
                None => quiet(Task::none()),
            }
        }
        WipFocus::Amend | WipFocus::PushAfter | WipFocus::Commit => press_stop(state, focus),
        WipFocus::Title | WipFocus::Body => quiet(Task::none()),
    }
}

fn press_stop(state: &mut State, focus: WipFocus) -> Outcome {
    match focus {
        WipFocus::Amend => toggle_amend(state),
        WipFocus::PushAfter => toggle_push_after(state),
        WipFocus::Commit => return commit(state, false),
        WipFocus::Unstaged | WipFocus::Staged | WipFocus::Title | WipFocus::Body => {}
    }
    quiet(Task::none())
}

pub fn toggle_amend(state: &mut State) {
    if let Some(local) = state.actions.local.as_mut() {
        local.amend = !local.amend;
    }
}

pub fn toggle_push_after(state: &mut State) {
    if let Some(local) = state.actions.local.as_mut() {
        local.push_after = !local.push_after;
    }
}

/// Esc, one step at a time: the field, the diff, the pane. `None`: nothing of
/// the pane is in the way, the tab goes on.
pub fn escape_step(state: &mut State) -> Option<Task<Message>> {
    if !state.changes_shown() {
        return None;
    }
    let Area::Wip(focus) = state.focus.area(&tab_stops(state)) else {
        return close_diff(state).then(Task::none);
    };
    if focus.is_field() {
        enter_pane(state);
        return Some(release_focus());
    }
    if !close_diff(state) {
        state.focus.go_to(Area::Commits);
    }
    Some(Task::none())
}

/// Whether the diff of the chosen file was open.
fn close_diff(state: &mut State) -> bool {
    let local = state.actions.local.as_mut();
    local.is_some_and(|local| std::mem::take(&mut local.diff_open))
}

fn ignore_question(file: &ChangedFile) -> Option<Question> {
    if !file.untracked {
        return None;
    }
    let (folder, name) = match file.path.rsplit_once('/') {
        Some((folder, name)) => (Some(folder.to_owned()), name),
        None => (None, file.path.as_str()),
    };
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .filter(|extension| !extension.is_empty() && !name.starts_with('.'))
        .map(str::to_owned);
    Some(Question::Ignore {
        path: file.path.clone(),
        folder,
        extension,
        chosen: IgnoreChoice::File,
    })
}

/// "Ignore…" on a file that git does not know yet; a tracked file is not
/// offered, `git rm --cached` is a decision of its own.
pub fn ignore_file(state: &mut State, path: &str) -> Outcome {
    let question = state
        .actions
        .local
        .as_ref()
        .and_then(|local| local.unstaged.iter().find(|file| file.path == path))
        .and_then(ignore_question);
    ask(state, question)
}

pub fn ignore_selected(state: &mut State) -> Outcome {
    let question = state
        .actions
        .local
        .as_ref()
        .and_then(selected)
        .filter(|(side, _, _)| *side == ChangeSide::Unstaged)
        .and_then(|(_, _, file)| ignore_question(file));
    ask(state, question)
}

pub fn choose_ignore(state: &mut State, choice: IgnoreChoice) {
    if let Some(Dialog::Ask(
        Question::Ignore {
            folder,
            extension,
            chosen,
            ..
        },
        _,
    )) = state.actions.dialog.as_mut()
    {
        let offered = match choice {
            IgnoreChoice::File => true,
            IgnoreChoice::Folder => folder.is_some(),
            IgnoreChoice::Extension => extension.is_some(),
        };
        if offered {
            *chosen = choice;
        }
    }
}

/// F4: the file of the diff, the history or the blame, else the chosen local change.
pub fn open_selected_in_editor(state: &State) -> Outcome {
    let shown = match (&state.blame, &state.diff, &state.history) {
        // At an old commit the file may have had another name.
        (None, None, Some(history)) => Some(history.path.clone()),
        _ => file_views::current_file(state).map(|(path, _)| path),
    };
    let chosen = || {
        let local = state.actions.local.as_ref()?;
        selected_path(local).map(str::to_owned)
    };
    let file = shown.or_else(chosen);
    (
        Task::none(),
        file.and_then(|path| file_views::editor_of(state, &path)),
    )
}
