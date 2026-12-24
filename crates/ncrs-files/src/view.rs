//! The view of a file panel: a pure function of [`PanelState`]. The component
//! owns no state; it lives in the app state and is only mutated by `update`.

use iced::widget::{column, container, mouse_area, Column, Row};
use iced::{Element, Length, Padding};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{file_row, tag_star, RowClick, RowExtras, SizeProgress};
use ncrs_ui_kit::git_mark::{git_legend, GitCell};
use ncrs_ui_kit::kit::panel_frame;
use ncrs_ui_kit::layout::TAG_COLUMN_WIDTH;
use ncrs_ui_kit::page_text::page_wrapped;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::panel_footer::panel_footer;
use ncrs_ui_kit::panel_footer_mail::panel_footer_mail;
use ncrs_ui_kit::rename_row::{rename_row, RenameRow};

use crate::ctx::ViewCtx;
use crate::mail_origin::footer_with_mail;
use crate::message::PanelMessage;
use crate::panel::PanelState;
use crate::panel_totals::{footer_text, panel_totals};
use crate::special_folders::special_folder_of;
use ncrs_ui_kit::column_header::{
    column_header, ColumnLayout, HeaderDrag, HeaderEvents, TrailingColumn,
};
use ncrs_ui_kit::splitter::{column_size_layer, with_layer};
use ncrs_ui_kit::theme::{font_size, spacing};

/// Renders one panel.
///
/// A row is one clickable thing with several meanings, so it sends one message
/// with what the click did. A right click sends [`PanelMessage::RowContext`].
pub fn view<'a>(state: &'a PanelState, ctx: ViewCtx<'a>) -> Element<'a, PanelMessage> {
    let side = ctx.side;
    let lang = ctx.lang;
    let palette = &ctx.palette;
    let compare_marks = ctx.compare_marks;
    let hermes_cell = ctx
        .hermes_cell
        .as_deref()
        .filter(|_| compare_marks.is_none());
    let trailing = if compare_marks.is_some() {
        TrailingColumn::Compare
    } else if hermes_cell.is_some() {
        TrailingColumn::Hermes
    } else {
        TrailingColumn::None
    };
    let layout = ctx
        .columns
        .layout(side, lang)
        .with_git(state.git.shows_column())
        .with_drag(ctx.header_drag);
    let on_row_click = move |index, click| match click {
        RowClick::Open => PanelMessage::RowActivated {
            side,
            index,
            name: state
                .entries
                .get(index)
                .map(|entry| entry.name.clone())
                .unwrap_or_default(),
        },
        RowClick::Tag | RowClick::Cursor => PanelMessage::RowClicked {
            side,
            index,
            on_tag: click == RowClick::Tag,
        },
    };
    let rows = state
        .entries
        .iter()
        .enumerate()
        .skip(state.scroll_offset)
        .take(state.rows_in_view(ctx.visible_rows))
        .map(|(index, entry)| {
            let mark = state
                .selection
                .state_of(index, &state.entries, state.selected);
            // Two targets per row, as in classic dual-panel file managers: the star itself toggles the tag,
            // the rest of the row moves the cursor. iced gives a button one
            // message and no click position, so the star has to be its own
            // button rather than a region of the row button.
            let row = Row::new().push(tag_star(
                mark,
                ctx.is_active,
                palette,
                state.row_height(),
                on_row_click(index, RowClick::Tag),
            ));
            if let Some(rename) = state
                .rename
                .as_ref()
                .filter(|rename| rename.path == entry.path)
            {
                return rename_row(
                    RenameRow {
                        entry,
                        draft: &rename.draft,
                        error: rename.error.as_deref(),
                        busy: rename.busy,
                        height: state.row_height(),
                        columns: layout,
                        special: special_folder_of(ctx.special_folders, &entry.path)
                            .filter(|_| entry.is_dir),
                        on_input: PanelMessage::RenameInput,
                        on_submit: PanelMessage::RenameSubmit,
                    },
                    palette,
                );
            }
            // A button takes only the left button, so the right press reaches
            // the area around it.
            mouse_area(file_row(
                entry,
                mark,
                ctx.is_active,
                palette,
                |click| on_row_click(index, click),
                row,
                RowExtras {
                    columns: layout,
                    special: special_folder_of(ctx.special_folders, &entry.path)
                        .filter(|_| entry.is_dir),
                    third_line: None,
                    has_note: ctx.noted.contains(&entry.path),
                    git: git_cell_of(state, &entry.name),
                    size_progress: ctx
                        .size_run
                        .filter(|_| entry.is_dir && !entry.is_parent)
                        .map_or(SizeProgress::Idle, |run| {
                            run.progress_of(&state.path, &entry.path)
                        }),
                    hermes: hermes_cell.map(|cell| cell(entry)),
                    compare: compare_marks.map_or(CompareCell::Off, |marks| {
                        marks
                            .get(&entry.name)
                            .map_or(CompareCell::Blank, |found| CompareCell::Mark(*found))
                    }),
                    hit_scope: state
                        .hit_list
                        .as_ref()
                        .map(|list| (list.scope.as_path(), state.row_height())),
                },
            ))
            .on_right_press(PanelMessage::RowContext { side, index })
            .into()
        });

    // The wheel belongs to the panel under the pointer. The rows are drawn from
    // the window `scroll_offset` selects, not by a `scrollable`, so the panel
    // has to ask for the wheel itself.
    let size_label = match ctx.header_drag {
        Some(HeaderDrag::Resize {
            width,
            pointer_x: Some(pointer_x),
            ..
        }) => Some(column_size_layer(width, pointer_x, lang, palette)),
        _ => None,
    };
    let panel = panel_frame(
        column![
            column_header(
                palette,
                layout,
                Some(state.sort),
                trailing,
                ctx.header_drag,
                Some(HeaderEvents {
                    on_press: Box::new(move |column| PanelMessage::HeaderPressed { side, column }),
                    on_resize: Box::new(move |column| PanelMessage::HeaderResizePressed {
                        side,
                        column
                    }),
                    on_reset: Box::new(PanelMessage::HeaderResetWidth),
                    on_grip_hover: Box::new(move |column| PanelMessage::HeaderGripHover {
                        side,
                        column
                    }),
                    hovered: state.grip_hovered,
                    on_context: PanelMessage::HeaderContext(side),
                }),
            ),
            Column::with_children(rows)
                .extend(empty_text(state, lang).map(|said| empty_line(said, layout, palette)))
                .height(Length::Fill)
                .clip(true),
            footer_of(state, &ctx),
        ]
        .extend(git_legend_of(state, lang, palette)),
        palette,
    );
    mouse_area(with_layer(panel, size_label))
        .on_scroll(move |delta| PanelMessage::PanelScrolled { side, delta })
        .on_enter(PanelMessage::PanelEntered(side))
        .on_exit(PanelMessage::PanelExited(side))
        .into()
}

