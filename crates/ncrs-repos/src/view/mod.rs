//! The Repos tab: head, bulk bar, result banner, grouped list, log and status bar.

mod cleanup_pane;
mod cleanup_question;
mod clone;
mod credential;
mod head;
mod list;
mod log;

use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::kit::scrim;
use ncrs_ui_kit::page::list_page::{PageMessage, RowMenu};
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::popup_menu::{
    menu_rows_height, popup_at_row, popup_layer, popup_menu_rows, MenuRow, PopupEntry, RightPress,
    POPUP_MENU_WIDTH,
};
use ncrs_ui_kit::row_scroll::PAGE_ID;
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};
use ncrs_ui_kit::theme::spacing;

use crate::cleanup::Phase;
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::panes::{tab_stops, Area, Layout, Split};
use crate::state::State;
use crate::view::cleanup_question::cleanup_question;

/// Where the menu opens horizontally; its height follows the row of the cursor.
const MENU_X: f32 = 280.0;

/// The title of the tab.
pub fn tab_title(ctx: ViewCtx<'_>) -> String {
    ctx.lang.text(Msg::ReposTitle).to_owned()
}

/// The menu of a row as the menu of the file panels draws it: groups with a line between them,
/// what destroys something last.
fn menu_rows(menu: &RowMenu<Message>, ctx: ViewCtx<'_>) -> Vec<MenuRow<Message>> {
    let mut rows = Vec::new();
    let mut at = 0;
    for group in menu.groups() {
        if !rows.is_empty() {
            rows.push(MenuRow::Separator);
        }
        for item in group {
            let on = |heard| item.message.is_some().then_some(Message::Page(heard));
            let entry = PopupEntry {
                label: ctx.lang.text(item.label).to_owned(),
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

/// The menu under its row, once the place of the row is known.
fn menu_layer<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let menu = state.page.menu()?;
    let row = menu.row()?;
    let rows = menu_rows(menu, ctx);
    let height = menu_rows_height(&rows);
    let origin = popup_at_row(row.y, row.height, ctx.window.height, MENU_X, height);
    Some(popup_layer(
        popup_menu_rows(rows, POPUP_MENU_WIDTH, origin, ctx.palette),
        Some(Message::Page(PageMessage::MenuClosed)),
        RightPress::Dismiss,
    ))
}

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let progress;
    let bar_hint = state.focus.bar(&tab_stops(state)).map(|(_, axis, _)| {
        fill_template(
            ctx.lang.text(match axis {
                Axis::Columns => Msg::SplitterStatus,
                Axis::Rows => Msg::SplitterStatusRows,
            }),
            &[("{escape}", ctx.lang.text(Msg::SplitterEscapeBack))],
        )
    });
    let line = if let Some(failure) = state.failure() {
        PageStatusLine::Failure(failure)
    } else if let Some(hint) = bar_hint.as_deref() {
        PageStatusLine::Hint(hint)
    } else if state.cleanup.is_some() {
        PageStatusLine::Hint(ctx.lang.text(Msg::ReposCleanupHint))
    } else if let Some(run) = state.run().filter(|run| !run.is_finished()) {
        progress = fill_template(
            ctx.lang.text(Msg::ReposRunProgress),
            &[
                ("{done}", &run.done().to_string()),
                ("{total}", &run.targets().len().to_string()),
                ("{running}", &run.running().to_string()),
            ],
        );
        PageStatusLine::Hint(&progress)
    } else if state.run().is_some() {
        PageStatusLine::Hint(ctx.lang.text(Msg::ReposRunHint))
    } else {
        PageStatusLine::Hint(ctx.lang.text(Msg::ReposHint))
    };
    let right = state
        .cleanup
        .as_ref()
        .filter(|cleanup| cleanup.phase == Phase::Ready)
        .map(|cleanup| {
            let (branches, worktrees, _) = cleanup.offered();
            fill_template(
                ctx.lang.text(Msg::ReposCleanupChosen),
                &[
                    ("{chosen}", &cleanup.ticked().0.to_string()),
                    ("{count}", &(branches + worktrees).to_string()),
                ],
            )
        });
    page_status_bar(
        PageStatusBar {
            mode: ctx.lang.text(Msg::ReposMode),
            line,
            right: right.as_deref(),
        },
        DiskWarning::of(ctx.disk_warning, ctx.lang, Message::Ui(Ui::AskWhyDiskFull))
            .map(|warning| warning.with_key(ctx.space_key)),
        ctx.palette,
    )
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let layout = Layout::of(state, ctx.window, ctx.panes);
    let bar_with_keys = state.focus.bar(&tab_stops(state)).map(|(bar, ..)| bar);
    let bar = |split: Split| {
        handle(
            &state.panes,
            split,
            split.axis(),
            bar_with_keys == Some(split),
            Message::PaneSplit,
            ctx.lang,
            palette,
        )
    };
    let mut page = column![
        head::title(state, ctx),
        Space::new().height(spacing::HEAD_GAP),
        head::actions(state, ctx),
    ];
    if let Some(banner) = head::banner(state, ctx) {
        page = page.push(banner);
    }
    page = match &state.cleanup {
        Some(cleanup) => page.push(
            row![
                list::view(state, ctx),
                bar(Split::Cleanup),
                cleanup_pane::view(
                    cleanup,
                    state
                        .panes
                        .size_of(Split::Cleanup, layout.pane(Split::Cleanup)),
                    state.is_area(Area::Cleanup),
                    ctx
                ),
            ]
            .height(Length::Fill),
        ),
        None => page.push(list::view(state, ctx)),
    };
    if let (Some(run), Some(height)) = (state.run(), layout.log_shown()) {
        page = page.push(bar(Split::Log)).push(log::view(run, height, ctx));
    }
    let filled_page = page.width(Length::Fill).height(Length::Fill);
    let full_page = column![filled_page, status_bar(state, ctx)].height(Length::Fill);
    // The page stays the first layer whatever lies over it, so the list keeps
    // its scroll when a menu or a dialog opens.
    let columns_layer = with_split_layer(
        full_page,
        &state.split,
        Message::Split,
        None,
        ctx.lang,
        palette,
    );
    let layered = with_split_layer(
        columns_layer,
        &state.panes,
        Message::PaneSplit,
        None,
        ctx.lang,
        palette,
    );
    let mut layers = stack![container(layered).id(PAGE_ID)];
    if let Some(ask) = &state.credential {
        layers = layers.push(scrim(credential::dialog(ask, ctx)));
    } else if let Some(draft) = state.clone_draft() {
        layers = layers.push(scrim(clone::dialog(draft, ctx)));
    } else if let Some(question) = cleanup_question(state, ctx) {
        layers = layers.push(scrim(question));
    } else if let Some(menu) = menu_layer(state, ctx) {
        layers = layers.push(menu);
    }
    layers.into()
}
