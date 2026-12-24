//! The list on the left: what stands in it, where the cursor is, who has the keys and what a key
//! does.

use std::path::{Path, PathBuf};

use iced::widget::operation;
use iced::Task;
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{Asked, ListPage, PageMessage};
use ncrs_ui_kit::page::tab_stops::{BarKey, TabStops};
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_to_edge};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::manage;
use crate::message::{Message, Mode};
use crate::panes::{self, tab_stops, Area, Layout, Split};
use crate::state::State;
use crate::store::Kind;
use crate::tree::RowKey;
use crate::update::{close, flush, set_mode};
use crate::view::{EDITOR_ID, NOTE_ID, TREE_ID};

type Outcome = (Task<Message>, Option<Action>);

/// A drawn `result_row`: the title and two small lines with their gaps and padding.
const HIT_ROW: f32 = 56.2;

const NOTE_LINE: f32 = 40.0;
const NOTE_PAGE: f32 = 400.0;

#[derive(Debug)]
pub struct Nav {
    pub page: ListPage<RowKey, Message>,
    pub focus: TabStops<Area, Split>,
    /// The row of the tree the cursor goes back to when the search ends.
    pub before_search: Option<RowKey>,
}

impl Default for Nav {
    fn default() -> Self {
        Self {
            page: ListPage::new(TREE_ID, size::ROW),
            focus: TabStops::new(Area::List),
            before_search: None,
        }
    }
}

const fn starts_open(head: &RowKey) -> bool {
    matches!(head, RowKey::Files)
}

impl State {
    pub fn is_unfolded(&self, head: &RowKey) -> bool {
        self.nav.page.list().is_open(head, starts_open(head))
    }

    pub fn unfold(&mut self, head: RowKey, open: bool) {
        let starts_open = starts_open(&head);
        self.nav.page.list_mut().set_open(head, starts_open, open);
    }

    /// Opens the folder and all folders above it.
    pub fn open_folder(&mut self, folder: &Path) {
        for above in folder.ancestors().filter(|at| !at.as_os_str().is_empty()) {
            self.unfold(RowKey::Folder(above.to_owned()), true);
        }
    }

    /// The list as it is shown: the hits of a search, else the tree.
    pub fn stops(&self) -> Vec<Stop<RowKey>> {
        if self.searching() {
            return self
                .hits
                .iter()
                .filter(|hit| self.note(&hit.note).is_some())
                .map(|hit| Stop::row(RowKey::Note(hit.note.clone()), 0, None))
                .collect();
        }
        self.rows()
            .into_iter()
            .map(|row| {
                let level = u8::try_from(row.depth).unwrap_or(u8::MAX);
                match row.open {
                    Some(open) => Stop::head(row.key, level, open),
                    None => Stop::row(row.key, level, None),
                }
            })
            .collect()
    }

    pub fn cursor(&self) -> Option<RowKey> {
        let stops = self.stops();
        self.nav
            .page
            .list()
            .cursor(&stops)
            .map(|stop| stop.key.clone())
    }

    pub fn put_cursor(&mut self, key: RowKey) {
        self.nav.page.list_mut().move_to(key);
    }

    pub fn query(&self) -> &str {
        self.nav.page.filter()
    }

    pub fn searching(&self) -> bool {
        !self.query().trim().is_empty()
    }

    pub fn has_keys(&self, area: Area) -> bool {
        self.nav
            .focus
            .has_keys(area, &tab_stops(self, self.editing()))
    }

    /// The note is edited and its text has the keys.
    pub fn is_typing(&self) -> bool {
        self.editing() && self.key_mode() == KeyMode::Text
    }

    pub fn key_mode(&self) -> KeyMode {
        match (&self.dialog, self.nav.page.mode()) {
            (Some(dialog), _) => dialog.key_mode(),
            (None, KeyMode::List) if self.editing() && self.has_keys(Area::Note) => KeyMode::Text,
            (None, mode) => mode,
        }
    }
}

/// The list before a message, to see after it what moved.
#[derive(Debug)]
pub struct Before {
    query: String,
    cursor: Option<RowKey>,
}

impl Before {
    pub fn of(state: &State) -> Self {
        Self {
            query: state.query().trim().to_owned(),
            cursor: state.cursor(),
        }
    }
}

