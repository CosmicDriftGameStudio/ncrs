//! Renaming, moving and deleting the notes and folders of the tree: the
//! questions that ask for it, and the changes on disk and in memory.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use iced::widget::operation;
use iced::{Point, Task};
use ncrs_fs::Trash;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::crypt::is_encrypted_path;
use crate::ctx::Ctx;
use crate::keys::KeyMode;
use crate::message::{Message, Mode};
use crate::panes::Focus;
use crate::state::{Seal, State};
use crate::store::{self, Kind};
use crate::syncing;
use crate::tree::RowKey;
use crate::update::{flush_now, reload, set_mode};
use crate::view::{RENAME_ID, SIDEBAR_ROWS_TOP};

type Outcome = (Task<Message>, Option<Action>);

/// The trash the notes go to; the app hands it over. Without one nothing is
/// deleted: the notes never fall back to the system trash on their own.
#[derive(Clone, Default)]
pub struct TrashSlot(Option<Arc<dyn Trash>>);

impl TrashSlot {
    pub fn new(trash: Arc<dyn Trash>) -> Self {
        Self(Some(trash))
    }

    fn trash(&self, path: &Path) -> Result<(), String> {
        match &self.0 {
            Some(trash) => trash.trash(path),
            None => Err(format!("{}: no trash", path.display())),
        }
    }
}

impl std::fmt::Debug for TrashSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrashSlot")
            .field("set", &self.0.is_some())
            .finish()
    }
}

