//! The System page put together: the verdict, the CPU band, the column beside
//! the list, the list with its detail, the status bar and the context menu.

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::estimated_width;
use ncrs_ui_kit::format::shown_name;
use ncrs_ui_kit::page::status_keys::keys_over_the_list;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::popup_menu::{popup_layer, popup_menu, PopupEntry, RightPress};
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::ending::{EndFailure, Ended};
use crate::keys::COPY_KEY;
use crate::layout::{Areas, DETAIL_LINE, SANDBOXED, VERDICT_HEIGHT};
use crate::list_data::Endable;
use crate::message::MonitorMessage;
use crate::panes::Split;
use crate::state::{Failure, MenuEntry, Notice, State};

pub mod cpu_band;
pub mod detail;
pub mod dialog;
pub mod list;
pub mod side_band;
pub mod verdict_line;

pub use dialog::dialog_view;
pub use list::FILTER_ID;

type Page<'a> = Element<'a, MonitorMessage>;

/// The mode field at the left of the status bar and the room around it.
const MODE_ROOM: f32 = 100.0;
const RIGHT_ROOM: f32 = 80.0;
const WARNING_ROOM: f32 = 290.0;
/// Box, gaps and padding of one key hint beside its two texts.
const HINT_CHROME: f32 = 32.0;

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, MonitorMessage> {
    let areas = Areas::of(state, ctx.window_size, ctx.panes);
    let lower: Page<'a> = if SANDBOXED {
        side_band::store_body(state, ctx, areas.lower())
    } else {
        row![
            side_band::side_band(state, ctx, areas.side_band()),
            handle_between(Split::Side, Axis::Columns, state, ctx),
            list_column(state, ctx, areas),
        ]
        .height(Length::Fill)
        .into()
    };
    let page = column![
        container(verdict_line::verdict_line(state, ctx))
            .padding([0.0, spacing::PAGE_INSET])
            .width(Length::Fill)
            .height(VERDICT_HEIGHT)
            .align_y(alignment::Vertical::Center),
        cpu_band::cpu_band(state, ctx, areas.cpu_band()),
        handle_between(Split::Top, Axis::Rows, state, ctx),
        container(lower).width(Length::Fill).height(Length::Fill),
        status_bar(state, ctx),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    with_split_layer(
        page,
        &state.split,
        MonitorMessage::Split,
        None,
        ctx.lang,
        ctx.palette,
    )
}

fn list_column<'a>(state: &'a State, ctx: ViewCtx<'a>, areas: Areas) -> Page<'a> {
    let mut content = column![container(list::list_block(state, ctx, areas.list()))
        .height(Length::Fill)
        .clip(true)];
    let detail = detail::detail_block(state, ctx, areas.detail());
    content = match areas.detail_pane() {
        Some(height) => content
            .push(handle_between(Split::Detail, Axis::Rows, state, ctx))
            .push(container(detail).height(height).clip(true)),
        None => content.push(
            container(detail)
                .height(DETAIL_LINE)
                .align_y(alignment::Vertical::Center),
        ),
    };
    container(content)
        .padding(spacing::PAGE_INSET)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
}

fn handle_between<'a>(
    split: Split,
    axis: Axis,
    state: &State,
    ctx: ViewCtx<'a>,
) -> Element<'a, MonitorMessage> {
    handle(
        &state.split,
        split,
        axis,
        state.bar_focus() == Some(split),
        MonitorMessage::Split,
        ctx.lang,
        ctx.palette,
    )
}

