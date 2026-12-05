//! The questions over the notes tab: a new name, the folder to move to, and
//! the delete.

use iced::widget::{column, Column};
use iced::Element;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, scrim, text_field, Tone};
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::theme::{font_size, spacing};
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use crate::ctx::ViewCtx;
use crate::manage::{notes_in, DeleteAsk, Dialog, MoveAsk, RenameAsk};
use crate::message::Message;
use crate::state::State;
use crate::tree::RowKey;
use crate::view::RENAME_ID;

const ESCAPE_KEY: &str = "Esc";

/// The question that is open, on a dimmed backdrop.
pub fn question<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let dialog = match state.dialog.as_ref()? {
        Dialog::Rename(ask) => rename(ask, ctx),
        Dialog::Delete(ask) => delete(state, ask, ctx),
        Dialog::Move(ask) => move_to(state, ask, ctx),
    };
    Some(scrim(dialog))
}

fn name_of(state: &State, target: &RowKey) -> String {
    match target {
        RowKey::Folder(folder) => folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        RowKey::Note(path) => state
            .note(path)
            .map(|note| note.title.clone())
            .unwrap_or_default(),
        RowKey::Files => String::new(),
    }
}

fn rename<'a>(ask: &'a RenameAsk, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let title = match ask.target {
        RowKey::Folder(_) => Msg::NotesRenameTitleFolder,
        RowKey::Note(_) | RowKey::Files => Msg::NotesRenameTitleNote,
    };
    let mut body: Column<'a, Message> = column![text_field(
        "",
        &ask.draft,
        RENAME_ID,
        Some(Message::RenameInput),
        Message::RenameSubmit,
        palette,
    )]
    .spacing(spacing::M);
    if let Some(error) = &ask.error {
        body = body.push(page_line(error.clone(), font_size::BODY, palette.error));
    }
    Frame::new(
        ctx.lang.text(title),
        body,
        DialogSize::Small,
        ctx.window,
        ctx.lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            ctx.lang.text(Msg::DialogCancel),
            Some(Message::DialogCancel),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            ctx.lang.text(Msg::ActionRename),
            Some(Message::RenameSubmit),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(Message::DialogCancel)
    .hints(KeyHints {
        enter: true,
        tab: false,
    })
    .into_element()
}

fn delete<'a>(state: &State, ask: &DeleteAsk, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let name = name_of(state, &ask.target);
    let (body, note) = match &ask.target {
        RowKey::Folder(folder) => {
            let count = notes_in(state, folder);
            let inside = match count {
                0 => ctx.lang.text(Msg::NotesDeleteFolderEmpty).to_owned(),
                1 => ctx.lang.text(Msg::NotesDeleteFolderOne).to_owned(),
                many => fill_template(
                    ctx.lang.text(Msg::NotesDeleteFolderMany),
                    &[("{count}", &many.to_string())],
                ),
            };
            (
                fill_template(
                    ctx.lang.text(Msg::NotesDeleteFolderBody),
                    &[("{name}", &name)],
                ),
                Some(inside),
            )
        }
        RowKey::Note(_) | RowKey::Files => (
            fill_template(
                ctx.lang.text(Msg::NotesDeleteNoteBody),
                &[("{name}", &name)],
            ),
            None,
        ),
    };
    let windows = cfg!(target_os = "windows");
    confirm_dialog(
        Confirm {
            title: ctx
                .lang
                .text(if windows {
                    Msg::DeleteTitleTrashWindows
                } else {
                    Msg::DeleteTitleTrash
                })
                .to_owned(),
            body,
            note,
            list: None,
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: ctx.lang.text(if windows {
                    Msg::DeleteConfirmTrashWindows
                } else {
                    Msg::DeleteConfirmTrash
                }),
                key: None,
            },
            tone: Tone::Danger,
            focus: ask.focus,
            on_cancel: Message::DialogCancel,
            on_confirm: Message::DeleteConfirm,
            window: ctx.window,
            lang: ctx.lang,
            size: DialogSize::Small,
            hint: None,
        },
        ctx.palette,
    )
}

fn move_to<'a>(state: &State, ask: &MoveAsk, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut list = Column::new();
    for (index, folder) in ask.folders.iter().enumerate() {
        let label = if folder.as_os_str().is_empty() {
            ctx.lang.text(Msg::ActionNotes).to_owned()
        } else {
            folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        list = list.push(tree_row(
            TreeRow {
                depth: folder.components().count(),
                open: None,
                label,
                chosen: index == ask.cursor,
                dim: false,
                lead: None,
                trail: Vec::new(),
                on_press: Message::MoveChoose(index),
            },
            palette,
        ));
    }
    Frame::new(
        ctx.lang.text(Msg::NotesMoveTitle),
        list,
        DialogSize::Medium,
        ctx.window,
        ctx.lang,
        palette,
    )
    .subtitle(name_of(state, &ask.target))
    .buttons(vec![
        kit::button(
            ctx.lang.text(Msg::DialogCancel),
            Some(Message::DialogCancel),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            ctx.lang.text(Msg::NotesMoveConfirm),
            Some(Message::Enter),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(Message::DialogCancel)
    .hints(KeyHints {
        enter: true,
        tab: false,
    })
    .into_element()
}
