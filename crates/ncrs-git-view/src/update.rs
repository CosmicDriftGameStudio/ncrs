//! `update` of the Git tab: reads, the diff, and what follows from a move of a cursor.

use std::path::PathBuf;

use iced::widget::operation;
use iced::widget::scrollable::AbsoluteOffset;
use iced::Task;
use ncrs_git::{ChangedFile, CommitDetail, DiffTarget, Log, RefsOverview};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::page::keys::{KeyMode, Step};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page_scroll::scroll_to_child;

use crate::action::Action;
use crate::actions::{Dialog, MenuTarget};
use crate::columns;
use crate::commit_menu;
use crate::ctx::Ctx;
use crate::diff_layout::hunk_id;
use crate::file_views;
use crate::handlers;
use crate::image_preview::LoadedDiff;
use crate::load;
use crate::menu;
use crate::message::Message;
use crate::navigate;
use crate::page_keys::{self, tab_stops};
use crate::panes::Layout;
use crate::range_select;
use crate::state::{
    remotes_were_chosen, Area, CommitRow, Detail, DiffState, Section, SideRow, State, Subject, PAGE,
};
use crate::sync_handlers;
use crate::view::{CONFLICTS_ID, DETAIL_ID, DIFF_ID};
use crate::wip;

pub type Outcome = (Task<Message>, Option<Action>);

pub fn quiet(task: Task<Message>) -> Outcome {
    (task, None)
}

/// Shows the tab for the repository at `root` and reads it. The same
/// repository again only reads it anew. A repository that is opened takes the
/// folded groups the app remembers for it.
pub fn open(state: &mut State, root: PathBuf, name: String, ctx: &Ctx) -> Task<Message> {
    if state.root.as_ref() != Some(&root) {
        state.close();
        state.root = Some(root);
        state.name = name;
        state.limit = PAGE;
        for head in ctx
            .folded
            .iter()
            .filter_map(|key| SideRow::from_fold_key(key))
        {
            state.set_head_open(head, false);
        }
        state.remotes_chosen = remotes_were_chosen(&ctx.folded);
        let remotes = SideRow::Section(Section::Remotes);
        let is_folded = |key: String| ctx.folded.contains(&key);
        if state.remotes_chosen && !remotes.fold_key().is_some_and(is_folded) {
            state.set_head_open(remotes, true);
        }
    }
    state.problem = None;
    load::everything(state)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    let left_field = if crate::panes::takes_the_keys_back(&message) {
        state.focus.leave_bar();
        leave_filter(state, &message)
    } else {
        Task::none()
    };
    let asks_for_detail = matches!(
        message,
        Message::LogLoaded(..)
            | Message::RefsLoaded(..)
            | Message::ActionsLoaded(..)
            | Message::Commits(PageMessage::Pressed(_))
    );
    let middle = file_views::middle(state);
    let subject = subject_of(state);
    let (focus, area) = (state.focus, state.focus.area(&tab_stops(state)));
    let (mut task, action) = dispatch(state, message, ctx);
    settle(state);
    if state.focus == focus {
        // The right side shows either files or the changes; when it turned into the other one,
        // the keys stay there.
        match area {
            Area::Files if state.changes_shown() => wip::enter_pane(state),
            Area::Wip(_) if !state.changes_shown() => state.focus.go_to(Area::Files),
            _ => {}
        }
    }
    // A read that failed is not started again by every message.
    if asks_for_detail || subject_of(state) != subject {
        task = Task::batch([task, ensure_detail(state)]);
    }
    if file_views::middle(state) != middle {
        task = Task::batch([file_views::scroll_into_place(state), task]);
    }
    (left_field.chain(task), action)
}

/// A press beside the filter field takes the keys from it, or the arrows would go on moving the
/// commits.
fn leave_filter(state: &mut State, message: &Message) -> Task<Message> {
    if state.commits.mode() != KeyMode::Field || matches!(message, Message::Commits(_)) {
        return Task::none();
    }
    let released = state.commits.shut().map(Message::Commits);
    // A field of the commit box has taken the keyboard itself.
    let in_a_field = matches!(
        message,
        Message::WipFieldPressed(_) | Message::CommitTitleChanged(_) | Message::CommitBodyEdited(_)
    );
    if in_a_field {
        Task::none()
    } else {
        released
    }
}

