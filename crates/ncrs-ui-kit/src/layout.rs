//! Layout metrics the kit components and the app share.
use iced::{Point, Size};
use ncrs_core::Column;

use super::theme::{size, spacing};

pub const INITIAL_WINDOW_SIZE: Size = Size::new(1200.0, 760.0);

pub const FKEYBAR_HEIGHT: f32 = size::FKEY_BAR;

pub const COLUMN_HEADER_HEIGHT: f32 = size::COLUMN_HEADER;

pub use ncrs_core::FUNCTION_KEY_COUNT;

/// A row of a file list. Fixed, so the number of visible rows follows from the
/// window height.
pub const ROW_HEIGHT: f32 = 22.0;
/// A hit list row has the name and, below it, the folder.
pub const HIT_LIST_ROW_HEIGHT: f32 = 2.0 * ROW_HEIGHT;
/// A search result of a content search or the index has a third line.
pub const SEARCH_CONTENT_ROW_HEIGHT: f32 = 3.0 * ROW_HEIGHT;

/// The star column, left of the name. Its own button so a click there tags the
/// row instead of moving the cursor.
pub const TAG_COLUMN_WIDTH: f32 = 22.0;

/// The feature list on the left of the settings tab.
pub const SETTINGS_NAV_WIDTH: f32 = 232.0;
/// The page of the settings tab does not grow wider than this.
pub const SETTINGS_PAGE_MAX_WIDTH: f32 = 760.0;
/// The page Einsortieren, whose rows have several columns.
pub const SETTINGS_WIDE_PAGE_MAX_WIDTH: f32 = 1500.0;
/// Control column of a setting whose control is a row of options.
pub const SETTINGS_WIDE_CONTROL_WIDTH: f32 = 460.0;

pub const SIZE_COLUMN_WIDTH: f32 = 90.0;
pub const DATE_COLUMN_WIDTH: f32 = 150.0;
/// The symbol column: the 16 px symbol and the gap to the next column.
pub const ICON_COLUMN_WIDTH: f32 = 24.0;
pub const FILE_ICON_SIZE: f32 = 16.0;
/// The strip over the edge of a title that resizes the column; the titles
/// lie against each other, so it is narrower than the gap of the other lists.
pub const COLUMN_GRIP_WIDTH: f32 = 6.0;
/// The line in the accent color where a dragged title would land.
pub const COLUMN_DROP_LINE_WIDTH: f32 = 2.0;

/// The width a column has until the user drags it. The name column has none:
/// it takes what the others leave.
pub fn standard_column_width(column: Column) -> f32 {
    match column {
        Column::Icon => ICON_COLUMN_WIDTH,
        Column::Name => 0.0,
        Column::Size => SIZE_COLUMN_WIDTH,
        Column::Modified | Column::Created | Column::Accessed => DATE_COLUMN_WIDTH,
        Column::Type => 110.0,
        Column::Extension => 80.0,
        Column::Permissions | Column::Owner | Column::Group => 100.0,
        Column::LinkTarget => 200.0,
    }
}
/// The Hermes status column, after the date: an icon for a file, a summary
/// of icons and counts for a folder.
pub const HERMES_COLUMN_WIDTH: f32 = 124.0;

/// Space between the date and the Hermes column.
pub const HERMES_CELL_GAP: f32 = 12.0;

/// Vertical space the panel chrome occupies: everything above and below the
/// file rows.
///
/// Single source of truth. The view functions use the same constants when they
/// lay out, and the visible rows use this sum, so a change to any of them moves
/// both sides together. Adding a header without adding it here would silently
/// shorten the list.
pub const CHROME: f32 =
    size::STATUS_BAR + FKEYBAR_HEIGHT + size::COMMAND_LINE + size::TITLE_BAR + size::COLUMN_HEADER;

/// One row of the search form: a field, a choice, the filters or the summary line.
pub const SEARCH_FORM_ROW_HEIGHT: f32 = 28.0;
/// The padding above and below the search form.
pub const SEARCH_FORM_PADDING: f32 = 2.0;
/// The room the sentence on the content toggles has in the opened part: three lines.
pub const SEARCH_LEGEND_NOTE_HEIGHT: f32 = 48.0;
/// The room the note on the index has in the opened part: two lines.
pub const SEARCH_INDEX_NOTE_HEIGHT: f32 = 32.0;

/// How much of the filters that are used rarely (recipient, account, mailbox,
/// exclude) the search form shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMore {
    Folded,
    /// Open; `mails` while mails are searched, which adds account and mailbox.
    Open {
        mails: bool,
    },
}

