//! The mail tab: the mailbox list or the mail list on the left, the mail under the cursor in
//! the other panel, or one mail read big; the question and the folder menu lie over it.

mod boxes;
mod filing;
mod list;
mod notice;
mod preview;

use iced::widget::{column, container, row, stack};
use iced::{Element, Length, Point};
use ncrs_i18n::Msg;
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton};
use ncrs_ui_kit::format::{ellipsize_end, estimated_text_width};
use ncrs_ui_kit::frame::DialogSize;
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
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::state::{DeleteAsk, MovePicker, Pane, RowMenu, State};
use crate::texts::{failure_text, fill};

const TAB_SUBJECT_CHARS: usize = 28;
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
            ("F2".to_owned(), Msg::MailViewComposeHermesText),
            (ESCAPE_KEY.to_owned(), Msg::MailViewKeyClose),
        ];
    }
    if state.is_reading() {
        return vec![
            own(Shortcut::NextMail),
            own(Shortcut::PreviousMail),
            own(Shortcut::Delete),
            own(Shortcut::Move),
            own(Shortcut::SaveAttachments),
            own(Shortcut::Reply),
            own(Shortcut::AskHermes),
            (ESCAPE_KEY.to_owned(), Msg::MailViewKeyClose),
        ];
    }
    vec![
        own(Shortcut::OpenBig),
        own(Shortcut::SaveAttachments),
        own(Shortcut::Move),
        own(Shortcut::Delete),
        own(Shortcut::Reply),
        own(Shortcut::AskHermes),
        own(Shortcut::Mailboxes),
    ]
}

fn right_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    if state.is_reading() {
        let current = state.current()?;
        let place = state
            .items()
            .iter()
            .position(|item| item.id == current.id)?
            + 1;
        return Some(fill(
            ctx.lang,
            Msg::MailViewStatusPosition,
            &[
                ("{place}", &place.to_string()),
                ("{count}", &state.items().len().to_string()),
            ],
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

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hints = key_hints(state, ctx);
    let labelled: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, msg)| (key.as_str(), ctx.lang.text(*msg)))
        .collect();
    let failure = state
        .failure()
        .map(|failure| failure_text(failure, ctx.lang));
    let line = match (failure.as_deref(), state.notice()) {
        (Some(words), _) => PageStatusLine::Failure(words),
        (None, Some(words)) => PageStatusLine::Notice(words),
        (None, None) => PageStatusLine::Keys(&labelled),
    };
    let right = right_text(state, ctx);
    page_status_bar(
        PageStatusBar {
            mode: ctx.lang.text(Msg::MailViewMode),
            line,
            right: right.as_deref(),
        },
        DiskWarning::of(ctx.disk_warning, ctx.lang, Message::AskHermes)
            .map(|warning| warning.with_key(ctx.space_key)),
        ctx.palette,
    )
}

fn panels<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let left = if state.boxes_open() {
        boxes::view(state, ctx)
    } else {
        list::view(state, ctx)
    };
    let plain_preview = container(kit::panel_frame(preview::page(state, ctx, false), palette))
        .width(Length::FillPortion(1));
    let preview_frame = if state.focus() == Pane::Preview {
        plain_preview.style(theme::outlined_in(palette.accent))
    } else {
        plain_preview
    };
    row![
        container(kit::panel_frame(left, palette)).width(Length::FillPortion(1)),
        theme::vertical_rule(palette.border_inactive),
        preview_frame,
    ]
    .height(Length::Fill)
    .into()
}

fn delete_dialog<'a>(ask: &'a DeleteAsk, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    confirm_dialog(
        Confirm {
            title: ctx.lang.text(Msg::MailViewDeleteTitle).to_owned(),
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
            list: None,
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: ctx.lang.text(Msg::MailViewDeleteConfirm),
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

fn move_menu<'a>(picker: &'a MovePicker, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let rows = picker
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
    // A label longer than the kit's menu (the save conflict's "keep both") widens the menu.
    let longest = picker
        .folders
        .iter()
        .map(|(_, label)| label.chars().count())
        .max()
        .unwrap_or(0);
    let width = POPUP_MENU_WIDTH.max(
        estimated_text_width(longest, theme::font_size::ROW) + 4.0 * theme::spacing::CELL_PADDING_X,
    );
    let menu = popup_menu_rows(rows, width, MENU_ORIGIN, ctx.palette);
    popup_layer(menu, Some(Message::CloseMenu), RightPress::Dismiss)
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let body = if let Some(form) = state.compose() {
        match notice::no_index(state, ctx) {
            Some(missing) => kit::panel_frame(missing, ctx.palette),
            None => compose::page(state, form, ctx),
        }
    } else if state.is_reading() {
        let page = preview::page(state, ctx, true);
        match notice::trouble(state, ctx) {
            Some(trouble) => kit::panel_frame(column![trouble, page], ctx.palette),
            None => kit::panel_frame(page, ctx.palette),
        }
    } else {
        panels(state, ctx)
    };
    let page = column![container(body).height(Length::Fill), status_bar(state, ctx)]
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![page];
    if let Some(dialog) = state
        .compose()
        .and_then(|form| compose::ask_dialog(state, form, ctx))
    {
        layers = layers.push(scrim(dialog));
    } else if let Some(ask) = state.confirm() {
        layers = layers.push(scrim(delete_dialog(ask, ctx)));
    } else if let Some(ask) = state.filing() {
        layers = layers.push(scrim(filing::dialog(ask, state, ctx)));
    } else if let Some(picker) = state.move_picker() {
        layers = layers.push(move_menu(picker, ctx));
    } else if let Some(menu) = state.row_menu() {
        layers = layers.push(row_menu(*menu, state, ctx));
    }
    layers.into()
}