fn settle(state: &mut State) {
    let stops = state.commit_stops();
    state.commits.settle(&stops);
    let stops = state.sidebar_stops();
    state.sidebar.settle(&stops);
    let stops = state.file_stops();
    state.files.settle(&stops);
    if state.commits.menu().is_none() {
        state.actions.menu = None;
    }
    // The diff of a change is in the middle only while the working copy row is the chosen one.
    if !state.working_row_chosen() {
        if let Some(local) = state.actions.local.as_mut() {
            local.diff_open = false;
        }
    }
}

/// What the right side has to show: the range, or the row under the cursor.
fn subject_of(state: &State) -> Option<Subject> {
    range_select::subject(state).or_else(|| state.subject_at(state.commit_place()))
}

pub fn dispatch(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    match message {
        Message::RefsLoaded(generation, result) => refs_loaded(state, ctx, generation, *result),
        Message::LogLoaded(generation, result) => log_loaded(state, ctx, generation, *result),
        Message::DetailLoaded(generation, result) => detail_loaded(state, ctx, generation, *result),
        Message::WorkingLoaded(generation, result) => {
            working_loaded(state, ctx, generation, result)
        }
        Message::DiffLoaded(generation, result) => diff_loaded(state, ctx, generation, *result),
        Message::Key(key) => page_keys::key(state, key, ctx),
        Message::Commits(heard) => page_keys::commits(state, heard, ctx),
        Message::Sidebar(heard) => page_keys::sidebar(state, heard, ctx),
        Message::Files(heard) => page_keys::files(state, heard, ctx),
        Message::RangeLoaded(generation, subject, result) => {
            range_select::loaded(state, ctx, generation, subject, *result)
        }
        Message::FolderPressed => {
            state.focus.go_to(Area::Files);
            quiet(Task::none())
        }
        Message::ColumnSplit(split_message) => {
            let layout = Layout::of(state, (ctx.window_width, ctx.window_height), ctx.panes);
            let pane_width = columns::commits_pane_width(state, ctx.window_width, layout);
            let graph = columns::graph_width(state, ctx.lang);
            let resized = state.column_split.update(split_message, |column| {
                columns::column_pane(ctx.columns, pane_width, graph, ctx.window_width, column)
            });
            (Task::none(), resized.map(Action::ColumnResized))
        }
        Message::LoadMore => quiet(load_more(state)),
        Message::SetTreeMode(tree) => {
            state.tree_mode = tree;
            quiet(Task::none())
        }
        Message::SetUnified(unified) => {
            if let Some(shown) = state.diff.as_mut() {
                shown.unified = unified;
            }
            if let Some(local) = state.actions.local.as_mut() {
                local.unified = unified;
            }
            quiet(Task::none())
        }
        Message::ToggleIgnoreWhitespace if state.changes_shown() => {
            if let Some(local) = state.actions.local.as_mut() {
                local.ignore_whitespace = !local.ignore_whitespace;
            }
            quiet(load::actions(state))
        }
        Message::ToggleIgnoreWhitespace => {
            let Some(shown) = state.diff.as_mut() else {
                return quiet(Task::none());
            };
            shown.ignore_whitespace = !shown.ignore_whitespace;
            quiet(reload_diff(state))
        }
        Message::NextHunk => quiet(step_hunk(state, true)),
        Message::PreviousHunk => quiet(step_hunk(state, false)),
        Message::NextFile if state.changes_shown() => quiet(wip::move_selection(state, Step::Down)),
        Message::PreviousFile if state.changes_shown() => {
            quiet(wip::move_selection(state, Step::Up))
        }
        Message::NextFile => quiet(step_file(state, true)),
        Message::PreviousFile => quiet(step_file(state, false)),
        Message::ViewFile => {
            let file = state
                .diff
                .as_ref()
                .and_then(|shown| shown.files.get(shown.file));
            let action = state
                .root
                .as_ref()
                .zip(file)
                .map(|(root, changed)| Action::ViewFile(root.join(&changed.path)));
            (Task::none(), action)
        }
        Message::AskWhyDiskFull => (Task::none(), Some(Action::AskWhyDiskFull)),
        Message::Close => {
            state.close();
            (Task::none(), Some(Action::Close))
        }
        Message::OpenMenu(target) => open_menu(state, target, ctx),
        Message::OpenChangeMenu(side, index) => {
            let Some((path, reading)) = wip::choose_for_menu(state, side, index) else {
                return quiet(Task::none());
            };
            let target = MenuTarget::File { path, at: None };
            let opening = menu::show_menu(state, wip::list_id_of(side), target, ctx);
            quiet(Task::batch([reading, opening]))
        }
        file @ (Message::OpenHistory(_)
        | Message::OpenBlame(..)
        | Message::HistoryKey
        | Message::BlameKey
        | Message::HistoryLoaded(..)
        | Message::HistoryDiffLoaded(..)
        | Message::BlameLoaded(..)
        | Message::HistoryPressed(_)
        | Message::HistoryMore
        | Message::HistoryScrolled(_)
        | Message::BlamePressed(_)
        | Message::BlameScrolled(_)
        | Message::FileMenu(_)) => file_views::handle(state, file, ctx),
        Message::Cleanup(request) => crate::cleanup::update(state, request),
        Message::ConfirmDialog if matches!(state.actions.dialog, Some(Dialog::Tag(_))) => {
            commit_menu::handle(state, Message::CreateTag, ctx)
        }
        commit @ (Message::CommitAction(_)
        | Message::MarkCommit
        | Message::TagNameChanged(_)
        | Message::CreateTag
        | Message::ResetLossLoaded(..)
        | Message::CompareLoaded(..)) => commit_menu::handle(state, commit, ctx),
        Message::CloseMenu => {
            sync_handlers::close_menu(state);
            quiet(Task::none())
        }
        Message::OpenSyncMenu(kind) => sync_handlers::toggle_menu(state, kind, ctx),
        Message::SyncMenuPressed(action) => sync_handlers::run_entry(state, action),
        Message::SyncMenuCursor(entry) => sync_handlers::hover(state, entry),
        Message::SyncMenuLetter(typed) => sync_handlers::letter(state, typed),
        Message::ForcePush => sync_handlers::force_push(state),
        Message::CredentialAsked(request) => sync_handlers::credential_asked(state, request),
        Message::CredentialTyped(id, typed) => sync_handlers::credential_typed(state, id, typed),
        Message::CredentialSend(id) => sync_handlers::send_credential(state, id),
        Message::CredentialCancel(id) => sync_handlers::cancel_credential_of(state, id),
        Message::BackgroundFetch => sync_handlers::background_fetch(state),
        Message::Refresh => {
            state.problem = None;
            let files = file_views::reload(state);
            quiet(Task::batch([load::everything(state), files]))
        }
        forwarded @ (Message::ActionsLoaded(..)
        | Message::JobDone(_)
        | Message::SelectChange(..)
        | Message::Stage(_)
        | Message::Unstage(_)
        | Message::StageAll
        | Message::UnstageAll
        | Message::StageHunk(_)
        | Message::DiscardHunk(_)
        | Message::UnstageHunk(_)
        | Message::DiscardFile(_)
        | Message::DiscardAll
        | Message::CommitTitleChanged(_)
        | Message::CommitBodyEdited(_)
        | Message::ToggleAmend
        | Message::ToggleWipSection(_)
        | Message::TogglePushAfter
        | Message::ToggleStageSelected
        | Message::FocusCommitTitle
        | Message::WipFocused(_)
        | Message::WipFieldPressed(_)
        | Message::IgnoreFile(_)
        | Message::IgnoreSelected
        | Message::IgnoreChoiceChanged(_)
        | Message::OpenSelectedInEditor
        | Message::Commit
        | Message::CommitAndPush
        | Message::Fetch
        | Message::Pull
        | Message::Push
        | Message::Stash
        | Message::Undo
        | Message::MenuPressed(_)
        | Message::NewBranchNameChanged(_)
        | Message::ToggleNewBranchCheckout
        | Message::CreateBranch
        | Message::CloseDialog
        | Message::ConfirmDialog
        | Message::RenameNameChanged(_)
        | Message::MergeAbort
        | Message::MergeContinue
        | Message::SelectConflict(_)
        | Message::TakeBlock(..)
        | Message::ConflictPressed(..)
        | Message::ConflictShortcut(_)
        | Message::PullFirst
        | Message::PullWith(_)
        | Message::DeleteBranchAnyway
        | Message::Retry
        | Message::ToggleNoticeDetails
        | Message::DismissNotice) => handlers::act(state, forwarded, ctx),
        moved @ (Message::OpenPicker(_)
        | Message::PickerQuery(_)
        | Message::PickerPressed(_)
        | Message::PickerEnterWithStash
        | Message::PickerNewBranch
        | Message::PickerSubmit
        | Message::Split(_)
        | Message::JumpToHead
        | Message::JumpToWip
        | Message::JumpToCommit(_)
        | Message::GoToParent
        | Message::CopySha
        | Message::ToggleTreeKey
        | Message::ChipPressed(_)
        | Message::ContainingLoaded(..)) => navigate::handle(state, moved, ctx),
    }
}

