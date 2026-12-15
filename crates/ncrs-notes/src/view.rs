//! The notes tab: tree or search hits on the left, the note on the right.

use std::path::Path;

use iced::widget::{column, container, mouse_area, row};
use iced::{alignment, Element, Length, Padding, Point};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::kit::{button, segmented, text_area, text_field, Tone};
use ncrs_ui_kit::markdown_view::markdown_view;
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::page_text::{page_heading, page_line};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::popup_menu::{popup_layer, popup_menu, PopupEntry, RightPress};
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};
use ncrs_ui_kit::theme::{font_size, size, spacing};
use ncrs_ui_kit::titled_area::{titled_area, AreaKind};
use ncrs_ui_kit::tree_list::{
    result_row, tree_row_with_lock, ResultRow, TreeRow, ROW_OVERHEAD, TREE_INDENT,
};
use ncrs_user_verify::Check;

use crate::crypt::is_encrypted_path;
use crate::ctx::ViewCtx;
use crate::manage::menu_entries;
use crate::manage_view::question;
use crate::message::{Message, Mode};
use crate::panes::{preview_width, sidebar_width, Focus, Layout, Split};
use crate::secure::denied_text;
use crate::state::State;
use crate::store::{Kind, Note};
use crate::tree::RowKey;

/// Where the first row of the sidebar tree starts below the notes tab: the
/// edge of the pane, the search field, the buttons and the head gap. Measured
/// from the drawn page, as the layout is made of widgets, not of numbers.
pub const SIDEBAR_ROWS_TOP: f32 = 75.0;

/// The ids of the fields, for the focus tasks.
pub const SEARCH_ID: &str = "notes-search";
pub const EDITOR_ID: &str = "notes-editor";
pub const RENAME_ID: &str = "notes-rename";
const TREE_ID: &str = "notes-tree";
const NOTE_ID: &str = "notes-note";

/// The margin the tree keeps at its sides: the rows bring `CELL_PADDING_X` of their own, so the
/// fold mark stands where the search field starts.
const TREE_SIDE: f32 = spacing::PANE_INSET - spacing::CELL_PADDING_X;

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>, new_note_key: &str) -> Element<'a, Message> {
    let palette = ctx.palette;
    let hint = match (state.searching(), state.editing()) {
        _ if state.focus != Focus::Tree => fill_template(
            ctx.lang.text(Msg::SplitterStatus),
            &[(
                "{escape}",
                ctx.lang.text(if state.editing() {
                    Msg::SplitterEscapeText
                } else {
                    Msg::SplitterEscapeBack
                }),
            )],
        ),
        (_, true) => ctx.lang.text(Msg::NotesStatusEdit).to_owned(),
        (true, false) => ctx.lang.text(Msg::NotesStatusSearch).to_owned(),
        (false, false) => fill_template(
            ctx.lang.text(Msg::NotesStatusView),
            &[("{key}", new_note_key)],
        ),
    };
    let line = state
        .problem
        .as_deref()
        .map_or(PageStatusLine::Hint(&hint), PageStatusLine::Failure);
    let bar = PageStatusBar {
        mode: ctx.lang.text(Msg::ActionNotes),
        line,
        right: None,
    };
    let list_width = sidebar_width(state, ctx.window.width, ctx.panes);
    let body = row![
        container(sidebar(state, ctx, list_width)).width(list_width),
        bar_between(Split::Sidebar, state, ctx),
        container(note_pane(state, ctx)).width(Length::Fill),
    ]
    .height(Length::Fill);
    let page: Element<'a, Message> = column![
        body,
        page_status_bar(
            bar,
            DiskWarning::of(ctx.disk_warning, ctx.lang, Message::AskWhyDiskFull)
                .map(|warning| warning.with_key(ctx.space_key)),
            palette
        )
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into();
    with_split_layer(
        page,
        &state.split,
        Message::Split,
        question(state, ctx).or_else(|| context_menu(state, ctx)),
        ctx.lang,
        palette,
    )
}

fn bar_between<'a>(split: Split, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    handle(
        &state.split,
        split,
        Axis::Columns,
        state.focus == Focus::Bar(split),
        Message::Split,
        ctx.lang,
        ctx.palette,
    )
}

/// The menu of the row that was pressed with the right button or the menu
/// key: rename, move, delete, encrypt or decrypt it, and lock everything now.
fn context_menu<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let key = state.menu.clone()?;
    state
        .rows()
        .iter()
        .any(|entry| entry.key == key)
        .then_some(())?;
    let entries: Vec<PopupEntry<Message>> = menu_entries(state, &key)
        .into_iter()
        .enumerate()
        .map(|(index, (label, on_press))| PopupEntry {
            label: ctx.lang.text(label).to_owned(),
            key: None,
            is_selected: state.menu_cursor == Some(index),
            on_press: Some(on_press),
            on_hover: None,
        })
        .collect();
    // The pointer is a position in the window; the tab starts below the title bar.
    let origin = Point::new(state.menu_pointer.x, state.menu_pointer.y - size::TITLE_BAR);
    Some(popup_layer(
        popup_menu(entries, origin, ctx.palette),
        Some(Message::CloseMenu),
        RightPress::Dismiss,
    ))
}

fn sidebar<'a>(state: &'a State, ctx: ViewCtx<'a>, width: f32) -> Element<'a, Message> {
    let palette = ctx.palette;
    let search = text_field(
        ctx.lang.text(Msg::NotesSearchPlaceholder),
        &state.query,
        SEARCH_ID,
        Some(Message::SearchChanged),
        Message::SearchSubmit,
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
    let list = if state.searching() {
        hits(state, ctx)
    } else {
        tree(state, ctx, width)
    };
    titled_area(
        column![search, buttons].spacing(spacing::XS),
        move |area_margin| {
            let list_margin = Padding {
                left: TREE_SIDE,
                right: TREE_SIDE,
                ..area_margin
            };
            page_scroll_padded(TREE_ID, list, list_margin)
        },
        AreaKind::Pane,
    )
}

fn tree<'a>(state: &'a State, ctx: ViewCtx<'a>, width: f32) -> Element<'a, Message> {
    let empty_hint = match (state.loaded, state.rows().is_empty()) {
        (false, _) => Some(Msg::NotesLoading),
        (true, true) => Some(Msg::NotesEmpty),
        (true, false) => None,
    };
    if let Some(hint) = empty_hint {
        return container(page_line(
            ctx.lang.text(hint),
            font_size::BODY,
            ctx.palette.dim_text,
        ))
        .padding(spacing::CELL_PADDING_X)
        .into();
    }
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
        let row: Element<'a, Message> = tree_row_with_lock(
            TreeRow {
                depth: entry.depth,
                open: entry.open,
                label,
                chosen: state.cursor.as_ref() == Some(&entry.key),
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
        let row_with_menu = Element::from(mouse_area(row).on_right_press(Message::OpenMenu(key)));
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
    if state.hits.is_empty() {
        return container(page_line(
            ctx.lang.text(Msg::NotesSearchNone),
            font_size::BODY,
            ctx.palette.dim_text,
        ))
        .padding(spacing::CELL_PADDING_X)
        .into();
    }
    let rows = state
        .hits
        .iter()
        .enumerate()
        .filter_map(|(index, hit)| Some((index, hit, state.note(&hit.note)?)))
        .map(|(index, hit, note)| {
            result_row(
                ResultRow {
                    title: note.title.clone(),
                    place: place(note, ctx),
                    snippet: hit.snippet.clone(),
                    chosen: index == state.hit_cursor,
                    on_press: Message::HitPressed(index),
                },
                ctx.palette,
            )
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
