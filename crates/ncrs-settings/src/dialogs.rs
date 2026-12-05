//! The question before a model is removed. The app draws it over the page.

use iced::{Element, Size};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::palette::Palette;

use crate::facts::ModelKind;
use crate::message::SettingsMessage;
use crate::settings::view::SettingsView;

type Message = SettingsMessage;

const SIZE: DialogSize = DialogSize::Small;

/// The question before the files of a model are deleted.
pub fn remove_model_dialog<'a>(
    kind: ModelKind,
    folder: Option<&std::path::Path>,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let question = match kind {
        ModelKind::Ocr => lang.text(Msg::SettingsModelRemoveOcr).to_owned(),
        ModelKind::Ai => fill_template(
            lang.text(Msg::SettingsModelRemoveAi),
            &[
                ("{file}", ncrs_ai::LOCAL_MODEL.name),
                (
                    "{size}",
                    &ncrs_ui_kit::format::size_shown(ncrs_ai::LOCAL_MODEL.size, lang),
                ),
                (
                    "{folder}",
                    &folder.map_or_else(String::new, |dir| dir.to_string_lossy().into_owned()),
                ),
            ],
        ),
    };
    Frame::new(
        lang.text(Msg::SettingsModelRemoveTitle),
        kit::paragraph(question, palette),
        SIZE,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::DialogCancel),
            Some(SettingsMessage::CancelRemoveModel),
            Tone::Primary,
            palette,
        ),
        kit::button(
            lang.text(Msg::SettingsRemove),
            Some(SettingsMessage::ConfirmRemoveModel),
            Tone::DangerOutline,
            palette,
        ),
    ])
    .on_close(SettingsMessage::CancelRemoveModel)
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

/// The dialog the open page asks for, if any.
pub fn open_dialog<'a>(view: &SettingsView<'a>, window: Size) -> Option<Element<'a, Message>> {
    let (state, lang, palette) = (view.state, view.lang, view.palette);
    if let Some(card) = state
        .account
        .as_ref()
        .filter(|card| !card.inline && !crate::accounts::connect_view::shows_sign_in_row(card))
    {
        return Some(crate::accounts::view::card_dialog(
            card, window, lang, palette,
        ));
    }
    if let Some(id) = &state.account_to_remove {
        let (name, kind) = crate::accounts::saved_accounts(state)
            .into_iter()
            .find(|account| &account.id == id)
            .map(|account| (account.name, account.kind))
            .unwrap_or((String::new(), ncrs_config::config::MailKind::Imap));
        return Some(crate::accounts::view::remove_dialog(
            &name,
            kind,
            view.facts.mail.of(id),
            window,
            lang,
            palette,
        ));
    }
    if let Some(leave) = &state.folders_to_leave {
        return Some(crate::accounts::view::leave_folders_dialog(
            leave, window, lang, palette,
        ));
    }
    state.model_to_remove.map(|kind| {
        remove_model_dialog(
            kind,
            state.model_to_remove_in.as_deref(),
            window,
            lang,
            palette,
        )
    })
}
