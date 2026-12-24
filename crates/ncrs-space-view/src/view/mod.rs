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

use iced::widget::{column, container, Stack};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::Group;
use ncrs_ui_kit::format::menu_key_label;
use ncrs_ui_kit::kit::scrim;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{ListPage, PageMessage};
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page::view::with_row_menu;
use ncrs_ui_kit::page_status_bar::{page_status_bar, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::splitter::{handle, with_split_layer};

use crate::confirm::{ConfirmKind, ConfirmState};
use crate::ctx::ViewCtx;
use crate::decide::{DecideArea, DecideKey};
use crate::message::Message;
use crate::panes::{tab_stops, Split};
use crate::rows::{DisplayRow, SpaceStop};
use crate::shortcuts::Shortcut;
use crate::state::State;

const ENTER: &str = "\u{21b5}";

/// The bar of `split`, with the keyboard focus drawn when it has the keys.
fn bar_between<'a>(split: Split, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let in_focus = state.focus.bar(&tab_stops(state)).map(|(bar, ..)| bar);
    handle(
        &state.split,
        split,
        split.axis(),
        in_focus == Some(split),
        Message::Split,
        ctx.lang,
        ctx.palette,
    )
}

/// The title of the tab.
pub fn tab_title(ctx: ViewCtx<'_>) -> String {
    ctx.lang.text(Msg::SpaceTabTitle).to_owned()
}

