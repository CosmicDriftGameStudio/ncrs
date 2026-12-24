//! Renaming, moving and deleting the notes and folders of the tree: the
//! questions that ask for it, and the changes on disk and in memory.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::operation;
use iced::Task;
use ncrs_config::keymap::chord_label;
use ncrs_fs::Trash;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::MenuItem;
use ncrs_ui_kit::page::question::{Answer, Question};

use crate::action::Action;
use crate::crypt::is_encrypted_path;
use crate::ctx::Ctx;
use crate::list::renamed;
use crate::message::{Message, Mode};
use crate::panes::Area;
use crate::state::{Seal, State};
use crate::store::{self, Kind};
use crate::syncing;
use crate::tree::RowKey;
use crate::update::{flush_now, reload, set_mode};
use crate::view::RENAME_ID;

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
    pub question: Question,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveAsk {
    pub target: RowKey,
    /// The folders it can go to below the notes folder, the top level first.
    pub folders: Vec<PathBuf>,
    pub cursor: usize,
}

impl Dialog {
    pub const fn key_mode(&self) -> KeyMode {
        match self {
            Self::Rename(_) => KeyMode::Text,
            Self::Delete(_) => KeyMode::Question,
            Self::Move(_) => KeyMode::Menu,
        }
    }
}

impl MoveAsk {
    fn key(&mut self, key: PageKey) -> Answer {
        let last = self.folders.len().saturating_sub(1);
        self.cursor = match key {
            PageKey::Move(Step::Up) => self.cursor.saturating_sub(1),
            PageKey::Move(Step::Down) => (self.cursor + 1).min(last),
            PageKey::Move(Step::First | Step::PageUp) => 0,
            PageKey::Move(Step::Last | Step::PageDown) => last,
            PageKey::Enter | PageKey::Space => return Answer::Yes,
            PageKey::Escape => return Answer::No,
            _ => self.cursor,
        };
        Answer::Open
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

/// The row the cursor is on when it is a note or a folder, while the list has the keys: elsewhere
/// the user does not look at the cursor.
fn subject(state: &State) -> Option<RowKey> {
    let key = state.cursor().filter(|_| state.has_keys(Area::List))?;
    (key != RowKey::Files).then_some(key)
}

/// The menu of a row; none for the group of the notes on files.
pub fn menu_groups(state: &State, key: &RowKey) -> Vec<Vec<MenuItem<Message>>> {
    let item = |label: Msg, shortcut: String, message| MenuItem {
        label: label.into(),
        key: shortcut,
        message: Some(message),
        is_danger: false,
    };
    let plain = |label, message| item(label, String::new(), message);
    let chord = |held, named| chord_label(held, &Key::Named(named));
    let (is_sealed, is_changeable) = match key {
        RowKey::Folder(folder) => (state.folder_is_sealed(folder), true),
        RowKey::Note(path) => (is_encrypted_path(path), is_topic(state, path)),
        RowKey::Files => return Vec::new(),
    };
    let mut groups = Vec::new();
    let mut sealing = Vec::new();
    if is_changeable {
        groups.push(vec![
            item(
                Msg::ActionRename,
                chord(Modifiers::SHIFT, Named::F6),
                Message::Rename,
            ),
            item(
                Msg::NotesMenuMove,
                chord(Modifiers::empty(), Named::F6),
                Message::MoveTo,
            ),
        ]);
        let label = if is_sealed {
            Msg::NotesMenuDecrypt
        } else {
            Msg::NotesMenuEncrypt
        };
        let seal = Message::Seal(Seal::Row(key.clone()), !is_sealed);
        sealing.push(plain(label, seal));
    }
    if state.vault.is_unlocked() {
        sealing.push(plain(Msg::NotesMenuLockNow, Message::Lock));
    }
    if !sealing.is_empty() {
        groups.push(sealing);
    }
    let trash = if cfg!(target_os = "windows") {
        Msg::ContextMenuTrashWindows
    } else {
        Msg::ContextMenuTrash
    };
    groups.push(vec![MenuItem {
        is_danger: true,
        ..item(trash, chord(Modifiers::empty(), Named::F8), Message::Delete)
    }]);
    groups
}

/// A key while a question is open.
pub fn dialog_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let answer = match state.dialog.as_mut() {
        Some(Dialog::Delete(ask)) => ask.question.key(key),
        Some(Dialog::Move(ask)) => ask.key(key),
        Some(Dialog::Rename(_)) if key == PageKey::Escape => Answer::No,
        Some(Dialog::Rename(_)) | None => Answer::Open,
    };
    match (answer, &state.dialog) {
        (Answer::Yes, Some(Dialog::Delete(_))) => return delete_confirm(state, ctx),
        (Answer::Yes, Some(Dialog::Move(_))) => return move_submit(state, ctx),
        (Answer::No, _) => state.dialog = None,
        _ => {}
    }
    nothing()
}

/// The note on the right is left to the viewer, so the keys of the question are not taken by the
/// editor. The first line may give the note its title then, so the row that is asked about can
/// have another key afterwards.
fn leave_editor(state: &mut State, target: RowKey, ctx: &Ctx) -> (Task<Message>, RowKey) {
    state.put_cursor(target.clone());
    let left = if state.mode == Mode::Edit {
        set_mode(state, Mode::View, ctx)
    } else {
        Task::none()
    };
    // By its name: a search may not find it by its new title, and the cursor is elsewhere then.
    let listed = state.nav.page.list().key().cloned().unwrap_or(target);
    (left, listed)
}

pub fn ask_rename(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(target) = subject(state) else {
        return nothing();
    };
    if matches!(&target, RowKey::Note(path) if !is_topic(state, path)) {
        return notice(ctx, Msg::NotesFileNoteFixed);
    }
    let (left, asked) = leave_editor(state, target, ctx);
    let draft = match &asked {
        RowKey::Folder(folder) => name_of(folder),
        RowKey::Note(path) => state
            .note(path)
            .map(|note| note.title.clone())
            .unwrap_or_default(),
        RowKey::Files => String::new(),
    };
    state.dialog = Some(Dialog::Rename(RenameAsk {
        target: asked,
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
    let (title, new) = state.free_place(folder, wanted, sealed, Some(old));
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
    renamed(state, old, new);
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
    let moved = |key: RowKey| match key {
        RowKey::Folder(folder) => RowKey::Folder(rebased(&folder, old, new)),
        RowKey::Note(path) => RowKey::Note(rebased(&path, &absolute_old, &absolute_new)),
        RowKey::Files => RowKey::Files,
    };
    for folder in std::mem::take(&mut state.folders) {
        let renamed = rebased(&folder, old, new);
        if renamed != folder {
            let before = RowKey::Folder(folder);
            let is_open = state.is_unfolded(&before);
            state.unfold(before, false);
            state.unfold(RowKey::Folder(renamed.clone()), is_open);
        }
        state.folders.push(renamed);
    }
    for note in &mut state.notes {
        note.path = rebased(&note.path, &absolute_old, &absolute_new);
        note.folder = rebased(&note.folder, old, new);
    }
    state.current = state
        .current
        .take()
        .map(|path| rebased(&path, &absolute_old, &absolute_new));
    state.nav.before_search = state.nav.before_search.take().map(moved);
    if let Some(key) = state.nav.page.list().key().cloned() {
        state.put_cursor(moved(key));
    }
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
    let (left, asked) = leave_editor(state, target, ctx);
    state.dialog = Some(Dialog::Move(MoveAsk {
        target: asked,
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
            state.open_folder(&destination);
            let said = taken_notice(ctx, &wanted, &got, Msg::NotesMovedTaken);
            finished(state, ctx, said)
        }
        Err(reason) => (Task::none(), Some(failure(ctx, &reason))),
    }
}

pub fn ask_delete(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(target) = subject(state) else {
        return nothing();
    };
    let (left, asked) = leave_editor(state, target, ctx);
    state.dialog = Some(Dialog::Delete(DeleteAsk {
        target: asked,
        question: Question::new(Tone::Danger),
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
    if let Err(reason) = state.trash.trash(&place) {
        return (Task::none(), Some(failure(ctx, &reason)));
    }
    forget_written(state, &place);
    let search_began_here = match &state.nav.before_search {
        Some(RowKey::Note(path)) => path.starts_with(&place),
        Some(RowKey::Folder(folder)) => state.root.join(folder).starts_with(&place),
        Some(RowKey::Files) | None => false,
    };
    let above = match &ask.target {
        RowKey::Note(path) => state.note(path).map(|note| match note.kind {
            Kind::Topic => RowKey::Folder(note.folder.clone()),
            Kind::File { .. } => RowKey::Files,
        }),
        RowKey::Folder(folder) => folder.parent().map(|up| RowKey::Folder(up.to_owned())),
        RowKey::Files => None,
    };
    state.notes.retain(|note| !note.path.starts_with(&place));
    if let RowKey::Folder(folder) = &ask.target {
        let (gone, left): (Vec<_>, _) = std::mem::take(&mut state.folders)
            .into_iter()
            .partition(|other| other.starts_with(folder));
        state.folders = left;
        for lost in gone {
            state.unfold(RowKey::Folder(lost), false);
        }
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
    if search_began_here {
        // The top level has no folder row, and the last note on a file takes its group along.
        let rows = state.rows();
        state.nav.before_search = above
            .filter(|key| rows.iter().any(|row| row.key == *key))
            .or_else(|| rows.first().map(|row| row.key.clone()));
    }
    finished(state, ctx, None)
}
