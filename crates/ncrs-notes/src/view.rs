//! The notes tab: tree or search hits on the left, the note on the right.

use std::path::Path;

use iced::widget::{column, container, mouse_area, row};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::kit::{button, segmented, text_area, text_field, Tone};
use ncrs_ui_kit::markdown_view::markdown_view;
use ncrs_ui_kit::page::list_page::{PageMessage, FILTER_ID};
use ncrs_ui_kit::page::view::{list_row, scrolling_list, with_row_menu};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::{page_heading, page_line, page_wrapped};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};
use ncrs_ui_kit::theme::{font_size, spacing};
use ncrs_ui_kit::titled_area::{titled_area, AreaKind};
use ncrs_ui_kit::tree_list::{
    result_row, tree_row_with_lock, ResultRow, TreeRow, ROW_OVERHEAD, TREE_INDENT,
};
use ncrs_user_verify::Check;

use crate::crypt::is_encrypted_path;
use crate::ctx::ViewCtx;
use crate::manage_view::question;
use crate::message::{Message, Mode};
use crate::panes::{preview_width, sidebar_width, tab_stops, Layout, Split};
use crate::search::Hit;
use crate::secure::denied_text;
use crate::state::State;
use crate::status::status_bar;
use crate::store::{Kind, Note};
use crate::tree::RowKey;

/// The ids of the fields, for the focus tasks.
pub const EDITOR_ID: &str = "notes-editor";
pub const RENAME_ID: &str = "notes-rename";
pub const TREE_ID: &str = "notes-tree";
pub const NOTE_ID: &str = "notes-note";

/// The margin the tree keeps at its sides: the rows bring `CELL_PADDING_X` of their own, so the
/// fold mark stands where the search field starts.
const TREE_SIDE: f32 = spacing::PANE_INSET - spacing::CELL_PADDING_X;

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let list_width = sidebar_width(state, ctx.window.width, ctx.panes);
    let body = row![
        container(sidebar(state, ctx, list_width)).width(list_width),
        bar_between(Split::Sidebar, state, ctx),
        container(note_pane(state, ctx)).width(Length::Fill),
    ]
    .height(Length::Fill);
    let page: Element<'a, Message> = column![body, status_bar(state, ctx)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    let page = with_split_layer(page, &state.split, Message::Split, None, ctx.lang, palette);
    with_row_menu(
        page,
        &state.nav.page,
        Message::Page,
        ctx.window,
        ctx.lang,
        palette,
    )
    .push(question(state, ctx))
    .into()
}

fn bar_between<'a>(split: Split, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let stops = tab_stops(state, true);
    let bar_with_keys = state.nav.focus.bar(&stops).map(|(bar, ..)| bar);
    handle(
        &state.split,
        split,
        Axis::Columns,
        bar_with_keys == Some(split),
        Message::Split,
        ctx.lang,
        ctx.palette,
    )
}

fn sidebar<'a>(state: &'a State, ctx: ViewCtx<'a>, width: f32) -> Element<'a, Message> {
    let palette = ctx.palette;
    let search = text_field(
        ctx.lang.text(Msg::NotesSearchPlaceholder),
        state.query(),
        FILTER_ID,
        Some(|text| Message::Page(PageMessage::Typed(text))),
        Message::Page(PageMessage::Submitted),
        palette,
    );
    let buttons = row![
        button(
            ctx.lang.text(Msg::NotesNewNote),
            Some(Message::NewNote),
            Tone::Secondary,
            palette,
        ),
        button(
            ctx.lang.text(Msg::NotesNewFolder),
            Some(Message::NewFolder),
            Tone::Secondary,
            palette,
        ),
    ]
    .spacing(spacing::XS);
    let list = match empty_text(state, ctx) {
        Some(text) => container(page_wrapped(text, font_size::BODY, palette.dim_text))
            .padding(spacing::CELL_PADDING_X)
            .into(),
        None if state.searching() => hits(state, ctx),
        None => tree(state, ctx, width),
    };
    titled_area(
        column![search, buttons].spacing(spacing::XS),
        move |area_margin| {
            let list_margin = Padding {
                left: TREE_SIDE,
                right: TREE_SIDE,
                ..area_margin
            };
            scrolling_list(&state.nav.page, list, list_margin, Message::Page)
        },
        AreaKind::Pane,
    )
}

