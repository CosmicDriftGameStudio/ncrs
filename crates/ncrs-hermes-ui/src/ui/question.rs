//! How every question of these pages looks: Cancel left, a ring round the button that has the
//! keyboard and Enter written on it.

use iced::{Element, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::activity_rows::{stacked_question, InlineQuestion, QuestionTone};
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

/// The question before a run, or one mail of it, is taken back: which one it is, what the undo will
/// do and what the two buttons send.
pub fn undo<'a>(
    title: Msg,
    detail: String,
    preview: String,
    fine_print: Option<String>,
    (cancel, confirm): (Message, Message),
    (focus, lang, palette): (Option<ConfirmFocus>, Language, &Palette),
) -> Element<'a, Message> {
    let button = |label, message, tone, side| {
        let has_keys = focus == Some(side);
        answer(lang.text(label), Some(message), tone, has_keys, palette)
    };
    stacked_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: lang.text(title).to_owned(),
            detail: Some(detail),
            lines: vec![preview],
            fine_print: fine_print.into_iter().collect(),
            head_link: None,
            note: None,
            buttons: vec![
                button(
                    Msg::ActivityPageUndo,
                    confirm,
                    Tone::Secondary,
                    ConfirmFocus::Confirm,
                ),
                button(
                    Msg::DialogCancel,
                    cancel,
                    Tone::Primary,
                    ConfirmFocus::Cancel,
                ),
            ],
        },
        palette,
    )
}
