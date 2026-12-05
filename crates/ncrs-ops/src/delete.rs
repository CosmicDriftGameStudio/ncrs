//! The confirmation dialog for F8 and Shift+F8.
//!
//! The two variants differ in more than wording. Moving to the trash can be
//! undone, so its default button, the one Enter presses, is the action. Deleting
//! for good cannot be, so there the default is "Cancel" and the dialog says why.

use iced::widget::column;
use iced::{Element, Size};

use ncrs_i18n::{FuturamaName, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{self, DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

use crate::message::OpsMessage;

const SIZE: DialogSize = DialogSize::Medium;

/// The buttons from left to right: cancel is `0`, confirm is `1`, rightmost.
pub const CANCEL_FOCUS: usize = 0;
pub const CONFIRM_FOCUS: usize = 1;

/// The button Enter presses when the dialog opens. The permanent dialog starts
/// on Cancel, so a reflex Enter never deletes for good.
pub const fn default_focus(permanent: bool) -> usize {
    if permanent {
        CANCEL_FOCUS
    } else {
        CONFIRM_FOCUS
    }
}

/// `focus` is the button Enter would press.
///
/// `subject` is the entry name or the count line, already worded by the caller
/// because it needs the number of entries.
pub fn view<'a>(
    subject: &str,
    permanent: bool,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let (title, confirm_label) = if permanent {
        (
            lang.text(Msg::DeleteTitlePermanent),
            lang.text(Msg::DeleteConfirmPermanent),
        )
    } else {
        if cfg!(target_os = "windows") {
            (
                lang.text(Msg::DeleteTitleTrashWindows),
                lang.text(Msg::DeleteConfirmTrashWindows),
            )
        } else {
            (
                lang.text(Msg::DeleteTitleTrash),
                lang.text(Msg::DeleteConfirmTrash),
            )
        }
    };

    let line_chars = frame::content_chars(SIZE, window, 0.0);
    let names = kit::name_list(
        subject
            .lines()
            .map(|line| format::ellipsize_middle(line, line_chars))
            .collect(),
        None,
        None,
        palette,
    );
    let mut content = column![names].spacing(spacing::LINE_GAP);
    if permanent {
        content = content.push(kit::error_line(
            lang.text(if cfg!(target_os = "windows") {
                Msg::DeleteWarningPermanentWindows
            } else {
                Msg::DeleteWarningPermanent
            }),
            palette,
        ));
    }

    if !permanent {
        content = content.push(kit::dim(
            lang.text(if cfg!(target_os = "windows") {
                Msg::DeleteNoteTrashWindows
            } else {
                Msg::DeleteNoteTrash
            })
            .to_owned(),
            palette,
        ));
    }

    let confirm_tone = if permanent {
        Tone::Danger
    } else {
        Tone::Primary
    };
    let mut frame = Frame::new(title, content, SIZE, window, lang, palette);
    if !permanent {
        frame = frame.title_theme(lang.futurama_name(FuturamaName::ActionDelete));
    }
    frame
        .buttons(vec![
            if focus == CANCEL_FOCUS && !permanent {
                kit::enter_button(
                    lang.text(Msg::DialogCancel),
                    Some(OpsMessage::DeleteCancel),
                    Tone::Primary,
                    palette,
                )
            } else {
                kit::button(
                    lang.text(Msg::DialogCancel),
                    Some(OpsMessage::DeleteCancel),
                    Tone::filled_if(focus == CANCEL_FOCUS),
                    palette,
                )
            },
            if focus == CONFIRM_FOCUS && !permanent {
                kit::enter_button(
                    confirm_label,
                    Some(OpsMessage::DeleteConfirm),
                    confirm_tone,
                    palette,
                )
            } else {
                kit::button(
                    confirm_label,
                    Some(OpsMessage::DeleteConfirm),
                    confirm_tone,
                    palette,
                )
            },
        ])
        .on_close(OpsMessage::DeleteCancel)
        // The permanent dialog starts on Cancel, so Enter does not confirm.
        .hints(KeyHints {
            enter: !permanent,
            tab: true,
        })
        .tab_between_buttons()
        .into_element()
}