/// The question that is open over the tab.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Rename(RenameAsk),
    Delete(DeleteAsk),
    Move(MoveAsk),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameAsk {
    pub target: RowKey,
    pub draft: String,
    /// Why the draft is refused.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteAsk {
    pub target: RowKey,
    pub focus: ConfirmFocus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveAsk {
    pub target: RowKey,
    /// The folders it can go to below the notes folder, the top level first.
    pub folders: Vec<PathBuf>,
    pub cursor: usize,
}

/// What Enter does while the menu of a row is open.
#[derive(Debug)]
pub enum MenuEnter {
    NoMenu,
    Nothing,
    Pick(Message),
}

impl State {
    /// Who has the keys: the question, the menu, the editor or the tree.
    pub fn key_mode(&self) -> KeyMode {
        match &self.dialog {
            Some(Dialog::Rename(_)) => KeyMode::Typing,
            Some(Dialog::Delete(_) | Dialog::Move(_)) => KeyMode::Question,
            None if self.menu.is_some() => KeyMode::Menu,
            None => match self.focus {
                Focus::Bar(split) => KeyMode::Bar(split),
                Focus::Tree if self.editing() => KeyMode::Editing,
                Focus::Tree => KeyMode::Tree,
            },
        }
    }
}

fn nothing() -> Outcome {
    (Task::none(), None)
}

fn notice(ctx: &Ctx, text: Msg) -> Outcome {
    (
        Task::none(),
        Some(Action::Notice(ctx.lang.text(text).to_owned())),
    )
}

fn failure(ctx: &Ctx, reason: &str) -> Action {
    Action::Error(fill_template(
        ctx.lang.text(Msg::NotesChangeFailed),
        &[("{reason}", reason)],
    ))
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_topic(state: &State, path: &Path) -> bool {
    state
        .note(path)
        .is_some_and(|note| note.kind == Kind::Topic)
}

/// The row the cursor is on when it is a note or a folder.
fn subject(state: &State) -> Option<RowKey> {
    if state.searching() {
        return None;
    }
    state.cursor.clone().filter(|key| match key {
        RowKey::Files => false,
        RowKey::Folder(folder) => state.folders.contains(folder),
        RowKey::Note(path) => state.note(path).is_some(),
    })
}

/// The entries of the menu of a row, each with what it sends.
pub fn menu_entries(state: &State, key: &RowKey) -> Vec<(Msg, Message)> {
    let (sealed, changeable) = match key {
        RowKey::Folder(folder) => (state.folder_is_sealed(folder), true),
        RowKey::Note(path) => (is_encrypted_path(path), is_topic(state, path)),
        RowKey::Files => return Vec::new(),
    };
    let mut entries = Vec::new();
    if changeable {
        entries.push((Msg::ActionRename, Message::Rename));
        entries.push((Msg::NotesMenuMove, Message::MoveTo));
    }
    entries.push((
        if cfg!(target_os = "windows") {
            Msg::ContextMenuTrashWindows
        } else {
            Msg::ContextMenuTrash
        },
        Message::Delete,
    ));
    entries.push(if sealed {
        (
            Msg::NotesMenuDecrypt,
            Message::Seal(Seal::Row(key.clone()), false),
        )
    } else {
        (
            Msg::NotesMenuEncrypt,
            Message::Seal(Seal::Row(key.clone()), true),
        )
    });
    if state.vault.is_unlocked() {
        entries.push((Msg::NotesMenuLockNow, Message::Lock));
    }
    entries
}

/// A right press: the row is the one the keys act on from now on.
pub fn point_at(state: &mut State, row: &RowKey) {
    if state.rows().iter().any(|entry| &entry.key == row) {
        state.cursor = Some(row.clone());
    }
    state.menu_cursor = None;
}

/// The menu key: the menu of the row under the cursor, below the row.
pub fn open_menu_key(state: &mut State) {
    if state.key_mode() != KeyMode::Tree {
        return;
    }
    let Some(key) = subject(state) else {
        return;
    };
    let index = state
        .rows()
        .iter()
        .position(|row| row.key == key)
        .unwrap_or_default();
    state.menu = Some(key);
    state.menu_cursor = Some(0);
    state.menu_pointer = Point::new(
        size::SIDE_PANE / 2.0,
        size::TITLE_BAR + SIDEBAR_ROWS_TOP + (index as f32 + 1.0) * size::ROW,
    );
}

/// Up and Down inside the menu or the folder choice; `false` when neither is open.
pub fn step(state: &mut State, by: isize) -> bool {
    if let Some(Dialog::Move(ask)) = state.dialog.as_mut() {
        let last = ask.folders.len().saturating_sub(1);
        ask.cursor = ask.cursor.saturating_add_signed(by).min(last);
        return true;
    }
    if state.dialog.is_some() {
        return true;
    }
    let Some(key) = state.menu.clone() else {
        return false;
    };
    let last = menu_entries(state, &key).len().saturating_sub(1);
    let at = state.menu_cursor.unwrap_or(0);
    state.menu_cursor = Some(at.saturating_add_signed(by).min(last));
    true
}

pub fn enter_menu(state: &mut State) -> MenuEnter {
    if state.dialog.is_some() {
        return MenuEnter::NoMenu;
    }
    let Some(key) = state.menu.take() else {
        return MenuEnter::NoMenu;
    };
    let picked = state
        .menu_cursor
        .take()
        .and_then(|at| menu_entries(state, &key).into_iter().nth(at));
    match picked {
        Some((_, message)) => MenuEnter::Pick(message),
        None => MenuEnter::Nothing,
    }
}

/// Escape and the cancel buttons: the question goes first, then the menu.
pub fn close_overlay(state: &mut State) -> bool {
    if state.dialog.take().is_some() {
        return true;
    }
    state.menu_cursor = None;
    state.menu.take().is_some()
}

pub fn toggle_focus(state: &mut State) {
    if let Some(Dialog::Delete(ask)) = state.dialog.as_mut() {
        ask.focus = match ask.focus {
            ConfirmFocus::Cancel => ConfirmFocus::Confirm,
            ConfirmFocus::Confirm => ConfirmFocus::Cancel,
        };
    }
}

/// The note on the right is left to the viewer, so the keys of the question
/// are not taken by the editor.
fn leave_editor(state: &mut State, ctx: &Ctx) -> Task<Message> {
    if state.mode == Mode::Edit {
        return set_mode(state, Mode::View, ctx);
    }
    Task::none()
}

pub fn ask_rename(state: &mut State, ctx: &Ctx) -> Outcome {
    state.menu = None;
    let Some(target) = subject(state) else {
        return nothing();
    };
    let draft = match &target {
        RowKey::Folder(folder) => name_of(folder),
        RowKey::Note(path) if is_topic(state, path) => state
            .note(path)
            .map(|note| note.title.clone())
            .unwrap_or_default(),
        RowKey::Note(_) => return notice(ctx, Msg::NotesFileNoteFixed),
        RowKey::Files => return nothing(),
    };
    let left = leave_editor(state, ctx);
    state.dialog = Some(Dialog::Rename(RenameAsk {
        target,
        draft,
        error: None,
    }));
    let focus = operation::focus(RENAME_ID).chain(operation::select_all(RENAME_ID));
    (Task::batch([left, focus]), None)
}

pub fn rename_input(state: &mut State, text: String) {
    if let Some(Dialog::Rename(ask)) = state.dialog.as_mut() {
        ask.draft = text;
        ask.error = None;
    }
}

pub fn rename_submit(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(Dialog::Rename(ask)) = state.dialog.clone() else {
        return nothing();
    };
    let wanted = store::clean_title(&ask.draft);
    if wanted.is_empty() {
        if let Some(Dialog::Rename(open)) = state.dialog.as_mut() {
            open.error = Some(ctx.lang.text(Msg::NotesRenameEmpty).to_owned());
        }
        return nothing();
    }
    state.dialog = None;
    if let Err(reason) = settle(state, ctx) {
        return (Task::none(), Some(failure(ctx, &reason)));
    }
    let renamed = match &ask.target {
        RowKey::Note(old) => rename_note(state, old, &wanted),
        RowKey::Folder(old) => rename_folder(state, old, &wanted),
        RowKey::Files => return nothing(),
    };
    match renamed {
        Ok(name) => {
            let said = taken_notice(ctx, &wanted, &name, Msg::NotesRenamedTaken);
            finished(state, ctx, said)
        }
        Err(reason) => (Task::none(), Some(failure(ctx, &reason))),
    }
}

fn taken_notice(ctx: &Ctx, wanted: &str, got: &str, text: Msg) -> Option<String> {
    (wanted != got).then(|| fill_template(ctx.lang.text(text), &[("{name}", got)]))
}

fn rename_note(state: &mut State, old: &Path, wanted: &str) -> Result<String, String> {
    let note = state.note(old).ok_or_else(|| old.display().to_string())?;
    if note.title == wanted {
        return Ok(wanted.to_owned());
    }
    let folder = note.folder.clone();
    relocate_note(state, old, &folder, wanted)
}

fn rename_folder(state: &mut State, old: &Path, wanted: &str) -> Result<String, String> {
    if name_of(old) == wanted {
        return Ok(wanted.to_owned());
    }
    let parent = old.parent().unwrap_or(Path::new("")).to_owned();
    let name = free_folder_name(state, old, &parent, wanted);
    relocate_folder(state, old, &parent.join(&name))?;
    Ok(name)
}

/// `wanted` or the first `wanted 2`, `wanted 3`, … that no other folder of `parent` has.
fn free_folder_name(state: &State, own: &Path, parent: &Path, wanted: &str) -> String {
    let own_place = state.root.join(own);
    store::unique_title(wanted, |candidate| {
        let relative = parent.join(candidate);
        let place = state.root.join(&relative);
        relative != own
            && !store::is_same_file(&place, &own_place)
            && (state.folders.contains(&relative) || store::is_taken(&place))
    })
}

/// Moves the file of the note to `folder` under a title nothing else has
/// there; the title it got is the answer. The file is renamed as it is, so an
/// encrypted note stays what it was, locked or not.
fn relocate_note(
    state: &mut State,
    old: &Path,
    folder: &Path,
    wanted: &str,
) -> Result<String, String> {
    let sealed = is_encrypted_path(old);
    let title = store::unique_title(wanted, |candidate| {
        let path = store::note_path(&state.root, folder, candidate, sealed);
        path != old
            && !store::is_same_file(&path, old)
            && (store::is_taken(&path) || state.note(&path).is_some())
    });
    let new = store::note_path(&state.root, folder, &title, sealed);
    if new != old {
        fs::rename(old, &new).map_err(|err| format!("{}: {err}", new.display()))?;
    }
    forget_written(state, old);
    if let Some(note) = state.note_mut(old) {
        note.path = new.clone();
        note.title = title.clone();
        note.folder = folder.to_owned();
    }
    if state.current.as_deref() == Some(old) {
        state.current = Some(new.clone());
        state.auto_title = false;
    }
    if state.cursor == Some(RowKey::Note(old.to_owned())) {
        state.cursor = Some(RowKey::Note(new));
    }
    Ok(title)
}

/// Moves the folder and everything below it from `old` to `new`, both below
/// the notes folder.
fn relocate_folder(state: &mut State, old: &Path, new: &Path) -> Result<(), String> {
    if old == new {
        return Ok(());
    }
    let (absolute_old, absolute_new) = (state.root.join(old), state.root.join(new));
    fs::rename(&absolute_old, &absolute_new)
        .map_err(|err| format!("{}: {err}", absolute_new.display()))?;
    forget_written(state, &absolute_old);
    let rebased = |path: &Path, from: &Path, to: &Path| match path.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.to_owned(),
        Ok(rest) => to.join(rest),
        Err(_) => path.to_owned(),
    };
    for folder in &mut state.folders {
        *folder = rebased(folder, old, new);
    }
    state.expanded = state
        .expanded
        .iter()
        .map(|folder| rebased(folder, old, new))
        .collect();
    for note in &mut state.notes {
        note.path = rebased(&note.path, &absolute_old, &absolute_new);
        note.folder = rebased(&note.folder, old, new);
    }
    state.current = state
        .current
        .take()
        .map(|path| rebased(&path, &absolute_old, &absolute_new));
    state.cursor = state.cursor.take().map(|key| match key {
        RowKey::Folder(folder) => RowKey::Folder(rebased(&folder, old, new)),
        RowKey::Note(path) => RowKey::Note(rebased(&path, &absolute_old, &absolute_new)),
        RowKey::Files => RowKey::Files,
    });
    Ok(())
}

/// What the ledger of writes knows about files that are gone or went elsewhere
/// must not make a later note of that name look changed.
fn forget_written(state: &State, prefix: &Path) {
    let mut written = state.ledger.lock().unwrap_or_else(PoisonError::into_inner);
    written.retain(|path, _| !path.starts_with(prefix));
}

/// Everything not yet on disk is written before a file is moved, so no write
/// lands on a name that is gone.
fn settle(state: &mut State, ctx: &Ctx) -> Result<(), String> {
    if !(state.busy() || state.dirty || !state.unsaved.is_empty()) {
        return Ok(());
    }
    let failures = flush_now(state, ctx);
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

/// After a change on disk: the folder is read again and the sync runs.
fn finished(state: &mut State, ctx: &Ctx, said: Option<String>) -> Outcome {
    state.refresh_hits();
    let synced = syncing::after_save(state, ctx);
    let reread = reload(state);
    (Task::batch([synced, reread]), said.map(Action::Notice))
}

pub fn ask_move(state: &mut State, ctx: &Ctx) -> Outcome {
    state.menu = None;
    let Some(target) = subject(state) else {
        return nothing();
    };
    let (parent, own_folder) = match &target {
        RowKey::Folder(folder) => (
            folder.parent().unwrap_or(Path::new("")).to_owned(),
            Some(folder.clone()),
        ),
        RowKey::Note(path) if is_topic(state, path) => (
            state
                .note(path)
                .map(|note| note.folder.clone())
                .unwrap_or_default(),
            None,
        ),
        RowKey::Note(_) => return notice(ctx, Msg::NotesFileNoteFixed),
        RowKey::Files => return nothing(),
    };
    let mut folders: Vec<PathBuf> = std::iter::once(PathBuf::new())
        .chain(state.folders.iter().cloned())
        .filter(|folder| *folder != parent)
        .filter(|folder| {
            own_folder
                .as_ref()
                .is_none_or(|own| !folder.starts_with(own))
        })
        .collect();
    folders.sort_by_key(|folder| {
        folder
            .components()
            .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
    });
    folders.dedup();
    if folders.is_empty() {
        return notice(ctx, Msg::NotesMoveNone);
    }
    let left = leave_editor(state, ctx);
    state.dialog = Some(Dialog::Move(MoveAsk {
        target,
        folders,
        cursor: 0,
    }));
    (left, None)
}

pub fn move_choose(state: &mut State, index: usize) {
    if let Some(Dialog::Move(ask)) = state.dialog.as_mut() {
        ask.cursor = index.min(ask.folders.len().saturating_sub(1));
    }
}

pub fn move_submit(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(Dialog::Move(ask)) = state.dialog.take() else {
        return nothing();
    };
    let Some(destination) = ask.folders.get(ask.cursor).cloned() else {
        return nothing();
    };
    if let Err(reason) = settle(state, ctx) {
        return (Task::none(), Some(failure(ctx, &reason)));
    }
    let moved = match &ask.target {
        RowKey::Note(old) => {
            let Some(title) = state.note(old).map(|note| note.title.clone()) else {
                return nothing();
            };
            relocate_note(state, old, &destination, &title).map(|got| (title, got))
        }
        RowKey::Folder(old) => {
            let name = name_of(old);
            let got = free_folder_name(state, old, &destination, &name);
            relocate_folder(state, old, &destination.join(&got)).map(|()| (name, got))
        }
        RowKey::Files => return nothing(),
    };
    match moved {
        Ok((wanted, got)) => {
            state
                .expanded
                .extend(destination.ancestors().map(Path::to_owned));
            let said = taken_notice(ctx, &wanted, &got, Msg::NotesMovedTaken);
            finished(state, ctx, said)
        }
        Err(reason) => (Task::none(), Some(failure(ctx, &reason))),
    }
}

pub fn ask_delete(state: &mut State, ctx: &Ctx) -> Outcome {
    state.menu = None;
    let Some(target) = subject(state) else {
        return nothing();
    };
    let left = leave_editor(state, ctx);
    state.dialog = Some(Dialog::Delete(DeleteAsk {
        target,
        focus: ConfirmFocus::Cancel,
    }));
    (left, None)
}

/// How many notes lie in the folder and below it.
pub fn notes_in(state: &State, folder: &Path) -> usize {
    state
        .notes
        .iter()
        .filter(|note| note.kind == Kind::Topic && note.folder.starts_with(folder))
        .count()
}

/// Enter inside a question: what the button with the focus does.
pub fn enter_dialog(state: &mut State, ctx: &Ctx) -> Option<Outcome> {
    match state.dialog.as_ref()? {
        Dialog::Rename(_) => Some(rename_submit(state, ctx)),
        Dialog::Move(_) => Some(move_submit(state, ctx)),
        Dialog::Delete(ask) if ask.focus == ConfirmFocus::Confirm => {
            Some(delete_confirm(state, ctx))
        }
        Dialog::Delete(_) => {
            state.dialog = None;
            Some(nothing())
        }
    }
}

pub fn delete_confirm(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(Dialog::Delete(ask)) = state.dialog.take() else {
        return nothing();
    };
    if let Err(reason) = settle(state, ctx) {
        return (Task::none(), Some(failure(ctx, &reason)));
    }
    let place = match &ask.target {
        RowKey::Note(path) => path.clone(),
        RowKey::Folder(folder) => state.root.join(folder),
        RowKey::Files => return nothing(),
    };
    let at = state
        .rows()
        .iter()
        .position(|row| row.key == ask.target)
        .unwrap_or_default();
    if let Err(reason) = state.trash.trash(&place) {
        return (Task::none(), Some(failure(ctx, &reason)));
    }
    forget_written(state, &place);
    state.notes.retain(|note| !note.path.starts_with(&place));
    if let RowKey::Folder(folder) = &ask.target {
        state.folders.retain(|other| !other.starts_with(folder));
        state.expanded.retain(|other| !other.starts_with(folder));
    }
    if state
        .current
        .as_ref()
        .is_some_and(|shown| shown.starts_with(&place))
    {
        state.current = None;
        state.mode = Mode::View;
        state.auto_title = false;
        state.dirty = false;
        state.refresh_shown();
    }
    let rows = state.rows();
    state.cursor = rows
        .get(at.min(rows.len().saturating_sub(1)))
        .map(|row| row.key.clone());
    finished(state, ctx, None)
}
