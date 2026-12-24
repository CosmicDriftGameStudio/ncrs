//! The mail tab: the mailbox list or the mail list on the left, the mail under the cursor in
//! the other panel, or one mail read big; the question and the folder menu lie over it.

mod body;
mod filing;
mod filing_plan;
mod filing_tree;
mod list;
mod mail_parts;
mod notice;
mod preview;
mod read;
mod sync_head;
mod target_pick;

pub use sync_head::sync_head_text;

use iced::widget::{column, container, row, stack};
use iced::{Element, Length, Point};
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton};
use ncrs_ui_kit::conflict_dialog::{conflict_dialog, ConflictDialog, ConflictEntry};
use ncrs_ui_kit::format::{ellipsize_end, estimated_text_width, grouped};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{self, scrim, Tone, ENTER_KEY};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page::view::row_menu_layer;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::popup_menu::{
    menu_rows_height, popup_at_row, popup_layer, popup_menu_rows, MenuRow, PopupEntry, RightPress,
    POPUP_MENU_WIDTH,
};
use ncrs_ui_kit::theme;

use crate::compose;
use crate::ctx::ViewCtx;
use crate::message::{Message, Scope};
use crate::shortcuts::Shortcut;
use crate::source::AccountState;
use crate::state::{
    ConfirmPurpose, DeleteAsk, MovePicker, Pane, PickerPurpose, SaveAsk, SaveConflict, State,
    CONFLICT_ALL, CONFLICT_CANCEL, CONFLICT_REPLACE, CONFLICT_SKIP,
};
use crate::texts::{account_label, failure_text, fill};

const TAB_SUBJECT_CHARS: usize = 40;
const MENU_ORIGIN: Point = Point { x: 280.0, y: 140.0 };

/// The title of the tab.
pub fn tab_title(state: &State, ctx: ViewCtx<'_>) -> String {
    match (state.is_reading(), state.current()) {
        (true, Some(item)) => fill(
            ctx.lang,
            Msg::MailViewTabTitleMail,
            &[(
                "{subject}",
                &ellipsize_end(&item.subject, TAB_SUBJECT_CHARS),
            )],
        ),
        _ => ctx.lang.text(Msg::MailViewTabTitle).to_owned(),
    }
}

const ARROWS: &str = "\u{2191}\u{2193}";

fn key_hints(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let own = |shortcut: Shortcut| (ctx.keys.label(shortcut), shortcut.label_message());
    let escape = |does: Msg| (ctx.lang.text(Msg::SpaceKeyNameEscape).to_owned(), does);
    if state.is_reading() {
        if let Some(over) = keys_over_the_list(state.key_mode().page, None, ctx.lang) {
            return over;
        }
    }
    if state.confirm().is_some() {
        return vec![escape(Msg::DialogCancel)];
    }
    if state.compose().is_some_and(|form| form.is_sent()) {
        return vec![escape(Msg::MailViewKeyClose)];
    }
    if state.compose().is_some() {
        return vec![
            (compose::send_key_label(), Msg::MailViewComposeSend),
            escape(Msg::MailViewKeyClose),
        ];
    }
    if state.is_reading() {
        let pages = ctx.lang.text(Msg::PageKeyNamePages);
        let scrolling = if state.earlier_cursor().is_some() {
            vec![
                (ARROWS.to_owned(), Msg::SpaceKeyChoose),
                (ENTER_KEY.to_owned(), Msg::MonitorHintKeyOpen),
                (pages.to_owned(), Msg::MailViewKeyScroll),
            ]
        } else {
            vec![(format!("{ARROWS} {pages}"), Msg::MailViewKeyScroll)]
        };
        let own_keys = [
            (
                format!(
                    "{}/{}",
                    ctx.keys.label(Shortcut::NextMail),
                    ctx.keys.label(Shortcut::PreviousMail)
                ),
                Msg::MailViewKeyStep,
            ),
            (ctx.keys.label(Shortcut::Delete), Msg::MailViewKeyDeleteThis),
            own(Shortcut::Move),
            (
                ctx.keys.label(Shortcut::SaveAttachments),
                Msg::MailViewKeyCopy,
            ),
            own(Shortcut::Reply),
            (
                ncrs_ui_kit::format::menu_key_label().to_owned(),
                Msg::MailViewHintMenu,
            ),
            (
                ctx.lang.text(Msg::SpaceKeyNameTab).to_owned(),
                Msg::MailViewKeySwitchView,
            ),
            escape(if state.back_to_list {
                Msg::MailViewKeyCloses
            } else {
                Msg::MailViewKeyBackToFile
            }),
        ];
        return scrolling.into_iter().chain(own_keys).collect();
    }
    Vec::new()
}

