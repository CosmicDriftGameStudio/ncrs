//! The mail tab: the mailbox list or the mail list on the left, the mail under the cursor in
//! the other panel, or one mail read big; the question and the folder menu lie over it.

mod body;
mod filing;
mod filing_plan;
mod filing_tree;
mod list;
mod notice;
mod preview;
mod read;
mod sync_head;
mod target_pick;

pub use sync_head::sync_head_text;

use iced::widget::{column, container, row, stack};
use iced::{Element, Length, Point};
use ncrs_i18n::Msg;
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton};
use ncrs_ui_kit::conflict_dialog::{conflict_dialog, ConflictDialog, ConflictEntry};
use ncrs_ui_kit::format::{ellipsize_end, estimated_text_width, grouped};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{self, scrim, Tone};
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::popup_menu::{
    menu_rows_height, popup_at_row, popup_layer, popup_menu_rows, MenuRow, PopupEntry, RightPress,
    POPUP_MENU_WIDTH,
};
use ncrs_ui_kit::theme;

use crate::compose;
use crate::ctx::ViewCtx;
use crate::menu::menu_items;
use crate::message::{Message, Scope};
use crate::shortcuts::Shortcut;
use crate::source::AccountState;
use crate::state::{
    ConfirmPurpose, DeleteAsk, MovePicker, Pane, PickerPurpose, RowMenu, SaveAsk, SaveConflict,
    State, CONFLICT_ALL, CONFLICT_CANCEL, CONFLICT_REPLACE, CONFLICT_SKIP,
};
use crate::texts::{failure_text, fill};

const TAB_SUBJECT_CHARS: usize = 40;
const MENU_ORIGIN: Point = Point { x: 280.0, y: 140.0 };
const ESCAPE_KEY: &str = "Esc";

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

const SCROLL_KEYS: &str = "\u{2191}\u{2193} Bild\u{2191}\u{2193}";

