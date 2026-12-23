//! What a page with a list draws the same everywhere: the scrolling list, the row with the
//! cursor and the menu of that row.

use iced::widget::{container, sensor, stack, Stack};
use iced::{Element, Padding, Size};
use ncrs_i18n::Language;

use crate::page::list_page::{ListPage, PageMessage, RowMenu};
use crate::page_scroll::{page_scroll_floating, page_scroll_padded};
use crate::palette::Palette;
use crate::popup_menu::{
    menu_rows_height, popup_at_row, popup_layer, popup_menu_rows, MenuRow, PopupEntry, RightPress,
    POPUP_MENU_WIDTH,
};
use crate::row_scroll::{FOCUSED_ROW_ID, PAGE_ID};

/// Where the menu opens horizontally; its height follows the row of the cursor.
const MENU_X: f32 = 280.0;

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
                label: lang.text(item.label).to_owned(),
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
    let layers = stack![container(whole).id(PAGE_ID)];
    let Some((menu, row)) = page.menu().and_then(|menu| Some((menu, menu.row()?))) else {
        return layers;
    };
    let rows = menu_rows(menu, heard, lang);
    let height = menu_rows_height(&rows);
    let origin = popup_at_row(row.y, row.height, window.height, MENU_X, height);
    layers.push(popup_layer(
        popup_menu_rows(rows, POPUP_MENU_WIDTH, origin, palette),
        Some(heard(PageMessage::MenuClosed)),
        RightPress::Dismiss,
    ))
}