/// The place the list shows, as the status bar words it: "Postfächer › Alle Posteingänge".
pub fn place_text(state: &State, ctx: ViewCtx<'_>) -> String {
    let (title, _) = list::title_and_counts(state, ctx);
    fill(ctx.lang, Msg::MailViewStatusPlace, &[("{place}", &title)])
}

/// "heute 1 automatisch eingeordnet"; `None` while nothing was filed today.
pub fn filed_today_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    (state.filed_today() > 0).then(|| {
        fill(
            ctx.lang,
            Msg::MailViewStatusFiledToday,
            &[("{count}", &state.filed_today().to_string())],
        )
    })
}

/// "2 warten auf dich"; `None` while no mail waits for a decision.
pub fn waiting_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let waiting = state.count_with_status(HermesFileState::Inquiry);
    (waiting > 0).then(|| {
        fill(
            ctx.lang,
            Msg::MailViewStatusWaitingYou,
            &[("{count}", &waiting.to_string())],
        )
    })
}

/// "Abgleich 14:19 · Privat · Gmail": when the accounts were last read, and which are in reach.
pub fn sync_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(at) = state.synced_at() {
        parts.push(fill(
            ctx.lang,
            Msg::MailViewStatusSynced,
            &[("{time}", &ncrs_ui_kit::format::clock_minutes(Some(at)))],
        ));
    }
    for mailbox in state.mailboxes() {
        let reachable = mailbox.state == AccountState::Ready;
        if reachable && !parts.contains(&mailbox.account_label) {
            parts.push(mailbox.account_label.clone());
        }
    }
    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
}

/// The keys at the right end of the function key bar: what the bar's numbers do not say.
pub fn side_hints(state: &State, ctx: ViewCtx<'_>) -> Vec<(String, String)> {
    side_keys(state, ctx)
        .into_iter()
        .map(|(key, msg)| (key, ctx.lang.text(msg).to_owned()))
        .collect()
}

