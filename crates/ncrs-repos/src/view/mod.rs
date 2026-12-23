//! The Repos tab: head, bulk bar, result banner, grouped list, log and status bar.

mod cleanup_pane;
mod clone;
mod credential;
mod head;
mod list;
mod log;

use iced::widget::{column, row, Space};
use iced::{Element, Length};
use ncrs_git::CleanupPlan;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::cleanup_question::{cleanup_question, CleanupNumbers};
use ncrs_ui_kit::format::menu_key_label;
use ncrs_ui_kit::kit::scrim;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page::view::with_row_menu;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::splitter::{handle, with_split_layer};
use ncrs_ui_kit::theme::spacing;

use crate::cleanup::{CleanupMessage, Phase};
use crate::credential::Credential;
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::panes::{tab_stops, Area, Layout, Split};
use crate::shortcuts::Shortcut;
use crate::state::State;
use crate::summary::Reading;

/// The title of the tab.
pub fn tab_title(ctx: ViewCtx<'_>) -> String {
    ctx.lang.text(Msg::ReposTitle).to_owned()
}

/// The question before the clean-up of the pane deletes.
fn question<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let cleanup = state.cleanup.as_ref()?;
    let focus = cleanup.question?.focus();
    let plans: Vec<CleanupPlan> = cleanup
        .order
        .iter()
        .filter_map(|repo| cleanup.plan_for(repo))
        .collect();
    let goes = CleanupNumbers {
        repos: plans.len(),
        branches: plans.iter().map(|plan| plan.branches.len()).sum(),
        worktrees: plans.iter().map(|plan| plan.worktrees.len()).sum(),
        on_server: plans
            .iter()
            .map(|plan| plan.remote_branches().count())
            .sum(),
    };
    let answer = |is_yes| Message::Ui(Ui::Cleanup(CleanupMessage::Answered(is_yes)));
    Some(cleanup_question(
        goes,
        focus,
        answer,
        ctx.window,
        ctx.lang,
        ctx.palette,
    ))
}

/// What Escape does while the list or the clean-up pane has the keys.
fn escape_hint(state: &State) -> Option<Msg> {
    match (&state.cleanup, state.run()) {
        (Some(cleanup), _) if cleanup.phase == Phase::Deleting => None,
        (Some(_), _) => Some(Msg::SplitterEscapeCloses),
        (None, Some(run)) if run.is_finished() => Some(Msg::SpaceKeyCloseResult),
        _ if !state.filter().is_empty() => Some(Msg::SpaceKeyBack),
        (None, Some(_)) => None,
        (None, None) => Some(Msg::SplitterEscapeCloses),
    }
}

/// The keys of the list, or of the clean-up pane while it has them.
fn area_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let fixed = |key: &str, does| Some((key.to_owned(), does));
    let own = |shortcut, does| Some((ctx.keys.label(shortcut), does));
    let space = ctx.lang.text(Msg::SpaceKeyNameSpace);
    let choose = fixed("\u{2191}\u{2193}", Msg::SpaceKeyChoose);
    let search = fixed("/", Msg::SpaceKeySearch);
    let sides = "\u{2190}/\u{2192}";
    let next_area = fixed(ctx.lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea)
        .filter(|_| tab_stops(state).len() > 1);
    let escape =
        escape_hint(state).and_then(|does| fixed(ctx.lang.text(Msg::SpaceKeyNameEscape), does));
    let undo =
        own(Shortcut::UndoCleanup, Msg::ReposKeyUndoCleanup).filter(|_| state.can_undo_cleanup());
    let pane = state
        .cleanup
        .as_ref()
        .filter(|_| state.has_keys(Area::Cleanup));
    let hints = if let Some(cleanup) = pane {
        let has_lines = !cleanup.stops().is_empty();
        let is_ready = has_lines && cleanup.phase == Phase::Ready;
        let deletes = is_ready && cleanup.ticked().0 > 0;
        vec![
            choose.filter(|_| has_lines),
            fixed(space, Msg::SpaceKeyToggle).filter(|_| is_ready),
            fixed("\u{21b5}", Msg::ReposKeyAskDelete).filter(|_| deletes),
            own(Shortcut::SelectAll, Msg::ReposKeyAll).filter(|_| is_ready),
            fixed(sides, Msg::ReposKeyFold).filter(|_| has_lines),
            next_area,
            undo,
            escape,
        ]
    } else if state.groups().is_empty() {
        vec![search, undo, next_area, escape]
    } else {
        let row = state.cursor();
        let is_worktree = row
            .as_deref()
            .is_some_and(|path| state.is_worktree_row(path));
        let reading = row.as_deref().and_then(|path| state.reading(path));
        let is_unreachable = reading.is_some_and(Reading::is_unreachable);
        let remove = own(Shortcut::Remove, Msg::ReposRemove).filter(|_| is_unreachable);
        let favourite = own(Shortcut::Favourite, Msg::ReposKeyFavourite);
        vec![
            choose,
            fixed(space, Msg::SpaceKeyToggle).filter(|_| !is_worktree),
            fixed(sides, Msg::SpaceKeyFold),
            fixed("\u{21b5}", Msg::MonitorHintKeyOpen).filter(|_| row.is_some() && !is_unreachable),
            remove,
            favourite.filter(|_| row.is_some() && !is_worktree),
            search,
            fixed(menu_key_label(), Msg::ReposKeyMenu).filter(|_| row.is_some()),
            undo,
            next_area,
            escape,
        ]
    };
    hints
        .into_iter()
        .flatten()
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let bar = state.focus.bar(&tab_stops(state)).map(|(_, axis, _)| axis);
    let refuses = |login: &Credential| login.is_yes_or_no();
    let over_the_list = if state.credential.as_ref().is_some_and(refuses) {
        // Whether to trust a server is answered with the mouse; the keys only refuse.
        let escape = ctx.lang.text(Msg::SpaceKeyNameEscape);
        let keys = ["\u{21b5}", escape].map(|key| (key.to_owned(), Msg::SpaceKeyCancel));
        Some(keys.to_vec())
    } else {
        keys_over_the_list(state.key_mode(), bar, ctx.lang)
    };
    let running = state.run().filter(|run| !run.is_finished());
    let progress = running.map(|run| {
        fill_template(
            ctx.lang.text(Msg::ReposRunProgress),
            &[
                ("{done}", &run.done().to_string()),
                ("{total}", &run.targets().len().to_string()),
                ("{running}", &run.running().to_string()),
            ],
        )
    });
    // Nothing takes a key while a clone runs: there is no way to stop it yet.
    let is_cloning =
        state.credential.is_none() && state.clone_draft().is_some_and(|draft| draft.running);
    let hints = if is_cloning {
        Vec::new()
    } else {
        over_the_list.unwrap_or_else(|| area_keys(state, ctx))
    };
    let keys: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, does)| (key.as_str(), ctx.lang.text(*does)))
        .collect();
    let line = state
        .failure()
        .map_or(PageStatusLine::Keys(&keys), PageStatusLine::Failure);
    let chosen = state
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
            right: progress.or(chosen).as_deref(),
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
    let mut layers = with_row_menu(
        layered,
        &state.page,
        Message::Page,
        ctx.window,
        ctx.lang,
        palette,
    );
    if let Some(ask) = &state.credential {
        layers = layers.push(scrim(credential::dialog(ask, ctx)));
    } else if let Some(draft) = state.clone_draft() {
        layers = layers.push(scrim(clone::dialog(draft, ctx)));
    } else if let Some(question) = question(state, ctx) {
        layers = layers.push(scrim(question));
    }
    layers.into()
}
