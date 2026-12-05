//! The Platz tab: head with the drive, the actions, the groups with a detail pane, and the
//! dialog, the result or the decide pane over the same page.

mod confirm;
mod decide;
mod decide_detail;
mod decide_foot;
mod decide_head;
mod decide_list;
mod decide_side;
mod decide_text;
mod head;
mod list;
mod log;
mod pane;
mod result;
mod rules;

use iced::widget::{column, stack};
use iced::{Element, Length, Point};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::Group;
use ncrs_ui_kit::kit::scrim;
use ncrs_ui_kit::page_status_bar::{page_status_bar, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::popup_menu::{
    menu_rows_height, popup_layer, popup_menu_rows, popup_under_row, MenuRow, PopupEntry,
    RightPress, RowAnchor, POPUP_MENU_WIDTH,
};
use ncrs_ui_kit::size_row::SIZE_ROW_COMPACT;
use ncrs_ui_kit::theme::{self, size};

use crate::confirm::ConfirmKind;
use crate::ctx::ViewCtx;
use crate::menu::menu_items;
use crate::message::Message;
use crate::rows::Item;
use crate::shortcuts::Shortcut;
use crate::state::State;

/// Where the menu opens horizontally; its height follows the row of the cursor.
const MENU_X: f32 = 280.0;
/// The head with its rule above the list.
const LIST_TOP: f32 = 32.0 + 1.0;
/// The status bar.
const BELOW_LIST: f32 = 22.0;

/// The title of the tab.
pub fn tab_title(ctx: ViewCtx<'_>) -> String {
    ctx.lang.text(Msg::SpaceTabTitle).to_owned()
}

fn menu_rows(state: &State, ctx: ViewCtx<'_>) -> Vec<MenuRow<Message>> {
    let mut rows = Vec::new();
    for (index, item) in menu_items(state).into_iter().enumerate() {
        if item.starts_group && index > 0 {
            rows.push(MenuRow::Separator);
        }
        let label = ctx.keys.label(item.key);
        let entry = PopupEntry {
            label: ctx.lang.text(item.label).to_owned(),
            key: Some(label).filter(|text| !text.is_empty()),
            is_selected: index == state.menu_cursor(),
            on_press: item.enabled.then_some(Message::MenuPicked(item.entry)),
            on_hover: item.enabled.then_some(Message::MenuCursor(index)),
        };
        rows.push(if item.is_danger {
            MenuRow::Danger(entry)
        } else {
            MenuRow::Entry(entry)
        });
    }
    rows
}

/// The menu opens under the row of the cursor, and above it where it would run past the
/// bottom of the window. The row is placed from the scroll of the list.
fn menu_origin(state: &State, ctx: ViewCtx<'_>, height: f32) -> Point {
    let mut content_top = 0.0;
    for item in state.items() {
        let at_cursor = match item {
            Item::Head(_) | Item::Small(_) => false,
            Item::Row(place) => {
                state.rows().get(place).map(|row| row.path.as_path()) == state.menu_path()
            }
        };
        if at_cursor {
            break;
        }
        content_top += match item {
            Item::Head(_) => size::SECTION_HEAD,
            Item::Row(_) | Item::Small(_) => SIZE_ROW_COMPACT,
        };
    }
    popup_under_row(
        RowAnchor {
            window_height: ctx.window.height,
            list_top: if state.in_run_view() {
                LIST_TOP
            } else {
                LIST_TOP + size::SUMMARY_HEAD
            },
            below_list: BELOW_LIST,
            row_height: SIZE_ROW_COMPACT,
            row_offset: content_top,
            scroll: state.list_scroll,
        },
        MENU_X,
        height,
    )
}

fn key_hints(state: &State, ctx: ViewCtx<'_>) -> Vec<(String, Msg)> {
    let own = |shortcut: Shortcut| ctx.keys.label(shortcut);
    if state.decide().is_some() {
        return decide_text::key_hints(ctx);
    }
    if let Some(ask) = state.confirm() {
        let delete_key = match ask.kind {
            ConfirmKind::Worktrees => Shortcut::RemoveWorktrees,
            ConfirmKind::Safe | ConfirmKind::One => Shortcut::DeleteSafe,
        };
        let mut hints = vec![(
            ctx.lang.text(Msg::SpaceKeyNameTab).to_owned(),
            Msg::SpaceKeyNextButton,
        )];
        if ask.offers_worktrees(ctx.store_build) || ask.asks_about_in_use() {
            hints.push((
                ctx.lang.text(Msg::SpaceKeyNameSpace).to_owned(),
                Msg::SpaceKeyCheck,
            ));
        }
        hints.extend([
            ("\u{21b5}".to_owned(), Msg::SpaceKeyFocusedButton),
            (own(delete_key), Msg::SpaceKeyDelete),
            (
                ctx.lang.text(Msg::SpaceKeyNameEscape).to_owned(),
                Msg::SpaceKeyCancel,
            ),
        ]);
        return hints;
    }
    if state.show_rules() {
        return vec![
            ("\u{2191}\u{2193}".to_owned(), Msg::SpaceKeyScroll),
            ("Esc".to_owned(), Msg::SpaceKeyBack),
        ];
    }
    let space_key = ctx.lang.text(Msg::SpaceKeyNameSpace).to_owned();
    if state.result().is_some() {
        let mut hints = vec![
            ("\u{2191}\u{2193}".to_owned(), Msg::SpaceKeyChoose),
            (space_key, Msg::SpaceKeyToggle),
            ("\u{21b5}".to_owned(), Msg::SpaceKeyShowInPanel),
            (own(Shortcut::Retry), Msg::SpaceKeyRetry),
        ];
        // The same conditions as the buttons of the result head.
        let worktrees_ticked = state.open_ticked_count(Group::Worktrees);
        if state.chosen_count() > worktrees_ticked {
            hints.push((own(Shortcut::DeleteSafe), Msg::SpaceKeyDeleteSafe));
        }
        if !ctx.store_build && worktrees_ticked > 0 {
            hints.push((own(Shortcut::RemoveWorktrees), Msg::SpaceKeyRemoveWorktrees));
        }
        hints.extend([("Esc".to_owned(), Msg::SpaceKeyCloseResult)]);
        return hints;
    }
    vec![
        ("\u{2191}\u{2193}".to_owned(), Msg::SpaceKeyChoose),
        (space_key, Msg::SpaceKeyToggle),
        ("\u{2190}/\u{2192}".to_owned(), Msg::SpaceKeyFold),
        ("\u{21b5}".to_owned(), Msg::SpaceKeyDetails),
        (own(Shortcut::DeleteSafe), Msg::SpaceKeyDeleteSafe),
        (own(Shortcut::Filter), Msg::SpaceKeySearch),
    ]
}

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hints = key_hints(state, ctx);
    let labelled: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, msg)| (key.as_str(), ctx.lang.text(*msg)))
        .collect();
    let line = match state.failure() {
        Some(failure) => PageStatusLine::Failure(failure),
        None => PageStatusLine::Keys(&labelled),
    };
    let right = chosen_text(state, ctx).or_else(|| Some(head::status_info(state, ctx)));
    let mode = if state.confirm().is_some() {
        Msg::SpaceStatusConfirm
    } else {
        Msg::SpaceTabTitle
    };
    page_status_bar(
        PageStatusBar {
            mode: ctx.lang.text(mode),
            line,
            right: right.as_deref(),
        },
        None,
        ctx.palette,
    )
}

