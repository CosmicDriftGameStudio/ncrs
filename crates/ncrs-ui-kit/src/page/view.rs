//! What a page with a list draws the same everywhere: the scrolling list, the row with the
//! cursor and the menu of that row.

use iced::widget::{container, sensor, stack, Stack};
use iced::{Element, Padding, Size};
use ncrs_i18n::Language;

use crate::key_intercept::key_intercept_pressed;
use crate::kit;
use crate::page::list_page::{ListPage, MenuLabel, PageMessage, RowMenu, FILTER_ID};
use crate::page_scroll::{page_scroll_floating, page_scroll_padded};
use crate::palette::Palette;
use crate::popup_menu::{
    menu_rows_height, popup_at_row, popup_layer, popup_menu_rows, MenuRow, PopupEntry, RightPress,
    POPUP_MENU_WIDTH,
};
use crate::row_scroll::{FOCUSED_ROW_ID, PAGE_ID};
use crate::theme::spacing;

/// Where the menu opens horizontally for a list at the left edge of the page; its height follows
/// the row of the cursor.
const MENU_X: f32 = 280.0;

/// A list further right has its menu at its own rows; near the right edge it stays in the window.
fn menu_x(row_x: f32, window_width: f32) -> f32 {
    // `clamp` would panic in a window narrower than the menu.
    (row_x + MENU_X - spacing::PAGE_INSET)
        .max(MENU_X)
        .min(window_width - POPUP_MENU_WIDTH)
        .max(0.0)
}

/// The rows in the scrollable of `page`, which hears from here how much room it has. The bar
/// floats in the right margin where there is one.
pub fn scrolling_list<'a, K, M>(
    page: &ListPage<K, M>,
    rows: Element<'a, M>,
    margin: Padding,
    heard: fn(PageMessage<K>) -> M,
) -> Element<'a, M>
where
    K: Ord + Clone + Send + 'static,
    M: Clone + 'a,
{
    let scrolling = if margin.right > 0.0 {
        page_scroll_floating(page.list_id(), rows, margin)
    } else {
        page_scroll_padded(page.list_id(), rows, margin)
    };
    with_room(scrolling, heard)
}

/// `scrolling` tells the page how much room it has. For a list whose scrollable is not the one of
/// [`scrolling_list`].
pub fn with_room<'a, K: 'a, M: 'a>(
    scrolling: Element<'a, M>,
    heard: fn(PageMessage<K>) -> M,
) -> Element<'a, M> {
    sensor(scrolling)
        .on_show(move |room| heard(PageMessage::Sized(room)))
        .on_resize(move |room| heard(PageMessage::Sized(room)))
        .into()
}

/// A row or a head; the one with the cursor is what the page scrolls to and opens its menu at.
pub fn list_row<'a, M: 'a>(row: Element<'a, M>, has_cursor: bool) -> Element<'a, M> {
    if has_cursor {
        container(row).id(FOCUSED_ROW_ID).into()
    } else {
        row
    }
}

/// Groups with a line between them, as the menu of the file panels draws them.
fn menu_rows<K, M>(
    menu: &RowMenu<M>,
    heard: fn(PageMessage<K>) -> M,
    lang: Language,
) -> Vec<MenuRow<M>> {
    let mut rows = Vec::new();
    let mut at = 0;
    for group in menu.groups() {
        if !rows.is_empty() {
            rows.push(MenuRow::Separator);
        }
        for item in group {
            let on = |message| item.message.is_some().then(|| heard(message));
            let entry = PopupEntry {
                label: match &item.label {
                    MenuLabel::Fixed(label) => lang.text(*label).to_owned(),
                    MenuLabel::Worded(label) => label.clone(),
                },
                key: Some(item.key.clone()).filter(|key| !key.is_empty()),
                is_selected: at == menu.cursor(),
                on_press: on(PageMessage::MenuPressed(at)),
                on_hover: on(PageMessage::MenuHovered(at)),
            };
            rows.push(if item.is_danger {
                MenuRow::Danger(entry)
            } else {
                MenuRow::Entry(entry)
            });
            at += 1;
        }
    }
    rows
}

/// The filter of a list. A click into it counts as the key that opens it.
pub fn filter_field<'a, K: 'a, M: Clone + 'a>(
    placeholder: &str,
    filter: &str,
    heard: fn(PageMessage<K>) -> M,
    palette: &Palette,
) -> Element<'a, M> {
    let field = kit::text_field(
        placeholder,
        filter,
        FILTER_ID,
        Some(move |typed| heard(PageMessage::Typed(typed))),
        heard(PageMessage::Submitted),
        palette,
    );
    key_intercept_pressed(
        field,
        |_, _, _| None,
        move || heard(PageMessage::FilterPressed),
    )
}

/// The whole page with the menu of its row over it, once the place of the row is known. The page
/// is the first layer also without a menu, so the list keeps its scroll; a dialog is pushed on top.
pub fn with_row_menu<'a, K, M>(
    whole: Element<'a, M>,
    page: &ListPage<K, M>,
    heard: fn(PageMessage<K>) -> M,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Stack<'a, M>
where
    K: Ord + Clone + Send + 'static,
    M: Clone + 'a,
{
    stack![container(whole).id(PAGE_ID)].push(row_menu_layer(page, heard, window, lang, palette))
}

/// Only the menu, for a page whose layers another crate stacks. `None` without a menu or before its
/// row is measured.
pub fn row_menu_layer<'a, K, M>(
    page: &ListPage<K, M>,
    heard: fn(PageMessage<K>) -> M,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, M>>
where
    K: Ord + Clone + Send + 'static,
    M: Clone + 'a,
{
    let menu = page.menu()?;
    let row = menu.row()?;
    let rows = menu_rows(menu, heard, lang);
    let height = menu_rows_height(&rows);
    let origin = popup_at_row(
        row.y,
        row.height,
        window.height,
        menu_x(row.x, window.width),
        height,
    );
    Some(popup_layer(
        popup_menu_rows(rows, POPUP_MENU_WIDTH, origin, palette),
        Some(heard(PageMessage::MenuClosed)),
        RightPress::Dismiss,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 2000.0;

    #[test]
    fn the_menu_of_a_list_at_the_left_edge_keeps_its_place() {
        assert_eq!(menu_x(0.0, WIDE), MENU_X);
        assert_eq!(menu_x(spacing::PAGE_INSET, WIDE), MENU_X);
    }

    #[test]
    fn the_menu_of_a_list_further_right_opens_at_its_rows() {
        assert_eq!(menu_x(900.0, WIDE), 900.0 + MENU_X - spacing::PAGE_INSET);
    }

    #[test]
    fn the_menu_stays_in_the_window_and_starts_at_its_edge_where_that_is_too_narrow() {
        assert_eq!(menu_x(900.0, 1000.0), 1000.0 - POPUP_MENU_WIDTH);
        assert_eq!(menu_x(0.0, POPUP_MENU_WIDTH - 1.0), 0.0);
    }
}