fn question_keys(ask: &ConfirmState, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let name = |msg: Msg| ctx.lang.text(msg).to_owned();
    let delete_key = match ask.kind {
        ConfirmKind::Worktrees => Shortcut::RemoveWorktrees,
        ConfirmKind::Safe | ConfirmKind::One => Shortcut::DeleteSafe,
    };
    let mut hints = vec![(name(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextButton)];
    if ask.offers_worktrees(ctx.store_build) || ask.asks_about_in_use() {
        hints.push((name(Msg::SpaceKeyNameSpace), Msg::SpaceKeyCheck));
    }
    hints.extend([
        (ENTER.to_owned(), Msg::SpaceKeyFocusedButton),
        (ctx.keys.label(delete_key), Msg::SpaceKeyDelete),
        (name(Msg::SpaceKeyNameEscape), Msg::SpaceKeyCancel),
    ]);
    hints
}

/// What Escape does next: it closes a view, ends what goes on, clears the filter or closes the tab.
fn escape_word(state: &State) -> Msg {
    if state.show_rules() || state.decide().is_some() {
        Msg::SpaceKeyBack
    } else if state.result().is_some() {
        Msg::SpaceKeyCloseResult
    } else if state.running().is_some() || state.is_measuring() {
        Msg::SpaceRunStop
    } else if !state.filter().is_empty() {
        Msg::SpaceKeyBack
    } else {
        Msg::SplitterEscapeCloses
    }
}

/// Whether Space ticks something: the row under the cursor or, on a head, one of its rows.
fn has_box_at_cursor(state: &State, stops: &[Stop<SpaceStop>]) -> bool {
    let list = state.page.list();
    list.cursor(stops).is_some_and(|here| {
        let under = state.stops_under(&here.key);
        let mut rows = under.iter().chain([here]);
        rows.any(|row| list.is_on(row).is_some())
    })
}

/// The keys that work in the area with the keys: a key that would do nothing now is left out.
fn area_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let name = |msg: Msg| ctx.lang.text(msg).to_owned();
    let own = |shortcut: Shortcut| ctx.keys.label(shortcut);
    let choose = ("\u{2191}\u{2193}".to_owned(), Msg::SpaceKeyChoose);
    let toggle = (name(Msg::SpaceKeyNameSpace), Msg::SpaceKeyToggle);
    let fold = ("\u{2190}/\u{2192}".to_owned(), Msg::SpaceKeyFold);
    let details = (ENTER.to_owned(), Msg::SpaceKeyDetails);
    let menu = (menu_key_label().to_owned(), Msg::ReposKeyMenu);
    let next_area = (name(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea);
    let escape = (name(Msg::SpaceKeyNameEscape), escape_word(state));
    if state.show_rules() {
        return vec![(choose.0, Msg::SpaceKeyScroll), escape];
    }
    let areas = tab_stops(state);
    let stops = state.stops();
    let opens = |row: &DisplayRow| row.group == Group::Decide && row.can_trash();
    let mut hints = Vec::new();
    if let Some(pane) = state.decide() {
        if state.focus.has_keys(DecideArea::Side, &areas) {
            let line = pane.side.list().key();
            hints.push(choose);
            if line
                .filter(|path| path.as_path() != pane.folder())
                .and_then(|path| state.row_by_path(path))
                .is_some_and(opens)
            {
                hints.push(details);
            }
        } else if !pane.groups().is_empty() {
            hints.push(choose);
            if !matches!(pane.cursor(), Some(DecideKey::More(_))) {
                hints.push(toggle);
            }
            hints.push(fold);
        }
        if pane.chosen_count() > 0 && !pane.is_trashing() {
            hints.push((own(Shortcut::Trash), Msg::SpaceKeyTrash));
        }
        if state.focus.has_keys(DecideArea::List, &areas) && pane.cursor_item().is_some() {
            hints.push(menu);
        }
        hints.extend([next_area, escape]);
        return hints;
    }
    let is_running = state.running().is_some();
    let at_row = state.cursor_row();
    if !stops.is_empty() {
        hints.push(choose);
        if !is_running && has_box_at_cursor(state, &stops) {
            hints.push(toggle);
        }
    }
    if let Some(result) = state.result() {
        if at_row.is_some() {
            hints.push((ENTER.to_owned(), Msg::SpaceKeyShowInPanel));
        }
        if result.skipped() > 0 {
            hints.push((own(Shortcut::Retry), Msg::SpaceKeyRetry));
        }
        // The same conditions as the buttons of the result head.
        let worktrees_ticked = state.ticked_count(Group::Worktrees);
        if state.chosen_count() > worktrees_ticked {
            hints.push((own(Shortcut::DeleteSafe), Msg::SpaceKeyDeleteSafe));
        }
        if !ctx.store_build && worktrees_ticked > 0 {
            hints.push((own(Shortcut::RemoveWorktrees), Msg::SpaceKeyRemoveWorktrees));
        }
    } else {
        if !stops.is_empty() {
            hints.push(fold);
        }
        if at_row.is_some_and(opens) {
            hints.push(details);
        }
        if !is_running && state.chosen_count() > 0 {
            hints.push((own(Shortcut::DeleteSafe), Msg::SpaceKeyDeleteSafe));
        }
        hints.push((own(Shortcut::Filter), Msg::SpaceKeySearch));
    }
    if at_row.is_some() {
        hints.push(menu);
    }
    if areas.len() > 1 {
        hints.push(next_area);
    }
    hints.push(escape);
    hints
}

fn key_hints(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    if let Some(ask) = state.confirm() {
        return question_keys(ask, ctx);
    }
    let bar = state.focus.bar(&tab_stops(state)).map(|(_, axis, _)| axis);
    keys_over_the_list(state.key_mode(), bar, ctx.lang).unwrap_or_else(|| area_keys(state, ctx))
}

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hints = key_hints(state, ctx);
    // An action the user took the key from has no label.
    let labelled: Vec<(&str, &str)> = hints
        .iter()
        .filter(|(key, _)| !key.is_empty())
        .map(|(key, msg)| (key.as_str(), ctx.lang.text(*msg)))
        .collect();
    let line = state
        .failure()
        .or(ctx.failure)
        .map_or(PageStatusLine::Keys(&labelled), PageStatusLine::Failure);
    let right = chosen_text(state, ctx).or_else(|| Some(head::status_info(state, ctx)));
    let mode = if state.confirm().is_some() {
        Msg::SpaceStatusConfirm
    } else {
        Msg::SpaceMode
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
    if state.show_rules() {
        return rules::view(ctx);
    }
    if let Some(pane) = state.decide() {
        return decide::view(pane, state, ctx);
    }
    let mut top = column![head::view(state, ctx)];
    if let Some(running) = state.running() {
        top = top.push(result::running_banner(running, ctx));
    } else if let Some(done) = state.result() {
        top = top.push(result::banner(state, done, ctx));
    } else {
        top = top.push(result::summary(state, ctx));
    }
    let mut page = column![];
    if state.result().is_some() {
        page = page.push(container(top).height(crate::panes::RESULT_TOP));
    } else {
        page = page.push(top);
    }
    page = page.push(list::view(state, ctx));
    if let Some(done) = state.result() {
        page = page.push(log::panel(state, done, ctx));
    }
    page.height(Length::Fill).into()
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let plain = column![
        column![body(state, ctx)].height(Length::Fill),
        status_bar(state, ctx)
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    // The page stays the first layer whatever lies over it, so the list keeps its scroll.
    let page = with_split_layer(
        plain,
        &state.split,
        Message::Split,
        None,
        ctx.lang,
        ctx.palette,
    );
    let mut layers = match state.decide() {
        Some(pane) => with_menu(page, &pane.page, Message::Pane, ctx),
        None => with_menu(page, &state.page, Message::Page, ctx),
    };
    if let Some(ask) = state.confirm() {
        layers = layers.push(scrim(confirm::dialog(ask, state, ctx)));
    }
    layers.into()
}

fn with_menu<'a, K: Ord + Clone + Send + 'static>(
    page: Element<'a, Message>,
    list: &ListPage<K, Message>,
    heard: fn(PageMessage<K>) -> Message,
    ctx: ViewCtx<'a>,
) -> Stack<'a, Message> {
    with_row_menu(page, list, heard, ctx.window, ctx.lang, ctx.palette)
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