fn key_hints(state: &State, ctx: ViewCtx<'_>) -> Vec<(String, Msg)> {
    let own = |shortcut: Shortcut| (ctx.keys.label(shortcut), shortcut.label_message());
    if state.confirm().is_some() {
        return vec![(ESCAPE_KEY.to_owned(), Msg::DialogCancel)];
    }
    if state.compose().is_some_and(|form| form.is_sent()) {
        return vec![(ESCAPE_KEY.to_owned(), Msg::MailViewKeyClose)];
    }
    if state.compose().is_some() {
        return vec![
            (compose::send_key_label(), Msg::MailViewComposeSend),
            (ESCAPE_KEY.to_owned(), Msg::MailViewKeyClose),
        ];
    }
    if state.is_reading() {
        return vec![
            (SCROLL_KEYS.to_owned(), Msg::MailViewKeyScroll),
            (
                format!(
                    "{}/{}",
                    ctx.keys.label(Shortcut::NextMail),
                    ctx.keys.label(Shortcut::PreviousMail)
                ),
                Msg::MailViewKeyStep,
            ),
            own(Shortcut::Delete),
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
            ("Tab".to_owned(), Msg::MailViewKeySwitchView),
            (
                ESCAPE_KEY.to_owned(),
                if state.back_to_list {
                    Msg::MailViewKeyCloses
                } else {
                    Msg::MailViewKeyBackToFile
                },
            ),
        ];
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
    let waiting = state
        .items()
        .iter()
        .filter(|item| item.status == Some(HermesFileState::Inquiry))
        .count();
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
    if state.compose().is_some_and(|form| !form.is_sent()) {
        return [
            (compose::send_key_label(), Msg::MailViewComposeSend),
            ("Tab".to_owned(), Msg::MailViewKeyNextField),
            (ESCAPE_KEY.to_owned(), Msg::MailViewKeyClose),
        ]
        .map(|(key, msg)| (key, ctx.lang.text(msg).to_owned()))
        .into();
    }
    let undo = state.can_undo().then(|| {
        (
            ctx.keys.label(Shortcut::Undo),
            ctx.lang.text(Msg::MailViewKeyUndo).to_owned(),
        )
    });
    let choosing = state
        .filing
        .as_ref()
        .is_some_and(|ask| ask.mail_at_the_bar().is_some())
        .then(|| {
            [
                (
                    "1\u{2013}3".to_owned(),
                    ctx.lang.text(Msg::MailViewPlanHintChoose).to_owned(),
                ),
                (
                    "\u{2191}\u{2193}".to_owned(),
                    ctx.lang.text(Msg::MailViewPlanHintNext).to_owned(),
                ),
            ]
        })
        .into_iter()
        .flatten();
    choosing
        .chain(undo)
        .chain([
            (
                ctx.keys.label(Shortcut::Reply),
                ctx.lang.text(Msg::MailViewKeyReply).to_owned(),
            ),
            (
                ncrs_ui_kit::format::menu_key_label().to_owned(),
                ctx.lang.text(Msg::MailViewHintMenu).to_owned(),
            ),
            (
                ctx.lang.text(Msg::MailViewHintSpaceKey).to_owned(),
                ctx.lang.text(Msg::MailViewHintMark).to_owned(),
            ),
            (
                "Tab".to_owned(),
                ctx.lang.text(Msg::MailViewHintOtherPanel).to_owned(),
            ),
        ])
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
        let current = state.current()?;
        let position = state
            .items()
            .iter()
            .position(|item| item.id == current.id)?;
        let place = state
            .items()
            .iter()
            .take(position)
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
        let account = state
            .mailbox_of(&progress.account, &progress.folder)
            .map_or(progress.account.as_str(), |mailbox| {
                mailbox.account_label.as_str()
            });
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
    let waiting = state
        .items()
        .iter()
        .filter(|item| item.status == Some(HermesFileState::Inquiry))
        .count();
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
    let reading_key = ctx.keys.label(Shortcut::OpenBig);
    page_status_bar(
        PageStatusBar {
            mode: if state.is_reading() {
                &reading_key
            } else {
                ctx.lang.text(Msg::StatusModeLeft)
            },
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
    let plain = container(kit::panel_frame(preview::page(state, ctx, false), palette))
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
                fill(
                    ctx.lang,
                    Msg::MailViewDeleteManyBody,
                    &[
                        ("{count}", &ask.mails.len().to_string()),
                        ("{account}", &ask.account_label),
                    ],
                )
            } else {
                fill(
                    ctx.lang,
                    Msg::MailViewDeleteBody,
                    &[
                        ("{subject}", &ask.subject),
                        ("{account}", &ask.account_label),
                    ],
                )
            },
            note: None,
            list: None,
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: ctx.lang.text(if cfg!(target_os = "windows") {
                    Msg::DeleteConfirmTrashWindows
                } else {
                    Msg::DeleteConfirmTrash
                }),
                key: None,
            },
            tone: Tone::Danger,
            focus: ask.focus,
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

fn row_menu<'a>(menu: RowMenu, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let mut rows = Vec::new();
    for (index, item) in menu_items(state.current(), list::has_plan(state, ctx))
        .into_iter()
        .enumerate()
    {
        if item.starts_group {
            rows.push(MenuRow::Separator);
        }
        let entry = PopupEntry {
            label: ctx.lang.text(item.label).to_owned(),
            key: item
                .key
                .map(|shortcut| ctx.keys.label(shortcut))
                .filter(|label| !label.is_empty()),
            is_selected: index == menu.cursor,
            on_press: item.enabled.then_some(Message::RowMenuPicked(item.entry)),
            on_hover: item.enabled.then_some(Message::MenuCursor(index)),
        };
        rows.push(if item.is_danger {
            MenuRow::Danger(entry)
        } else {
            MenuRow::Entry(entry)
        });
    }
    let height = menu_rows_height(&rows);
    let origin = match menu.row {
        Some(row) => popup_at_row(row.y, row.height, ctx.window.height, MENU_ORIGIN.x, height),
        None => MENU_ORIGIN,
    };
    let popup = popup_menu_rows(rows, POPUP_MENU_WIDTH, origin, ctx.palette);
    popup_layer(popup, Some(Message::CloseMenu), RightPress::Dismiss)
}

/// Heights of what lies over the mail list, to place a menu under the cursor row.
const LIST_HEAD_HEIGHT: f32 = 62.0;
const TROUBLE_BOX_HEIGHT: f32 = 98.0;
const SYNC_BOX_HEIGHT: f32 = 104.0;

/// Where the row of the cursor starts in the window, as far as the layout above it is known.
fn cursor_row_top(state: &State) -> f32 {
    let boxes = if state.trouble().is_some() {
        TROUBLE_BOX_HEIGHT
    } else {
        0.0
    } + if state.sync().is_some() {
        SYNC_BOX_HEIGHT
    } else {
        0.0
    };
    LIST_HEAD_HEIGHT
        + boxes
        + theme::size::COLUMN_HEADER
        + state.cursor() as f32 * (theme::size::MAIL_ROW + 1.0)
}

fn move_menu<'a>(
    picker: &'a MovePicker,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let mut rows: Vec<MenuRow<Message>> = Vec::new();
    rows.extend(
        picker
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
            }),
    );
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
    state.row_menu().map(|menu| row_menu(*menu, state, ctx))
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
            body: fill(
                ctx.lang,
                Msg::MailViewSaveBody,
                &[("{subject}", &ask.subject), ("{folder}", &folder)],
            ),
            note: None,
            list: None,
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: ctx.lang.text(Msg::MailViewSaveConfirm),
                key: None,
            },
            tone: Tone::Primary,
            focus: ask.focus,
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
