//! How every question of these pages looks: Cancel left, a ring round the button that has the
//! keyboard and Enter written on it.

use iced::{Element, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, focus_ring, Confirm, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::kit::{self, Tone};

use crate::message::Message;
use crate::page_list::ENTER_KEY;

/// A small question of a title and a text; `no` and `yes` are the two buttons.
pub fn confirm<'a>(
    title: String,
    body: String,
    no: (Msg, Message),
    yes: (Msg, Message, Tone),
    (focus, window, lang): (ConfirmFocus, Size, Language),
) -> Confirm<'a, Message> {
    Confirm {
        title,
        body,
        note: None,
        list: None,
        cancel: ConfirmButton::new(lang.text(no.0), None),
        confirm: ConfirmButton::new(lang.text(yes.0), None),
        tone: yes.2,
        focus,
        on_cancel: no.1,
        on_confirm: yes.1,
        window,
        lang,
        size: DialogSize::Small,
        hint: None,
    }
}

pub fn dialog<'a>(mut asked: Confirm<'a, Message>, palette: &Palette) -> Element<'a, Message> {
    let focused = match asked.focus {
        ConfirmFocus::Cancel => &mut asked.cancel,
        ConfirmFocus::Confirm => &mut asked.confirm,
    };
    focused.key = Some(ENTER_KEY.to_owned());
    confirm_dialog(asked, palette)
}

/// An answer of a question that is no dialog of its own form.
pub fn answer<'a, M: Clone + 'a>(
    label: &str,
    message: Option<M>,
    tone: Tone,
    has_keys: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let button = if has_keys {
        kit::enter_button(label, message, tone, palette)
    } else {
        kit::button(label, message, tone, palette)
    };
    focus_ring(button, has_keys, palette)
}