/// What stands in the list instead of rows.
fn empty_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let text = |label| Some(ctx.lang.text(label).to_owned());
    if !state.loaded && state.problem.is_none() {
        return text(Msg::NotesLoading);
    }
    if !state.stops().is_empty() {
        return None;
    }
    if state.problem.is_some() {
        return state.problem.clone();
    }
    if !state.searching() {
        return text(Msg::NotesEmpty);
    }
    let mut said = fill_template(
        ctx.lang.text(Msg::NotesSearchNone),
        &[("{filter}", state.query().trim())],
    );
    if state.notes.iter().any(|note| state.is_locked(note)) {
        said.push('\n');
        said.push_str(ctx.lang.text(Msg::NotesSearchLocked));
    }
    Some(said)
}

fn tree<'a>(state: &'a State, ctx: ViewCtx<'a>, width: f32) -> Element<'a, Message> {
    let cursor = state.cursor();
    let rows = state.rows().into_iter().map(|entry| {
        let mut whole_path = None;
        let label = match &entry.key {
            RowKey::Folder(folder) => folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            RowKey::Files => ctx.lang.text(Msg::NotesFilesGroup).to_owned(),
            RowKey::Note(path) => state
                .note(path)
                .map(|note| match &note.kind {
                    Kind::File { file, .. } => {
                        let below_home = path_below_home(file, ctx.home);
                        let fitted = path_fitted_to_row(&below_home, entry.depth, width);
                        if fitted != below_home {
                            whole_path = Some(below_home);
                        }
                        fitted
                    }
                    Kind::Topic => note.title.clone(),
                })
                .unwrap_or_default(),
        };
        let locked = match &entry.key {
            RowKey::Folder(folder) => state.folder_is_sealed(folder),
            RowKey::Note(path) => is_encrypted_path(path),
            RowKey::Files => false,
        };
        let key = entry.key.clone();
        let has_cursor = cursor.as_ref() == Some(&key);
        let row: Element<'a, Message> = tree_row_with_lock(
            TreeRow {
                depth: entry.depth,
                open: entry.open,
                label,
                chosen: has_cursor,
                dim: entry.key == RowKey::Files,
                lead: None,
                trail: Vec::new(),
                on_press: Message::Pressed(entry.key),
            },
            locked,
            locked.then_some(if state.vault.is_unlocked() {
                Message::Lock
            } else {
                Message::Unlock
            }),
            ctx.palette,
        );
        let row_with_menu = list_row(with_menu(row, key), has_cursor);
        match whole_path {
            Some(path) => ncrs_ui_kit::kit::tooltip(
                row_with_menu,
                path,
                iced::widget::tooltip::Position::Bottom,
                ctx.palette,
            ),
            None => row_with_menu,
        }
    });
    column(rows).into()
}

/// A right press opens the menu of the row.
fn with_menu(row: Element<'_, Message>, key: RowKey) -> Element<'_, Message> {
    mouse_area(row)
        .on_right_press(Message::Page(PageMessage::MenuAt(key)))
        .into()
}

/// The file as the tree lists it: below home with a leading slash, elsewhere
/// in full.
fn path_below_home(file: &Path, home: &Path) -> String {
    match file.strip_prefix(home) {
        Ok(relative) if !relative.as_os_str().is_empty() => {
            format!("/{}", relative.to_string_lossy())
        }
        _ => file.to_string_lossy().into_owned(),
    }
}

/// The path cut in the middle to fit the row, so the file name stays visible
/// where the row is too narrow.
fn path_fitted_to_row(path: &str, depth: usize, width: f32) -> String {
    let room = width - 2.0 * TREE_SIDE - ROW_OVERHEAD - TREE_INDENT * depth as f32;
    format::fit_path_or_name_middle(path, room, font_size::BODY)
}

fn place(note: &Note, ctx: ViewCtx<'_>) -> String {
    match &note.kind {
        Kind::Topic if note.folder.as_os_str().is_empty() => {
            ctx.lang.text(Msg::ActionNotes).to_owned()
        }
        Kind::Topic => note.folder.to_string_lossy().into_owned(),
        Kind::File { file, .. } => format!(
            "{} {}",
            ctx.lang.text(Msg::NotesFilesGroup),
            path_below_home(file, ctx.home)
        ),
    }
}

fn hits<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let cursor = state.cursor();
    let shown = |hit: &'a Hit| Some((hit, state.note(&hit.note)?));
    let rows = state.hits.iter().filter_map(shown).map(|(hit, note)| {
        let key = RowKey::Note(note.path.clone());
        let has_cursor = cursor.as_ref() == Some(&key);
        let row = result_row(
            ResultRow {
                title: note.title.clone(),
                place: place(note, ctx),
                snippet: hit.snippet.clone(),
                chosen: has_cursor,
                on_press: Message::Pressed(key.clone()),
            },
            ctx.palette,
        );
        list_row(with_menu(row, key), has_cursor)
    });
    column(rows).into()
}