/// What a panel without a single file says; `None` while there is one, or before the first read.
fn empty_text(state: &PanelState, lang: Language) -> Option<String> {
    if state.entries.iter().any(|entry| !entry.is_parent) {
        return None;
    }
    let said = if state.entries.is_empty() && state.loading {
        Msg::StatusLoading
    } else if state.error.is_some() {
        Msg::PanelEmptyFailed
    } else if !state.compare_hidden.is_empty() {
        return Some(fill_template(
            lang.text(Msg::PanelEmptySame),
            &[("{switch}", lang.text(Msg::CompareOnlyDifferences))],
        ));
    } else if state.is_hit_list() {
        Msg::PanelEmptyHits
    } else if state.request_id == 0 {
        return None;
    } else {
        Msg::PanelEmptyFolder
    };
    Some(lang.text(said).to_owned())
}

/// `said` under the rows, starting where the names start.
fn empty_line<'a>(
    said: String,
    layout: ColumnLayout<'_>,
    palette: &Palette,
) -> Element<'a, PanelMessage> {
    let before_the_name: f32 = layout
        .shown()
        .take_while(|column| *column != ncrs_core::Column::Name)
        .map(|column| layout.width_of(column))
        .sum();
    container(page_wrapped(said, font_size::BODY, palette.dim_text))
        .padding(Padding {
            top: spacing::M,
            right: spacing::L,
            bottom: 0.0,
            left: spacing::CELL_PADDING_X + TAG_COLUMN_WIDTH + before_the_name,
        })
        .into()
}

/// The line under the rows: the counts, or, where the file under the cursor has a mail or a
/// filing to tell, that first and the counts at the right.
fn footer_of<'a>(state: &PanelState, ctx: &ViewCtx<'a>) -> Element<'a, PanelMessage> {
    let (lang, palette) = (ctx.lang, &ctx.palette);
    let counts = footer_text(&panel_totals(state), lang);
    let Some(origin) = ctx.mail_origin else {
        return panel_footer(counts, palette);
    };
    let (word, detail) = footer_with_mail(origin, palette, ctx.today, lang);
    // The sentence of a file sent by mail is the longest line of the footer; it takes the room of
    // the counts instead of being cut before its account.
    let counts_shown = if origin.sent.is_some() {
        String::new()
    } else {
        counts
    };
    panel_footer_mail(
        word,
        detail,
        origin
            .filed
            .as_ref()
            .is_some_and(|filed| filed.rule.is_some())
            .then(|| (lang.text(Msg::PanelWrongFiled), PanelMessage::WrongFiled)),
        counts_shown,
        palette,
    )
}

/// What the Git column of a row says about git.
fn git_cell_of(state: &PanelState, name: &std::ffi::OsString) -> GitCell {
    GitCell {
        mark: state.git.mark_of(name),
    }
}