fn chosen_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    decide_text::chosen_text(state.decide()?, ctx)
}

fn body<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    if let Some(pane) = state.decide() {
        return decide::view(pane, state, ctx);
    }
    if state.show_rules() {
        return rules::view(ctx);
    }
    let mut page = column![
        head::view(state, ctx),
        theme::horizontal_rule(palette.border_inactive),
    ];
    if let Some(running) = state.running() {
        page = page.push(result::running_banner(running, ctx));
    } else if let Some(done) = state.result() {
        page = page.push(result::banner(state, done, ctx));
    } else {
        page = page.push(result::summary(state, ctx));
    }
    page = page.push(list::view(state, ctx));
    if let Some(done) = state.result() {
        page = page.push(log::panel(state, done, ctx));
    }
    page.height(Length::Fill).into()
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let page = column![
        column![body(state, ctx)].height(Length::Fill),
        status_bar(state, ctx)
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    // The page stays the first layer whatever lies over it, so the list keeps its scroll.
    let mut layers = stack![page];
    if let Some(ask) = state.confirm() {
        layers = layers.push(scrim(confirm::dialog(ask, state, ctx)));
    } else if state.menu_open() {
        let rows = menu_rows(state, ctx);
        let origin = menu_origin(state, ctx, menu_rows_height(&rows));
        let menu = popup_menu_rows(rows, POPUP_MENU_WIDTH, origin, ctx.palette);
        layers = layers.push(popup_layer(
            menu,
            Some(Message::CloseMenu),
            RightPress::Dismiss,
        ));
    }
    layers.into()
}

/// What `{ago}` and `{took}` of the measured line are.
pub fn measured_line(state: &State, ctx: ViewCtx<'_>) -> String {
    match state.scan() {
        Some(scan) => fill_template(
            ctx.lang.text(Msg::SpaceMeasured),
            &[("{ago}", &crate::texts::ago_text(ctx.now, scan.measured_at))],
        ),
        None => String::new(),
    }
}