fn side_keys(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let named = |name: Msg, does: Msg| (ctx.lang.text(name).to_owned(), does);
    let mode = state.key_mode();
    let close = named(Msg::SpaceKeyNameEscape, Msg::MailViewKeyClose);
    if let Some(form) = state.compose().filter(|_| mode.page != KeyMode::Question) {
        if form.is_sent() {
            return vec![close];
        }
        return vec![
            (compose::send_key_label(), Msg::MailViewComposeSend),
            named(Msg::SpaceKeyNameTab, Msg::MailViewKeyNextField),
            close,
        ];
    }
    if let Some(over) = keys_over_the_list(mode.page, None, ctx.lang) {
        let asks = state
            .filing
            .as_ref()
            .is_some_and(|ask| ask.mail_at_the_bar().is_some());
        if !asks {
            return over;
        }
        // The plan words the arrows itself, they go to its next mail.
        return [
            ("1\u{2013}3".to_owned(), Msg::MailViewPlanHintChoose),
            (ARROWS.to_owned(), Msg::MailViewPlanHintNext),
        ]
        .into_iter()
        .chain(over.into_iter().filter(|(key, _)| key != ARROWS))
        .collect();
    }
    let in_list = state.focus() == Pane::List;
    let escape_works = state.preview_open() || !in_list || !state.page().filter().is_empty();
    [
        in_list.then(|| named(Msg::MailViewHintSpaceKey, Msg::MailViewHintMark)),
        Some((ctx.keys.label(Shortcut::Reply), Msg::MailViewKeyReply)),
        in_list.then(|| ("/".to_owned(), Msg::SpaceKeySearch)),
        Some((
            ncrs_ui_kit::format::menu_key_label().to_owned(),
            Msg::MailViewHintMenu,
        )),
        state
            .can_undo()
            .then(|| (ctx.keys.label(Shortcut::Undo), Msg::MailViewKeyUndo)),
        Some(named(Msg::SpaceKeyNameTab, Msg::MailViewHintOtherPanel)),
        escape_works.then(|| named(Msg::SpaceKeyNameEscape, Msg::SpaceKeyBack)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// F6 and F8 change the mailbox: they are drawn faint while the account cannot be reached.
pub fn writes_are_refused(state: &State) -> bool {
    let folder_in_trouble =
        matches!(state.scope(), Scope::Folder { .. }) && state.trouble().is_some();
    let mail_in_trouble = state
        .current()
        .is_some_and(|item| !state.account_state(&item.account).is_ready());
    folder_in_trouble || mail_in_trouble
}

fn right_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    if state.is_reading() {
        let place = state
            .items()
            .iter()
            .take(state.current_place()?)
            .filter(|item| item.unread)
            .count()
            + 1;
        return Some(fill(
            ctx.lang,
            Msg::MailViewStatusPosition,
            &[
                ("{place}", &place.to_string()),
                ("{count}", &state.scope_unread().to_string()),
            ],
        ));
    }
    if let Some(progress) = state.sync() {
        let account = account_label(state.mailboxes(), &progress.account);
        return Some(fill(
            ctx.lang,
            Msg::MailViewStatusSync,
            &[
                ("{account}", account),
                (
                    "{done}",
                    &grouped(u64::try_from(progress.done).unwrap_or_default(), ctx.lang),
                ),
                (
                    "{of}",
                    &grouped(u64::try_from(progress.of).unwrap_or_default(), ctx.lang),
                ),
            ],
        ));
    }
    let waiting = state.count_with_status(HermesFileState::Inquiry);
    if waiting > 0 {
        return Some(fill(
            ctx.lang,
            Msg::MailViewStatusWaiting,
            &[("{count}", &waiting.to_string())],
        ));
    }
    Some(fill(
        ctx.lang,
        Msg::MailViewStatusCounts,
        &[
            ("{count}", &state.items().len().to_string()),
            ("{unread}", &state.unread_total().to_string()),
        ],
    ))
}

pub fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hints = key_hints(state, ctx);
    let labelled: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, msg)| (key.as_str(), ctx.lang.text(*msg)))
        .collect();
    let failure = state
        .failure()
        .map(|failure| failure_text(failure, ctx.lang));
    let place = place_text(state, ctx);
    let line = match (failure.as_deref(), state.notice()) {
        (Some(words), _) => PageStatusLine::Failure(words),
        (None, Some(words)) => PageStatusLine::Notice(words),
        (None, None) if labelled.is_empty() => PageStatusLine::Notice(&place),
        (None, None) => PageStatusLine::Keys(&labelled),
    };
    let right = right_text(state, ctx);
    page_status_bar(
        PageStatusBar {
            mode: ctx.lang.text(if state.is_reading() {
                Msg::MailViewMode
            } else {
                Msg::StatusModeLeft
            }),
            line,
            right: right.as_deref(),
        },
        DiskWarning::of(ctx.disk_warning, ctx.lang, Message::OpenSpace)
            .map(|warning| warning.with_key(ctx.space_key)),
        ctx.palette,
    )
}

/// The mail list, the content of one file panel side.
pub fn list_view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    container(kit::panel_frame(list::view(state, ctx), ctx.palette))
        .width(Length::FillPortion(1))
        .into()
}