/// The line under the panel that explains its Git column, if it has one.
fn git_legend_of<'a>(
    state: &PanelState,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, PanelMessage>> {
    if state.git.in_repository() {
        Some(git_legend(
            lang.text(Msg::GitLegendStates).to_owned(),
            false,
            palette,
        ))
    } else if state.git.holds_repositories() {
        Some(git_legend(
            lang.text(Msg::GitLegendRepositories).to_owned(),
            true,
            palette,
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use iced::Size;
    use iced_test::Simulator;
    use ncrs_core::{EntryDetails, FileEntry, PanelSide};
    use ncrs_fs::ReadError;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use super::*;
    use crate::ctx::ColumnSettings;
    use crate::hit_list::HitList;

    const ROWS: usize = 20;

    fn entry(name: &str) -> FileEntry {
        let is_parent = name == "..";
        FileEntry {
            name: OsString::from(name),
            path: PathBuf::from("/work").join(name),
            is_dir: is_parent,
            is_symlink: false,
            is_parent,
            size: 0,
            modified: None,
            folder_size: None,
            details: EntryDetails::default(),
        }
    }

    /// A panel whose read of `/work` brought `names` and `error`.
    fn read(names: &[&str], error: Option<ReadError>) -> PanelState {
        let mut state = PanelState::new(PathBuf::from("/work"));
        state.begin_load();
        let entries = names.iter().copied().map(entry).collect();
        state.apply_listing(PathBuf::from("/work"), entries, error, None, ROWS);
        state
    }

    fn hits() -> PanelState {
        let mut state = read(&["..", "a.txt"], None);
        state.begin_hit_list(HitList {
            query: "a".to_owned(),
            scope: PathBuf::from("/work"),
            return_to: PathBuf::from("/work"),
        });
        state
    }

    fn said(state: &PanelState) -> Option<String> {
        empty_text(state, Language::English)
    }

    #[test]
    fn a_panel_without_rows_says_that_it_is_reading() {
        let mut state = PanelState::new(PathBuf::from("/work"));
        state.begin_load();
        let reading = Language::English.text(Msg::StatusLoading);
        assert_eq!(said(&state).as_deref(), Some(reading));
        assert_eq!(said(&hits()).as_deref(), Some(reading));
    }

    #[test]
    fn the_old_rows_never_give_way_to_the_reading_text() {
        let mut state = read(&["..", "a.txt"], None);
        state.begin_load();
        assert_eq!(said(&state), None);
        let mut empty = read(&[".."], None);
        let before = said(&empty);
        empty.begin_load();
        assert_eq!(said(&empty), before);
    }

    #[test]
    fn a_folder_that_could_not_be_read_sends_to_the_status_bar() {
        let error = ReadError::AccessBlocked {
            reason: "Operation not permitted".to_owned(),
        };
        assert_eq!(
            said(&read(&[".."], Some(error))).as_deref(),
            Some("Nothing can be shown here. The status bar says why.")
        );
    }

    #[test]
    fn a_folder_without_differences_names_the_switch_that_hides_the_rest() {
        let mut state = read(&["..", "a.txt"], None);
        state.hide_rows_except(|_| false, ROWS);
        assert_eq!(
            said(&state).as_deref(),
            Some(
                "Nothing differs here. Without the tick at \"Only differences\" you see everything."
            )
        );
    }

    #[test]
    fn a_hit_list_whose_files_are_gone_names_the_way_back() {
        let mut state = hits();
        state.apply_hit_entries(Vec::new(), ROWS);
        assert_eq!(
            said(&state).as_deref(),
            Some("None of the hits are left here. Esc goes back to the search.")
        );
    }

    #[test]
    fn a_panel_that_never_read_says_nothing() {
        assert_eq!(said(&PanelState::new(PathBuf::from("/work"))), None);
    }

    #[test]
    fn an_empty_folder_says_so() {
        let empty = Some("This folder is empty.");
        assert_eq!(said(&read(&[".."], None)).as_deref(), empty);
        assert_eq!(said(&read(&[], None)).as_deref(), empty);
    }

    #[test]
    fn one_file_is_enough_to_say_nothing() {
        assert_eq!(said(&read(&["..", "a.txt"], None)), None);
        let error = ReadError::AccessBlocked {
            reason: "Operation not permitted".to_owned(),
        };
        assert_eq!(said(&read(&["a.txt"], Some(error))), None);
    }

    #[test]
    fn the_line_of_an_empty_folder_starts_under_the_names() {
        let state = read(&[".."], None);
        let noted = std::collections::HashSet::new();
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            Size::new(720.0, 200.0),
            view(
                &state,
                ViewCtx {
                    side: PanelSide::Left,
                    lang: Language::German,
                    palette: ThemePreset::Dracula.palette(),
                    is_active: true,
                    visible_rows: 6,
                    compare_marks: None,
                    hermes_cell: None,
                    columns: ColumnSettings::STANDARD,
                    special_folders: &[],
                    noted: &noted,
                    header_drag: None,
                    size_run: None,
                    mail_origin: None,
                    today: std::time::UNIX_EPOCH,
                },
            ),
        );
        let matches = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image("tests/snapshots/panel-empty-folder.png")
            .unwrap();
        assert!(matches, "the empty panel differs from its image");
    }
}
