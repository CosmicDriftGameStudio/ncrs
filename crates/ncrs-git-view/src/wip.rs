//! The pane of the local changes: the keys that move through it, stage a file,
//! commit and push, and the ignore question.

use iced::widget::operation;
use iced::Task;
use ncrs_git::ChangedFile;
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::page_scroll::scroll_to_child;

use crate::actions::{ChangeSide, Dialog, IgnoreChoice, LocalChanges, Question, WipFocus};
use crate::diff_layout::hunk_id;
use crate::file_views;
use crate::handlers::{ask, commit, start};
use crate::job::Job;
use crate::load;
use crate::message::Message;
use crate::state::{Area, State};
use crate::update::{ensure_detail, quiet, Outcome};
use crate::view::{chosen_file_in_page, chosen_file_into_view, BODY_ID, HUNKS_ID, TITLE_ID};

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
    state.area = Area::Detail;
    if let Some(local) = state.actions.local.as_mut() {
        local.focus = file_focus(local);
    }
}

/// ⌘L: the commit title, from wherever the user is.
pub fn focus_title(state: &mut State) -> Task<Message> {
    if state.actions.local.is_none() || !state.has_working_row() {
        return Task::none();
    }
    state.close_layers();
    state.commit_cursor = 0;
    state.area = Area::Detail;
    if let Some(local) = state.actions.local.as_mut() {
        local.focus = WipFocus::Title;
    }
    Task::batch([ensure_detail(state), focus_task(WipFocus::Title)])
}

pub fn typed_in(state: &mut State, focus: WipFocus) {
    if let Some(local) = state.actions.local.as_mut() {
        local.focus = focus;
    }
}

pub fn focused(state: &mut State, focus: WipFocus) -> Task<Message> {
    if state.actions.local.is_none() {
        return Task::none();
    }
    state.area = Area::Detail;
    typed_in(state, focus);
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

/// ↑ and ↓ through the unstaged files, then the staged ones.
pub fn move_selection(state: &mut State, delta: isize) -> Task<Message> {
    let Some(local) = state.actions.local.as_mut() else {
        return Task::none();
    };
    if !matches!(local.focus, WipFocus::Unstaged | WipFocus::Staged) {
        return Task::none();
    }
    let all: Vec<(ChangeSide, usize)> = (0..local.unstaged.len())
        .map(|index| (ChangeSide::Unstaged, index))
        .chain((0..local.staged.len()).map(|index| (ChangeSide::Staged, index)))
        .collect();
    if all.is_empty() {
        return Task::none();
    }
    let at = local
        .selected
        .and_then(|chosen| all.iter().position(|place| *place == chosen))
        .unwrap_or_default();
    let next = at
        .saturating_add_signed(delta)
        .min(all.len().saturating_sub(1));
    let Some(&(side, index)) = all.get(next) else {
        return Task::none();
    };
    choose(local, side, index);
    Task::batch([load::actions(state), chosen_file_into_view(side)])
}

fn choose(local: &mut LocalChanges, side: ChangeSide, index: usize) {
    local.selected = Some((side, index));
    local.diff = None;
    local.preview = None;
    local.focus = focus_of(side);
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
    if local.selected == Some((side, index)) {
        return Some((path, Task::none()));
    }
    choose(local, side, index);
    Some((path, load::actions(state)))
}

/// Measures the row the open menu of a local change hangs at, scrolled into view.
pub fn measure_menu_row(state: &State) -> Task<Message> {
    let local = state.actions.local.as_ref();
    match local.and_then(|found| found.selected) {
        Some((side, _)) if state.changes_shown() && file_views::menu_is_open(state) => {
            chosen_file_into_view(side).chain(chosen_file_in_page(side))
        }
        _ => Task::none(),
    }
}

/// Tab and Shift+Tab: through the stops of the pane, then on to the next area.
/// The bars of the pane sit in the ring: below the unstaged list (while both
/// lists are open) and above the commit box.
pub fn tab(state: &mut State, forward: bool) -> Task<Message> {
    if state.changes_shown() && matches!(state.area, Area::UnstagedSplit | Area::CommitBoxSplit) {
        let target = match (state.area, forward) {
            (Area::UnstagedSplit, true) => WipFocus::Staged,
            (Area::UnstagedSplit, false) => WipFocus::Unstaged,
            (_, true) => WipFocus::Title,
            (_, false) => WipFocus::Staged,
        };
        state.area = Area::Detail;
        return go_to(state, target);
    }
    if !(state.area == Area::Detail && state.changes_shown()) {
        state.area = if forward {
            state.area.next()
        } else {
            state.area.previous()
        };
        if state.area == Area::Detail {
            enter_pane(state);
        }
        return Task::none();
    }
    let Some(local) = state.actions.local.as_mut() else {
        return Task::none();
    };
    let at_the_end = if forward {
        local.focus == WipFocus::Commit
    } else {
        local.focus == WipFocus::Unstaged
    };
    if at_the_end {
        state.area = if forward {
            state.area.next()
        } else {
            state.area.previous()
        };
        return release_focus();
    }
    let lists_open = !local.folded.contains(&ChangeSide::Unstaged)
        && !local.folded.contains(&ChangeSide::Staged);
    let next_bar = match (local.focus, forward) {
        (WipFocus::Unstaged, true) | (WipFocus::Staged, false) if lists_open => {
            Some(Area::UnstagedSplit)
        }
        (WipFocus::Staged, true) | (WipFocus::Title, false) => Some(Area::CommitBoxSplit),
        _ => None,
    };
    if let Some(bar) = next_bar {
        state.area = bar;
        return release_focus();
    }
    let focus = if forward {
        local.focus.next()
    } else {
        local.focus.previous()
    };
    go_to(state, focus)
}

/// Puts the Tab ring on `focus`; a file list takes the first file when the
/// chosen one is on the other side.
fn go_to(state: &mut State, focus: WipFocus) -> Task<Message> {
    let Some(local) = state.actions.local.as_mut() else {
        return Task::none();
    };
    local.focus = focus;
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
        local.selected = Some((side, 0));
        local.diff = None;
        local.preview = None;
        return Task::batch([
            focus_task(focus),
            load::actions(state),
            chosen_file_into_view(side),
        ]);
    }
    focus_task(focus)
}

/// Enter in the pane: the diff of the chosen file, or the press of the stop.
pub fn enter(state: &mut State) -> Outcome {
    let focus = match state.actions.local.as_ref() {
        Some(local) => local.focus,
        None => return quiet(Task::none()),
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
    let Some(local) = state.actions.local.as_ref() else {
        return quiet(Task::none());
    };
    let focus = local.focus;
    match focus {
        WipFocus::Unstaged | WipFocus::Staged => {
            let job = selected(local).map(|(side, _, file)| match side {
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
    if matches!(state.area, Area::UnstagedSplit | Area::CommitBoxSplit) {
        state.area = Area::Detail;
        return Some(Task::none());
    }
    let local = state.actions.local.as_mut()?;
    if local.focus.is_field() {
        local.focus = file_focus(local);
        return Some(release_focus());
    }
    if local.diff_open {
        local.diff_open = false;
        return Some(Task::none());
    }
    if state.area == Area::Detail {
        state.area = Area::Commits;
        return Some(Task::none());
    }
    None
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
