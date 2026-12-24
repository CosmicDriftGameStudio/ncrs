//! What the app draws over the page: the mailbox dialog and the questions before something goes.

use iced::{Element, Size};
use ncrs_config::config::MailKind;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton};
use ncrs_ui_kit::format::size_shown;
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::kit::{self, Tone};

use crate::accounts::saved_accounts;
use crate::accounts::view::{card_dialog, remove_note_text, remove_question_text};
use crate::facts::ModelKind;
use crate::message::SettingsMessage;
use crate::question::{Asking, OpenQuestion};
use crate::settings::view::{reset_question_text, SettingsView};

type Message = SettingsMessage;

/// The dialog the open page asks for, if any. A question lies over the mailbox dialog.
pub fn open_dialog<'a>(view: &SettingsView<'a>, window: Size) -> Option<Element<'a, Message>> {
    let state = view.state;
    match &state.question {
        Some(open) => Some(question_dialog(open, view, window)),
        None => state
            .account_dialog()
            .map(|card| card_dialog(card, window, view.lang, view.palette)),
    }
}

fn question_dialog<'a>(
    open: &OpenQuestion,
    view: &SettingsView<'a>,
    window: Size,
) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let text = |msg: Msg| lang.text(msg).to_owned();
    let (title, body, note, confirm) = match &open.asking {
        Asking::RemoveModel { kind, folder } => {
            let body = match kind {
                ModelKind::Ocr => text(Msg::SettingsModelRemoveOcr),
                ModelKind::Ai => fill_template(
                    lang.text(Msg::SettingsModelRemoveAi),
                    &[
                        ("{file}", ncrs_ai::LOCAL_MODEL.name),
                        ("{size}", &size_shown(ncrs_ai::LOCAL_MODEL.size, lang)),
                        (
                            "{folder}",
                            &folder
                                .as_deref()
                                .map(|dir| dir.to_string_lossy())
                                .unwrap_or_default(),
                        ),
                    ],
                ),
            };
            (
                text(Msg::SettingsModelRemoveTitle),
                body,
                None,
                Msg::SettingsRemove,
            )
        }
        Asking::RemoveAccount(id) => {
            let (name, kind) = saved_accounts(view.state)
                .into_iter()
                .find(|account| &account.id == id)
                .map_or((String::new(), MailKind::Imap), |account| {
                    (account.name, account.kind)
                });
            let counts = view.facts.mail.of(id);
            (
                fill_template(
                    lang.text(Msg::SettingsAccountsRemoveTitle),
                    &[("{name}", &name)],
                ),
                remove_question_text(&name, counts, lang),
                remove_note_text(kind, counts, lang),
                Msg::SettingsServersRemove,
            )
        }
        Asking::LeaveFolders(leave) => (
            text(Msg::SettingsAccountsLeaveFoldersTitle),
            fill_template(
                lang.text(Msg::SettingsAccountsLeaveFoldersQuestion),
                &[("{mails}", &leave.mails.to_string())],
            ),
            None,
            Msg::SettingsAccountsLeaveFoldersConfirm,
        ),
        Asking::ResetColors => (
            text(Msg::SettingsLookResetTitle),
            reset_question_text(view),
            None,
            Msg::SettingsLookResetConfirm,
        ),
    };
    confirm_dialog(
        Confirm {
            title,
            body,
            note: None,
            list: note.map(|remark| kit::dim(remark, palette)),
            cancel: ConfirmButton::new(
                lang.text(Msg::DialogCancel),
                Some(lang.text(Msg::SpaceKeyNameEscape)),
            ),
            confirm: ConfirmButton::new(lang.text(confirm), None),
            tone: Tone::Danger,
            focus: open.buttons.focus(),
            on_cancel: SettingsMessage::Answer(false),
            on_confirm: SettingsMessage::Answer(true),
            window,
            lang,
            size: DialogSize::Small,
            hint: None,
        },
        palette,
    )
}