/// The key hints in their order, the command list last.
fn hints(state: &State, lang: Language) -> Vec<(&str, &'static str)> {
    let mut keys: Vec<(&str, &'static str)> = Vec::new();
    if state.drive_list_has_focus() {
        keys.push(("\u{2191}\u{2193}", lang.text(Msg::MonitorHintKeyDrive)));
        keys.push(("Enter", lang.text(Msg::MonitorHintKeyOpen)));
        if !state.space.key.is_empty() {
            keys.push((&state.space.key, lang.text(Msg::MonitorHintKeySpace)));
        }
    } else {
        if state.looking.at.is_some() {
            keys.push(("Esc", lang.text(Msg::MonitorBackToNow)));
        }
        keys.push(("← →", lang.text(Msg::MonitorHintKeyBackInTime)));
        // Hints go from the end: ending and sorting by memory outlast the rest.
        if !SANDBOXED {
            if state.looking.at.is_none() {
                keys.push(("K", lang.text(Msg::MonitorHintKeyEnd)));
            }
            keys.push(("M", lang.text(Msg::MonitorHintKeyMemory)));
        }
        keys.push(("P", lang.text(Msg::MonitorHintKeyPreviousPeak)));
        keys.push(("+ −", lang.text(Msg::MonitorHintKeySpan)));
        if !SANDBOXED {
            keys.push(("D", lang.text(Msg::MonitorHintKeyDisk)));
            keys.push(("G", lang.text(Msg::MonitorHintKeyKind)));
            if state.looking.is_tree() {
                keys.push((
                    lang.text(Msg::MonitorKeySpaceBar),
                    lang.text(Msg::MonitorHintKeyFold),
                ));
            }
        }
    }
    keys.push(("F1", lang.text(Msg::ShortcutCommands)));
    keys
}

/// Drops hints from the end until the rest fits; the last one, the way to all
/// commands, stays.
fn fitting<'a>(mut keys: Vec<(&'a str, &'a str)>, room: f32) -> Vec<(&'a str, &'a str)> {
    let width = |shown: &[(&str, &str)]| -> f32 {
        shown
            .iter()
            .map(|(key, label)| {
                estimated_width(key, font_size::SMALL)
                    + estimated_width(label, font_size::SMALL)
                    + HINT_CHROME
            })
            .sum()
    };
    while keys.len() > 1 && width(&keys) > room {
        keys.remove(keys.len() - 2);
    }
    keys
}

fn failure_text(problem: &Failure, lang: Language) -> String {
    match problem {
        Failure::Measure(reason) => fill_template(
            lang.text(Msg::MonitorFailureMeasure),
            &[("{reason}", reason)],
        ),
        Failure::End { name, failure } => {
            let (msg, count) = match failure {
                EndFailure::OwnProcess => (Msg::MonitorFailureKillOwn, 0),
                EndFailure::Changed => (Msg::MonitorFailureKillChanged, 0),
                EndFailure::System => (Msg::MonitorFailureEndSystem, 0),
                EndFailure::OtherUser => (Msg::MonitorFailureEndRights, 0),
                EndFailure::StillRunning(1) => (Msg::MonitorFailureEndOne, 1),
                EndFailure::StillRunning(count) => (Msg::MonitorFailureEndSome, *count),
            };
            fill_template(
                lang.text(msg),
                &[
                    ("{name}", &shown_name(name)),
                    ("{count}", &count.to_string()),
                ],
            )
        }
    }
}