/// The mail under the cursor, the content of the other side.
pub fn preview_view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let plain = container(kit::panel_frame(preview::page(state, ctx), palette))
        .width(Length::FillPortion(1));
    if state.focus() == Pane::Preview {
        plain.style(theme::outlined_in(palette.accent)).into()
    } else {
        plain.into()
    }
}

/// One mail read big (F3), with the trouble strip of its account above it.
pub fn read_view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let page = read::page(state, ctx);
    match notice::trouble_of_mail(state, ctx) {
        Some(trouble) => kit::panel_frame(column![trouble, page], ctx.palette),
        None => kit::panel_frame(page, ctx.palette),
    }
}

fn panels<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    row![
        container(list_view(state, ctx)).width(ctx.list_width),
        theme::vertical_rule(ctx.palette.border_inactive),
        container(side_other(state, ctx)).width(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}

fn delete_many_body(ask: &DeleteAsk, lang: Language) -> String {
    let body = fill(
        lang,
        Msg::MailViewDeleteManyBody,
        &[
            ("{count}", &ask.mails.len().to_string()),
            ("{account}", &ask.account_label),
        ],
    );
    with_hidden(body, ask, Msg::MailViewDeleteManyHidden, lang)
}

/// `body`, and `words` about how many of the mails the filter hides.
fn with_hidden(body: String, ask: &DeleteAsk, words: Msg, lang: Language) -> String {
    if ask.hidden == 0 {
        return body;
    }
    let covered = fill(lang, words, &[("{count}", &ask.hidden.to_string())]);
    format!("{body} {covered}")
}

fn delete_dialog<'a>(ask: &'a DeleteAsk, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    if let ConfirmPurpose::SaveAttachments(save) = &ask.purpose {
        return save_dialog(ask, save, ctx);
    }
    confirm_dialog(
        Confirm {
            title: if ask.mails.len() > 1 {
                fill(
                    ctx.lang,
                    Msg::MailViewDeleteTitleMany,
                    &[("{count}", &ask.mails.len().to_string())],
                )
            } else {
                ctx.lang
                    .text(if cfg!(target_os = "windows") {
                        Msg::DeleteTitleTrashWindows
                    } else {
                        Msg::DeleteTitleTrash
                    })
                    .to_owned()
            },
            body: if ask.mails.len() > 1 {
                delete_many_body(ask, ctx.lang)
            } else {
                let body = fill(
                    ctx.lang,
                    Msg::MailViewDeleteBody,
                    &[
                        ("{subject}", &ask.subject),
                        ("{account}", &ask.account_label),
                    ],
                );
                with_hidden(body, ask, Msg::MailViewDeleteOneHidden, ctx.lang)
            },
            note: None,
            list: None,
            cancel: ctx.lang.text(Msg::DialogCancel).to_owned(),
            confirm: ConfirmButton::new(
                ctx.lang.text(if cfg!(target_os = "windows") {
                    Msg::DeleteConfirmTrashWindows
                } else {
                    Msg::DeleteConfirmTrash
                }),
                None,
            ),
            tone: Tone::Danger,
            focus: ask.question.focus(),
            on_cancel: Message::ConfirmCancel,
            on_confirm: Message::ConfirmAccept,
            window: ctx.window,
            lang: ctx.lang,
            size: DialogSize::Large,
            hint: Some(ctx.lang.text(Msg::MailViewConfirmHint).to_owned()),
        },
        ctx.palette,
    )
}

/// Heights of what lies over the mail list, to place a menu under the cursor row.
const LIST_HEAD_HEIGHT: f32 = 62.0;
const TROUBLE_BOX_HEIGHT: f32 = 98.0;
const SYNC_BOX_HEIGHT: f32 = 104.0;
const FILTER_LINE_HEIGHT: f32 = theme::size::ROW_TALL + 2.0 * theme::spacing::XS;