/// Runs after every message: a changed search shows its hits, and the cursor stands on a row that
/// is there.
pub fn after(state: &mut State, before: Before) -> Task<Message> {
    let is_other_search = state.query().trim() != before.query;
    if is_other_search {
        if before.query.is_empty() {
            state.nav.before_search.clone_from(&before.cursor);
        }
        state.refresh_hits();
        let (height, cursor) = if state.searching() {
            let first = state.hits.first().map(|hit| hit.note.clone());
            (HIT_ROW, first.map(RowKey::Note))
        } else {
            (size::ROW, state.nav.before_search.take())
        };
        state.nav.page.set_row_height(height);
        if let Some(key) = cursor {
            state.put_cursor(key);
        }
    }
    let stops = state.stops();
    state.nav.page.settle(&stops);
    let has_moved =
        state.nav.page.list().cursor(&stops).map(|stop| &stop.key) != before.cursor.as_ref();
    if is_other_search || has_moved {
        return state.nav.page.into_view().map(Message::Page);
    }
    Task::none()
}

/// A note has another path now: the cursor stays on it, and the hits name it.
pub fn renamed(state: &mut State, old: &Path, new: PathBuf) {
    let (old_row, new_row) = (RowKey::Note(old.to_owned()), RowKey::Note(new));
    if state.nav.before_search.as_ref() == Some(&old_row) {
        state.nav.before_search = Some(new_row.clone());
    }
    if state.nav.page.list().key() == Some(&old_row) {
        state.put_cursor(new_row);
    }
    state.refresh_hits();
}

/// Ends the search without going back to where it began.
pub fn end_search(state: &mut State) {
    state.nav.page.clear_filter();
    state.nav.before_search = None;
}

pub fn close_menu(state: &mut State) -> Task<Message> {
    let stops = state.stops();
    let (task, _) = state.nav.page.update(PageMessage::MenuClosed, &stops);
    task.map(Message::Page)
}

pub fn keys_to_list(state: &mut State) -> Task<Message> {
    state.nav.focus.go_to(Area::List);
    state.nav.page.shut().map(Message::Page)
}

/// The text of the shown note gets the keys. The release of the search field comes first, it
/// would take them away again.
pub fn keys_to_text(state: &mut State) -> Task<Message> {
    state.nav.focus.go_to(Area::Note);
    let shut = state.nav.page.shut().map(Message::Page);
    shut.chain(operation::focus(EDITOR_ID))
}

/// The text was clicked and has the input focus already.
pub fn text_was_clicked(state: &mut State) {
    state.nav.focus.go_to(Area::Note);
    drop(state.nav.page.shut());
}

/// A new folder is put into the tree and under the cursor.
pub fn show_new_folder(state: &mut State, parent: &Path, folder: PathBuf) -> Task<Message> {
    end_search(state);
    state.open_folder(parent);
    state.put_cursor(RowKey::Folder(folder));
    keys_to_list(state)
}

pub fn pressed(state: &mut State, key: RowKey, ctx: &Ctx) -> Outcome {
    match key {
        RowKey::Note(path) => {
            let taken = keys_to_list(state);
            (Task::batch([taken, show(state, path)]), None)
        }
        head => page(state, PageMessage::Folded(head), ctx),
    }
}

/// Shows the note for reading.
fn show(state: &mut State, path: PathBuf) -> Task<Message> {
    state.put_cursor(RowKey::Note(path));
    let saved = flush(state);
    // The write may have given this very note its title and another path.
    let Some(RowKey::Note(written)) = state.nav.page.list().key().cloned() else {
        return saved;
    };
    state.auto_title = false;
    state.mode = Mode::View;
    state.current = Some(written.clone());
    state.refresh_shown();
    if state.searching() {
        reveal_in_tree(state, &written);
        state.nav.before_search = Some(RowKey::Note(written));
    }
    saved
}

fn reveal_in_tree(state: &mut State, path: &Path) {
    let Some(note) = state.note(path) else {
        return;
    };
    match note.kind {
        Kind::File { .. } => state.unfold(RowKey::Files, true),
        Kind::Topic => {
            let folder = note.folder.clone();
            state.open_folder(&folder);
        }
    }
}