fn note_pane<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(note) = state.shown() else {
        return container(page_line(
            ctx.lang.text(Msg::NotesNoneShown),
            font_size::BODY,
            palette.dim_text,
        ))
        .padding(spacing::PAGE_INSET)
        .into();
    };
    if state.is_locked(note) {
        return locked_page(state, note, ctx);
    }
    let meta = match note.modified {
        Some(modified) => format!(
            "{} \u{b7} {}",
            place(note, ctx),
            fill_template(
                ctx.lang.text(Msg::NotesChanged),
                &[(
                    "{time}",
                    &format::time_in(Some(modified), ctx.date_format, ctx.lang),
                )],
            )
        ),
        None => place(note, ctx),
    };
    let titles = column![
        page_heading(&note.title, palette),
        page_line(meta, font_size::SMALL, palette.dim_text),
    ]
    .spacing(spacing::XS);
    let mut head = row![titles, container("").width(Length::Fill)]
        .spacing(spacing::HEAD_GAP)
        .align_y(alignment::Vertical::Center);
    if matches!(note.kind, Kind::File { .. }) {
        head = head.push(button(
            ctx.lang.text(Msg::NotesShowFile),
            Some(Message::ShowFile),
            Tone::Secondary,
            palette,
        ));
    }
    head = head.push(segmented(
        &[
            (
                ctx.lang.text(Msg::NotesModeView),
                Message::SetMode(Mode::View),
            ),
            (
                ctx.lang.text(Msg::NotesModeEdit),
                Message::SetMode(Mode::Edit),
            ),
        ],
        usize::from(state.mode == Mode::Edit),
        true,
        palette,
    ));
    let layout = Layout::of(state, ctx.window.width, ctx.panes);
    let preview_width = preview_width(state, ctx.window.width, ctx.panes);
    titled_area(
        head,
        move |margin| match state.mode {
            Mode::View => rendered(state, palette, margin),
            Mode::Edit => {
                let editor = container(text_area(
                    &state.editor,
                    EDITOR_ID,
                    Message::Edited,
                    palette,
                ))
                .padding(margin)
                .height(Length::Fill);
                if layout.preview_is_shown() {
                    row![
                        editor.width(Length::Fill),
                        bar_between(Split::Preview, state, ctx),
                        container(rendered(state, palette, margin)).width(preview_width),
                    ]
                    .into()
                } else {
                    editor.into()
                }
            }
        },
        AreaKind::Page,
    )
}

/// What stands where an encrypted note would be shown while the key is not in memory.
fn locked_page<'a>(state: &State, note: &'a Note, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let unlock_label = match state.vault.verifier().check() {
        Check::TouchId => Msg::NotesUnlockTouchId,
        Check::WindowsHello => Msg::NotesUnlockWindowsHello,
        Check::Nothing => Msg::NotesUnlock,
    };
    let mut page = column![
        page_heading(&note.title, palette),
        page_line(
            ctx.lang.text(Msg::NotesLockedBody),
            font_size::BODY,
            palette.dim_text
        ),
        button(
            ctx.lang.text(unlock_label),
            Some(Message::Unlock),
            Tone::Primary,
            palette,
        ),
    ]
    .spacing(spacing::SECTION_GAP);
    if let Some(denied) = &state.unlock_denied {
        page = page.push(page_line(
            denied_text(denied, ctx.lang),
            font_size::BODY,
            palette.error,
        ));
    }
    container(page).padding(spacing::PAGE_INSET).into()
}

fn rendered<'a>(state: &'a State, palette: &'a Palette, margin: Padding) -> Element<'a, Message> {
    page_scroll_padded(
        NOTE_ID,
        markdown_view(&state.items, palette, Message::LinkClicked),
        margin,
    )
}