fn refs_loaded(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    result: Result<RefsOverview, String>,
) -> Outcome {
    if !state.loads.refs.is_current(generation) {
        return quiet(Task::none());
    }
    match result {
        Ok(overview) => {
            state.overview = Some(overview);
            handlers::refresh_sync(state, ctx);
            state.close_menu_if_stale();
            quiet(Task::none())
        }
        Err(reason) => failed(state, ctx, &reason),
    }
}

fn log_loaded(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    result: Result<Log, String>,
) -> Outcome {
    if !state.loads.log.is_current(generation) {
        return quiet(Task::none());
    }
    match result {
        Ok(log) => {
            state.log = Some(log);
            state.close_menu_if_stale();
            quiet(match state.pending_jump.take() {
                Some(sha) => navigate::jump_to(state, sha),
                None => Task::none(),
            })
        }
        Err(reason) => failed(state, ctx, &reason),
    }
}

/// The list starts at its first file; while a diff is open the cursor stays on the file it shows.
pub fn show_detail(state: &mut State, detail: Detail) {
    state.files.start_over();
    state.detail = Some(detail);
    let shown = state.diff.as_ref();
    if let Some(file) = shown.and_then(|shown| shown.files.get(shown.file)) {
        state.files.list_mut().move_to(file.path.clone());
    }
    state.close_menu_if_stale();
}