/// Where the row of the cursor starts in the window, as far as the layout above it is known.
fn cursor_row_top(state: &State) -> f32 {
    let boxes = [
        (list::filter_shown(state), FILTER_LINE_HEIGHT),
        (state.trouble().is_some(), TROUBLE_BOX_HEIGHT),
        (state.sync().is_some(), SYNC_BOX_HEIGHT),
    ];
    LIST_HEAD_HEIGHT
        + boxes
            .into_iter()
            .filter_map(|(is_shown, height)| is_shown.then_some(height))
            .sum::<f32>()
        + theme::size::COLUMN_HEADER
        + state.page().list().index(&state.stops) as f32 * (theme::size::MAIL_ROW + 1.0)
}

fn move_menu<'a>(
    picker: &'a MovePicker,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let rows: Vec<MenuRow<Message>> = picker
        .folders
        .iter()
        .enumerate()
        .map(|(index, (folder, label))| {
            MenuRow::Entry(PopupEntry {
                label: label.clone(),
                key: None,
                is_selected: index == picker.cursor,
                on_press: Some(Message::MenuPicked(folder.clone())),
                on_hover: Some(Message::MenuCursor(index)),
            })
        })
        .collect();
    let longest = picker
        .folders
        .iter()
        .map(|(_, label)| label.chars().count())
        .max()
        .unwrap_or(0);
    let width = POPUP_MENU_WIDTH.max(
        estimated_text_width(longest, theme::font_size::ROW) + 4.0 * theme::spacing::CELL_PADDING_X,
    );
    let origin = match picker.purpose {
        PickerPurpose::WhichMail(_) => popup_at_row(
            cursor_row_top(state),
            theme::size::MAIL_ROW,
            ctx.window.height,
            MENU_ORIGIN.x,
            menu_rows_height(&rows),
        ),
        PickerPurpose::Move(_) | PickerPurpose::SaveConflict(_) => MENU_ORIGIN,
    };
    let menu = popup_menu_rows(rows, width, origin, ctx.palette);
    popup_layer(menu, Some(Message::CloseMenu), RightPress::Dismiss)
}

/// The known file dialog of the panels, asked for the attachment that finds its name taken. The
/// entries of the picker are its buttons in order, then the "for all files" box.
fn save_conflict_dialog<'a>(
    conflict: &SaveConflict,
    picker: &MovePicker,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let name = conflict
        .existing
        .first()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    conflict_dialog(
        ConflictDialog {
            keep_both: None,
            position: None,
            left: None,
            overlap_note: None,
            which: None,
            abort_key: None,
            name: &name,
            existing: conflict
                .existing
                .first()
                .and_then(|path| std::fs::symlink_metadata(path).ok())
                .map(|meta| ConflictEntry {
                    size: meta.is_file().then_some(meta.len()),
                    modified: meta.modified().ok(),
                    contents: None,
                }),
            incoming: None,
            all: conflict.for_all,
            folder: false,
            focus: picker.cursor,
            on_cancel: Message::MenuPicked(CONFLICT_CANCEL.to_owned()),
            on_keep: Message::MenuPicked(CONFLICT_SKIP.to_owned()),
            on_overwrite: Message::MenuPicked(CONFLICT_REPLACE.to_owned()),
            on_toggle_all: Message::MenuPicked(CONFLICT_ALL.to_owned()),
        },
        ctx.lang,
        ctx.palette,
        ctx.window,
    )
}

/// The tab without its bars: the app draws its own function key bar and status bar below.
pub fn body<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let body = if let Some(form) = state.compose() {
        match notice::no_index(state, ctx) {
            Some(missing) => kit::panel_frame(missing, ctx.palette),
            None => compose::page(state, form, ctx),
        }
    } else if state.is_reading() {
        read_view(state, ctx)
    } else {
        panels(state, ctx)
    };
    let page = container(body).width(Length::Fill).height(Length::Fill);
    let mut layers = stack![page];
    if let Some(over) = overlay(state, ctx) {
        layers = layers.push(over);
    }
    layers.into()
}