pub fn page(state: &mut State, message: PageMessage<RowKey>, ctx: &Ctx) -> Outcome {
    if let PageMessage::Key(key) = message {
        return key_pressed(state, key, ctx);
    }
    to_list(state, message, ctx)
}

fn to_list(state: &mut State, message: PageMessage<RowKey>, ctx: &Ctx) -> Outcome {
    if message.goes_to_the_list() || message.goes_to_the_filter() {
        state.nav.focus.go_to(Area::List);
    }
    let stops = state.stops();
    let (task, asked) = state.nav.page.update(message, &stops);
    let (more, action) = match asked {
        Asked::Open(RowKey::Note(path)) if state.current.as_ref() == Some(&path) => {
            (set_mode(state, Mode::Edit, ctx), None)
        }
        Asked::Open(RowKey::Note(path)) => (show(state, path), None),
        Asked::MenuFor(key) => {
            // Its entries name the row, and a write may give a new note its title and another path.
            let saved = flush(state);
            let row = state.nav.page.list().key().cloned().unwrap_or(key);
            let groups = manage::menu_groups(state, &row);
            let shown = state.nav.page.show_menu(groups).map(Message::Page);
            (Task::batch([saved, shown]), None)
        }
        Asked::Send(picked) => (Task::none(), Some(Action::Picked(Box::new(picked)))),
        Asked::Escape => escape(state, ctx),
        Asked::Open(_) | Asked::MarkGroup(_) | Asked::Nothing => (Task::none(), None),
    };
    (task.map(Message::Page).chain(more), action)
}

/// A question comes before the menu and the search field, they before the bars and Tab, those
/// before the list and the note.
fn key_pressed(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if state.dialog.is_some() {
        return manage::dialog_key(state, key, ctx);
    }
    let left_field = match (state.nav.page.mode(), key) {
        (KeyMode::List, _) => Task::none(),
        (KeyMode::Field, PageKey::NextStop { .. }) => state.nav.page.shut().map(Message::Page),
        _ => return to_list(state, PageMessage::Key(key), ctx),
    };
    let layout = Layout::of(state, ctx.window_width, ctx.panes);
    let stops = tab_stops(state, layout.preview_is_shown());
    // The menu is the one of the row under the cursor, whoever has the keys.
    if key == PageKey::Menu {
        state.nav.focus.go_to(Area::List);
    }
    match state.nav.focus.key(key, &stops) {
        BarKey::Done => return (left_field.chain(keys_follow(state)), None),
        BarKey::Split(message) => return panes::split(state, message, ctx),
        BarKey::NotMine => {}
    }
    if key == PageKey::Find {
        state.nav.focus.go_to(Area::List);
    }
    if key != PageKey::Escape && state.nav.focus.has_keys(Area::Note, &stops) {
        return (note_key(state, key, ctx), None);
    }
    to_list(state, PageMessage::Key(key), ctx)
}

/// After Tab the text of an edited note takes the input focus when its area has the keys, and
/// gives it up when it has not.
fn keys_follow(state: &State) -> Task<Message> {
    if state.is_typing() {
        operation::focus(EDITOR_ID)
    } else {
        release_focus()
    }
}

/// The keys of a note being read.
fn note_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Task<Message> {
    match key {
        PageKey::Move(Step::Up) => scroll_page_by(NOTE_ID, -NOTE_LINE),
        PageKey::Move(Step::Down) => scroll_page_by(NOTE_ID, NOTE_LINE),
        PageKey::Move(Step::PageUp) => scroll_page_by(NOTE_ID, -NOTE_PAGE),
        PageKey::Move(Step::PageDown) => scroll_page_by(NOTE_ID, NOTE_PAGE),
        PageKey::Move(Step::First) => scroll_page_to_edge(NOTE_ID, false),
        PageKey::Move(Step::Last) => scroll_page_to_edge(NOTE_ID, true),
        PageKey::Enter => set_mode(state, Mode::Edit, ctx),
        _ => Task::none(),
    }
}

/// Leaves the editor, then the search, then the tab.
fn escape(state: &mut State, ctx: &Ctx) -> Outcome {
    let was_editing = state.editing();
    let left = if was_editing {
        set_mode(state, Mode::View, ctx)
    } else {
        Task::none()
    };
    if state.nav.page.leaves(was_editing) {
        return close(state);
    }
    (left, None)
}