fn detail_loaded(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    result: Result<CommitDetail, String>,
) -> Outcome {
    if !state.loads.detail.is_current(generation) {
        return quiet(Task::none());
    }
    match result {
        Ok(info) => {
            let sha = info.id.clone();
            let detail = Detail {
                subject: Subject::Commit(info.id.clone()),
                files: info.files.clone(),
                info: Some(info),
            };
            show_detail(state, detail);
            quiet(load::containing(state, sha))
        }
        Err(reason) => failed(state, ctx, &reason),
    }
}

fn working_loaded(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    result: Result<Vec<ChangedFile>, String>,
) -> Outcome {
    if !state.loads.detail.is_current(generation) {
        return quiet(Task::none());
    }
    match result {
        Ok(files) => {
            let detail = Detail {
                subject: Subject::Working,
                info: None,
                files,
            };
            show_detail(state, detail);
            quiet(Task::none())
        }
        Err(reason) => failed(state, ctx, &reason),
    }
}

fn diff_loaded(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    result: Result<LoadedDiff, String>,
) -> Outcome {
    if !state.loads.diff.is_current(generation) {
        return quiet(Task::none());
    }
    match result {
        Ok(LoadedDiff { diff, preview }) => {
            if let Some(shown) = state.diff.as_mut() {
                shown.diff = Some(diff);
                shown.preview = preview;
                shown.hunk = 0;
            }
            quiet(operation::scroll_to(
                DIFF_ID,
                AbsoluteOffset {
                    x: None,
                    y: Some(0.0),
                },
            ))
        }
        Err(reason) => failed(state, ctx, &reason),
    }
}

/// A right click on a row, or its button "...": the row gets the cursor and the keys.
fn open_menu(state: &mut State, target: MenuTarget, ctx: &Ctx) -> Outcome {
    let row = match target {
        MenuTarget::Commit(sha) => {
            let heard = PageMessage::MenuAt(CommitRow::Commit(sha));
            return page_keys::commits(state, heard, ctx);
        }
        MenuTarget::LocalBranch(name) => SideRow::Local(name),
        MenuTarget::RemoteBranch(name) => SideRow::Remote(name),
        MenuTarget::Worktree(path) => SideRow::Worktree(path),
        MenuTarget::Stash(sha) => SideRow::Stash(sha),
        MenuTarget::File { path, at } => {
            state.focus.go_to(Area::Files);
            state.files.list_mut().move_to(path.clone());
            let target = MenuTarget::File { path, at };
            return quiet(menu::show_menu(state, DETAIL_ID, target, ctx));
        }
        MenuTarget::Conflict(path) => {
            state.focus.go_to(Area::Files);
            let merge = state.actions.merge.as_ref();
            let place = merge.and_then(|it| it.conflicts.iter().position(|one| one.path == path));
            let Some(place) = place else {
                return quiet(Task::none());
            };
            let (read, action) = handlers::act(state, Message::SelectConflict(place), ctx);
            let shown = menu::show_menu(state, CONFLICTS_ID, MenuTarget::Conflict(path), ctx);
            return (Task::batch([read, shown]), action);
        }
    };
    page_keys::sidebar(state, PageMessage::MenuAt(row), ctx)
}