/// What lies over the window: a question, a menu. The plan of "Einsortieren…" is no overlay while
/// the panels show the list; it fills the panel beside it (see [`side_other`]).
pub fn overlay<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    if let Some(dialog) = state
        .compose()
        .and_then(|form| compose::ask_dialog(state, form, ctx))
    {
        return Some(scrim(dialog));
    }
    if let Some(ask) = state.confirm() {
        return Some(scrim(delete_dialog(ask, ctx)));
    }
    if let Some(pick) = state.target_pick() {
        return Some(scrim(target_pick::dialog(pick, ctx)));
    }
    if let Some(ask) = state.filing().filter(|_| state.is_reading()) {
        return Some(scrim(filing::dialog(ask, state, ctx)));
    }
    if let Some(picker) = state.move_picker() {
        if let PickerPurpose::SaveConflict(conflict) = &picker.purpose {
            return Some(scrim(save_conflict_dialog(conflict, picker, ctx)));
        }
        return Some(move_menu(picker, state, ctx));
    }
    row_menu_layer(
        state.page(),
        Message::Page,
        ctx.window,
        ctx.lang,
        ctx.palette,
    )
}

/// The side that holds the list: the mail list, or the form while one is open.
pub fn side_list<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    match state.compose() {
        Some(form) => match notice::no_index(state, ctx) {
            Some(missing) => kit::panel_frame(missing, ctx.palette),
            None => compose::page(state, form, ctx),
        },
        None => list_view(state, ctx),
    }
}

/// The other side: the mail under the cursor, or the plan of "Einsortieren…" while it is asked.
/// While a form is open the other side stays a file panel, so this is not asked then.
pub fn side_other<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    match state.filing() {
        Some(ask) => filing_plan::plan_panel(ask, state, ctx),
        None => preview_view(state, ctx),
    }
}

/// The titles of the two panel tabs: the list side and the other side.
pub fn side_titles(state: &State, ctx: ViewCtx<'_>) -> (String, String) {
    let list = if let Some(compose) = state.compose() {
        if compose.reply_to.is_some() {
            fill(
                ctx.lang,
                Msg::MailViewTabTitleReply,
                &[(
                    "{subject}",
                    &ellipsize_end(&compose.subject, TAB_SUBJECT_CHARS),
                )],
            )
        } else {
            ctx.lang.text(Msg::MailViewComposeTitleNew).to_owned()
        }
    } else {
        list::title_and_counts(state, ctx).0
    };
    let subject = state
        .current()
        .map_or("", |item| item.subject.as_str())
        .to_owned();
    let other = fill(
        ctx.lang,
        Msg::MailViewPreviewTab,
        &[("{subject}", &ellipsize_end(&subject, TAB_SUBJECT_CHARS))],
    );
    (list, other)
}

/// The tab with a status bar of its own; the app puts [`body`] between its own bars instead.
pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    column![body(state, ctx), status_bar(state, ctx)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// F5: the question before attachments are copied; it names the folder they go to.
fn save_dialog<'a>(ask: &'a DeleteAsk, save: &SaveAsk, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let folder = save.folder.display().to_string();
    let body = fill(
        ctx.lang,
        Msg::MailViewSaveBody,
        &[("{subject}", &ask.subject), ("{folder}", &folder)],
    );
    confirm_dialog(
        Confirm {
            title: if save.files > 1 {
                fill(
                    ctx.lang,
                    Msg::MailViewSaveTitleMany,
                    &[("{count}", &save.files.to_string())],
                )
            } else {
                ctx.lang.text(Msg::MailViewSaveTitleOne).to_owned()
            },
            body: with_hidden(body, ask, Msg::MailViewSaveHidden, ctx.lang),
            note: None,
            list: None,
            cancel: ctx.lang.text(Msg::DialogCancel).to_owned(),
            confirm: ConfirmButton::new(ctx.lang.text(Msg::MailViewSaveConfirm), None),
            tone: Tone::Primary,
            focus: ask.question.focus(),
            on_cancel: Message::ConfirmCancel,
            on_confirm: Message::ConfirmAccept,
            window: ctx.window,
            lang: ctx.lang,
            size: DialogSize::Large,
            hint: Some(ctx.lang.text(Msg::MailViewConfirmHint).to_owned()),
        },
        ctx.palette,
    )
}