/// What the last attempt to end a program came to.
fn notice_line(notice: &Notice, lang: Language) -> Option<(bool, String)> {
    let mut count = 0;
    let (done, msg, name) = match notice {
        Notice::Ended { name, how, part } => {
            let msg = match (how, *part) {
                (Ended::Asked, _) => Msg::MonitorNoticeAsked,
                (Ended::Gone, None) => Msg::MonitorNoticeKilled,
                (Ended::Gone, Some(1)) => Msg::MonitorNoticeKilledOwnOne,
                (Ended::Gone, Some(ended)) => {
                    count = ended;
                    Msg::MonitorNoticeKilledOwn
                }
            };
            (true, msg, name)
        }
        Notice::Refused { name, why } => {
            let msg = match why {
                Endable::Yes(_) => return None,
                Endable::System => Msg::MonitorDetailLocked,
                Endable::Ended => Msg::MonitorFailureKillChanged,
                Endable::Own => Msg::MonitorFailureKillOwn,
                Endable::OtherUser => Msg::MonitorFailureEndRights,
            };
            (false, msg, name)
        }
    };
    Some((
        done,
        fill_template(
            lang.text(msg),
            &[
                ("{count}", &count.to_string()),
                ("{name}", &shown_name(name)),
            ],
        ),
    ))
}

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Page<'a> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let failure = state
        .failure
        .as_ref()
        .map(|failure| failure_text(failure, lang));
    let notice = state
        .notice
        .as_ref()
        .and_then(|notice| notice_line(notice, lang));
    let every = fill_template(
        lang.text(Msg::MonitorHintRefresh),
        &[("{seconds}", &state.refresh_every().as_secs().to_string())],
    );
    let warning_room = ctx.disk_warning.map_or(0.0, |_| WARNING_ROOM);
    let bar = state.bar_focus().map(Split::axis);
    let over_the_list = keys_over_the_list(state.key_mode(), bar, lang);
    let keys = match &over_the_list {
        Some(named) => named
            .iter()
            .map(|(key, does)| (key.as_str(), lang.text(*does)))
            .collect(),
        None => hints(state, lang),
    };
    let fitting_keys = fitting(
        keys,
        ctx.window_size.width - MODE_ROOM - RIGHT_ROOM - warning_room,
    );
    let line = match (&failure, &notice) {
        (Some(text), _) => PageStatusLine::Failure(text),
        (None, Some((true, text))) => PageStatusLine::Notice(text),
        (None, Some((false, text))) => PageStatusLine::Hint(text),
        (None, None) => PageStatusLine::Keys(&fitting_keys),
    };
    page_status_bar(
        PageStatusBar {
            mode: lang.text(Msg::MonitorMode),
            line,
            right: Some(&every),
        },
        DiskWarning::of(ctx.disk_warning, lang, MonitorMessage::AskWhyDiskFull)
            .map(|warning| warning.with_key(ctx.space_key)),
        palette,
    )
}

fn entry_label(entry: MenuEntry, lang: Language) -> (&'static str, &'static str) {
    match entry {
        MenuEntry::Kill => (lang.text(Msg::MonitorEndProgram), "K"),
        MenuEntry::CopyCommandLine => (lang.text(Msg::MonitorCopyCommand), COPY_KEY),
        MenuEntry::GoToFolder => (lang.text(Msg::MonitorToFolder), "O"),
    }
}

/// The context menu with the click catcher under it, over the whole window.
pub fn menu_view<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, MonitorMessage>> {
    let menu = state.menu.as_ref()?;
    let entries = state
        .menu_entries()
        .into_iter()
        .enumerate()
        .map(|(index, entry)| {
            let (label, key) = entry_label(entry, ctx.lang);
            let enabled = state.entry_is_enabled(entry, &menu.key);
            PopupEntry {
                label: label.to_owned(),
                key: Some(key.to_owned()),
                is_selected: menu.selected == index,
                on_press: enabled.then_some(MonitorMessage::MenuChoose(index)),
                on_hover: Some(MonitorMessage::MenuHover(index)),
            }
        })
        .collect();
    Some(popup_layer(
        popup_menu(entries, menu.origin, ctx.palette),
        Some(MonitorMessage::MenuClose),
        RightPress::Dismiss,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_that_do_not_fit_go_from_the_end_but_the_command_list_stays() {
        let keys = vec![("P", "peak"), ("K", "end"), ("F1", "commands")];
        assert_eq!(fitting(keys.clone(), 2000.0), keys);
        assert_eq!(fitting(keys, 10.0), vec![("F1", "commands")]);
    }

    #[test]
    fn one_process_that_survives_is_said_in_the_singular() {
        let line = |count| {
            let failure = Failure::End {
                name: "Sim".to_owned(),
                failure: EndFailure::StillRunning(count),
            };
            failure_text(&failure, Language::German)
        };
        assert_eq!(line(1), "Sim läuft noch");
        assert_eq!(line(3), "Sim: 3 Prozesse laufen noch");
    }

    #[test]
    fn an_end_that_leaves_processes_running_names_only_the_own_ones() {
        let line = |part| {
            let ended = Notice::Ended {
                name: "Sim".to_owned(),
                how: Ended::Gone,
                part,
            };
            notice_line(&ended, Language::German).map(|(_, text)| text)
        };
        assert_eq!(line(None).as_deref(), Some("Sim wurde beendet"));
        assert_eq!(
            line(Some(1)).as_deref(),
            Some("Sim: dein Prozess wurde beendet")
        );
        assert_eq!(
            line(Some(3)).as_deref(),
            Some("Sim: deine 3 Prozesse wurden beendet")
        );
    }
}