pub fn failed(state: &mut State, ctx: &Ctx, reason: &str) -> Outcome {
    state.problem = Some(fill_template(
        ctx.lang.text(Msg::GitViewReadFailed),
        &[("{reason}", reason)],
    ));
    quiet(Task::none())
}

/// Reads the detail of the row under the cursor unless it is the one shown.
pub fn ensure_detail(state: &mut State) -> Task<Message> {
    let Some(subject) = subject_of(state) else {
        return Task::none();
    };
    if state
        .detail
        .as_ref()
        .is_some_and(|detail| detail.subject == subject)
    {
        return Task::none();
    }
    state.detail = None;
    state.containing = None;
    state.copied_sha = None;
    match subject {
        Subject::Working => load::working_changes(state),
        Subject::Commit(sha) => load::commit_detail(state, sha),
        Subject::Compare { from, to } => load::range_files(state, from, to),
        Subject::Stash(_) => Task::none(),
    }
}

pub fn load_more(state: &mut State) -> Task<Message> {
    if !state.log.as_ref().is_some_and(|log| log.has_more) {
        return Task::none();
    }
    state.limit += PAGE;
    load::log(state)
}

pub fn step(cursor: usize, delta: isize, len: usize) -> usize {
    cursor
        .saturating_add_signed(delta)
        .min(len.saturating_sub(1))
}

/// Shows another file of the list the diff was opened from, keeping its layout and whitespace
/// choice; the cursor of the list goes along.
pub fn show_file_of_diff(state: &mut State, next: usize) -> Task<Message> {
    let Some(shown) = state.diff.as_mut().filter(|shown| shown.file != next) else {
        return Task::none();
    };
    let Some(file) = shown.files.get(next) else {
        return Task::none();
    };
    state.files.list_mut().move_to(file.path.clone());
    shown.file = next;
    shown.diff = None;
    shown.preview = None;
    shown.hunk = 0;
    reload_diff(state)
}

fn step_file(state: &mut State, forward: bool) -> Task<Message> {
    let Some(shown) = &state.diff else {
        return Task::none();
    };
    let next = step(shown.file, if forward { 1 } else { -1 }, shown.files.len());
    show_file_of_diff(state, next)
}

fn target_of(subject: &Subject, file: &ChangedFile) -> DiffTarget {
    DiffTarget {
        commit: match subject {
            Subject::Commit(sha) => Some(sha.clone()),
            Subject::Working | Subject::Compare { .. } | Subject::Stash(_) => None,
        },
        path: file.path.clone(),
        old_path: file.old_path.clone(),
    }
}

pub fn open_diff(state: &mut State, index: usize) -> Task<Message> {
    let Some(detail) = &state.detail else {
        return Task::none();
    };
    if index >= detail.files.len() {
        return Task::none();
    }
    state.diff = Some(DiffState {
        subject: detail.subject.clone(),
        files: detail.files.clone(),
        file: index,
        diff: None,
        unified: false,
        ignore_whitespace: false,
        hunk: 0,
        preview: None,
    });
    reload_diff(state)
}

pub fn reload_diff(state: &mut State) -> Task<Message> {
    let Some(shown) = &state.diff else {
        return Task::none();
    };
    let Some(file) = shown.files.get(shown.file) else {
        return Task::none();
    };
    let ignore_whitespace = shown.ignore_whitespace;
    if let Subject::Compare { from, to } = &shown.subject {
        let (ends, compared) = ((from.clone(), to.clone()), file.clone());
        return load::compare_diff(state, ends, &compared, ignore_whitespace);
    }
    if let Subject::Stash(id) = &shown.subject {
        let (stash, stashed) = (id.clone(), file.clone());
        return load::stash_diff(state, stash, &stashed, ignore_whitespace);
    }
    let target = target_of(&shown.subject, file);
    load::file_diff(state, target, ignore_whitespace)
}

fn step_hunk(state: &mut State, forward: bool) -> Task<Message> {
    if state.changes_shown() {
        return wip::step_hunk(state, forward);
    }
    let Some(shown) = state.diff.as_mut() else {
        return Task::none();
    };
    let Some(diff) = &shown.diff else {
        return Task::none();
    };
    let last = diff.hunks.len().saturating_sub(1);
    shown.hunk = if forward {
        (shown.hunk + 1).min(last)
    } else {
        shown.hunk.saturating_sub(1)
    };
    scroll_to_hunk(state)
}

pub fn scroll_to_hunk(state: &State) -> Task<Message> {
    let Some(shown) = &state.diff else {
        return Task::none();
    };
    scroll_to_child(DIFF_ID, hunk_id(DIFF_ID, shown.hunk))
}