/// What the open part adds to the form: the explanation of the content
/// toggles while the text in files is asked, recipient, account and mailbox
/// while mails are searched, exclude and the note on the index.
pub fn search_more_height(in_files: bool, mails: bool) -> f32 {
    let mut parts = vec![
        SEARCH_FORM_ROW_HEIGHT,
        SEARCH_FORM_ROW_HEIGHT,
        SEARCH_INDEX_NOTE_HEIGHT,
    ];
    if in_files {
        parts.push(SEARCH_FORM_ROW_HEIGHT + spacing::XS + SEARCH_LEGEND_NOTE_HEIGHT);
    }
    if mails {
        parts.push(SEARCH_FORM_ROW_HEIGHT);
    }
    let gaps = (parts.len() - 1) as f32 * spacing::XS;
    parts.iter().sum::<f32>() + gaps + 2.0 * SEARCH_FORM_PADDING + spacing::XS
}

/// The height of the search header. Names, folder and the box for the text in
/// files come first, with the field of that text while it is asked. Without
/// filters the exclude field and the summary line follow; with them the
/// origin, the filter row, the bar of the filters used rarely (and what it
/// has opened) and the summary line.
pub fn search_header_height(filtered: bool, in_files: bool, more: SearchMore) -> f32 {
    let after_fields = if filtered { 3 } else { 1 };
    let rows = 3 + usize::from(in_files) + after_fields + 1;
    let gaps = (rows - 1) as f32 * spacing::XS;
    let folded = rows as f32 * SEARCH_FORM_ROW_HEIGHT + gaps + 2.0 * SEARCH_FORM_PADDING;
    match more {
        SearchMore::Open { mails } if filtered => folded + search_more_height(in_files, mails),
        SearchMore::Open { .. } | SearchMore::Folded => folded,
    }
}

/// Rows of a hit list that fit where `normal_rows` folder rows fit.
pub fn hit_list_rows(normal_rows: usize) -> usize {
    normal_rows.div_euclid(2).max(1)
}

/// Number of result rows of `row_height` that fit into the search view: the
/// panel's room, less the difference between the search header and the column
/// header.
///
/// `bar_height` is the favourites bar's height while it is shown, else 0; it is
/// not part of `CHROME` because the bar comes and goes.
pub fn search_visible_rows(
    window: Size,
    bar_height: f32,
    filtered: bool,
    in_files: bool,
    row_height: f32,
) -> usize {
    search_visible_rows_with(
        window,
        bar_height,
        filtered,
        in_files,
        SearchMore::Folded,
        row_height,
    )
}

/// [`search_visible_rows`] for a form whose filters used rarely are `more`.
pub fn search_visible_rows_with(
    window: Size,
    bar_height: f32,
    filtered: bool,
    in_files: bool,
    more: SearchMore,
    row_height: f32,
) -> usize {
    let header = search_header_height(filtered, in_files, more);
    let rows = ((window.height - CHROME - bar_height - header) / row_height).floor();
    (rows as isize).max(1) as usize
}

pub const MENU_ITEM_HEIGHT: f32 = 24.0;
pub const MENU_WIDTH: f32 = 300.0;
/// A menu whose entries carry a grey note beside the label.
pub const MENU_WIDTH_WITH_NOTES: f32 = 400.0;
/// The Hermes submenu has labels with a note and a key.
pub const MENU_SUB_WIDTH: f32 = 520.0;
pub const MENU_SEPARATOR_HEIGHT: f32 = 7.0;
pub const MENU_PADDING: f32 = 4.0;

/// Where a span of `length` starts so it stays within `0..limit`: at `anchor`,
/// or ending there when it would not fit.
pub fn place(anchor: f32, length: f32, limit: f32) -> f32 {
    let start = if anchor + length > limit {
        anchor - length
    } else {
        anchor
    };
    start.min(limit - length).max(0.0)
}

/// Where the context menu opens for the cursor row of a panel when it is
/// opened from the keyboard: just below the row, a little into the name column.
///
/// `panel_left` is where the panel starts in the window; `row_in_view` is the
/// row's position counted from the first visible row.
pub fn cursor_row_anchor(
    panel_left: f32,
    row_in_view: usize,
    row_height: f32,
    bar_height: f32,
) -> Point {
    let rows_top = size::TITLE_BAR + bar_height + COLUMN_HEADER_HEIGHT;
    Point::new(
        panel_left + 3.0 * TAG_COLUMN_WIDTH,
        rows_top + (row_in_view + 1) as f32 * row_height,
    )
}

#[cfg(test)]
mod anchor_tests {
    use super::*;

    #[test]
    fn the_anchor_follows_the_left_edge_of_the_panel_it_is_given() {
        let left = cursor_row_anchor(0.0, 1, 20.0, 0.0);
        let right = cursor_row_anchor(900.0, 1, 20.0, 0.0);
        assert_eq!(right.x - left.x, 900.0);
        assert_eq!(right.y, left.y);
    }

    #[test]
    fn the_favourites_bar_pushes_the_anchor_down() {
        let without = cursor_row_anchor(0.0, 0, 20.0, 0.0);
        let with = cursor_row_anchor(0.0, 0, 20.0, 30.0);
        assert_eq!(with.y, without.y + 30.0);
    }
}
