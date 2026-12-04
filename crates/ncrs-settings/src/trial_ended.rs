//! The dialog after the first action that the ended trial held back in a
//! session. The app owns the state and says what the buttons do.

use iced::widget::{column, container, row};
use iced::{Element, Length, Size};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::frame::{DialogSize, Frame, PageHint};
use ncrs_ui_kit::info_card::{check_line, dot_line};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::caps_label;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{self, spacing};

const SIZE: DialogSize = DialogSize::Large;

const KEYS: &[PageHint] = &[
    PageHint {
        key: kit::ENTER_KEY,
        verb: Msg::StoreDialogKeyEnter,
    },
    PageHint {
        key: "Tab",
        verb: Msg::StoreDialogKeyTab,
    },
    PageHint {
        key: "Tab \u{21b5}",
        verb: Msg::StoreDialogKeyBuys,
    },
];

/// The buttons from left to right as Tab reaches them.
pub const LATER_FOCUS: usize = 0;
pub const BUY_FOCUS: usize = 1;
pub const RESTORE_FOCUS: usize = 2;

/// What the user wanted to do when the trial held it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Copy,
    Move,
    Delete,
    Other,
}

/// "3 files were not copied. Nothing has changed in your files."
pub fn refused_sentence(refused: Refused, count: usize, name: &str, lang: Language) -> String {
    let (one, many) = match refused {
        Refused::Copy => (Msg::StoreDialogCopiedOne, Msg::StoreDialogCopiedMany),
        Refused::Move => (Msg::StoreDialogMovedOne, Msg::StoreDialogMovedMany),
        Refused::Delete => (Msg::StoreDialogDeletedOne, Msg::StoreDialogDeletedMany),
        Refused::Other => (Msg::StoreDialogOther, Msg::StoreDialogOther),
    };
    let first = if count > 1 {
        fill_template(lang.text(many), &[("{count}", &count.to_string())])
    } else {
        fill_template(lang.text(one), &[("{name}", name)])
    };
    format!("{first} {}", lang.text(Msg::StoreDialogNothingChanged))
}

/// What a press on each button sends.
#[derive(Debug)]
pub struct TrialEndedButtons<M> {
    pub later: M,
    pub buy: M,
    pub restore: M,
}

fn focus_tone(focused: bool) -> Tone {
    if focused {
        Tone::Focused
    } else {
        Tone::Secondary
    }
}

/// `focus` is the button Enter presses; the dialog opens on "Later".
pub fn trial_ended_dialog<'a, M: Clone + 'a>(
    sentence: &str,
    price: Option<&str>,
    focus: usize,
    buttons: TrialEndedButtons<M>,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let works = [
        Msg::StoreDialogWorksView,
        Msg::StoreDialogWorksSearch,
        Msg::StoreDialogWorksHermes,
        Msg::StoreDialogWorksPlan,
    ]
    .map(|line| check_line(kit::paragraph(lang.text(line), palette), palette));
    let needs = [
        Msg::StoreDialogNeedsTransfer,
        Msg::StoreDialogNeedsCreate,
        Msg::StoreDialogNeedsFiling,
        Msg::StoreDialogNeedsQuestions,
        Msg::StoreDialogNeedsNotes,
    ]
    .map(|line| dot_line(kit::paragraph(lang.text(line), palette), palette));
    let lists = row![
        column![
            caps_label(lang.text(Msg::StoreDialogWorksTitle), palette.dim_text),
            kit::stack(works)
        ]
        .spacing(spacing::M)
        .width(Length::FillPortion(1)),
        theme::vertical_rule(palette.border_inactive),
        column![
            caps_label(lang.text(Msg::StoreDialogNeedsTitle), palette.dim_text),
            kit::stack(needs)
        ]
        .spacing(spacing::M)
        .width(Length::FillPortion(1)),
    ]
    .spacing(spacing::XL);
    let boxed_lists = container(lists)
        .padding(spacing::L)
        .width(Length::Fill)
        .style(theme::outlined(palette));
    let body = column![
        kit::paragraph(sentence.to_owned(), palette),
        boxed_lists,
        kit::stack([
            kit::dim(lang.text(Msg::StoreDialogModel), palette),
            kit::dim(
                fill_template(
                    lang.text(Msg::StoreDialogLater),
                    &[("{field}", lang.text(Msg::StoreBadgeExpired))],
                ),
                palette
            ),
            kit::dim(lang.text(Msg::StoreDialogRestoreHint), palette),
        ]),
    ]
    .spacing(spacing::L);
    let buy_label = match price {
        Some(shown_price) => fill_template(
            lang.text(Msg::StoreButtonBuyPrice),
            &[("{price}", shown_price)],
        ),
        None => lang.text(Msg::StoreButtonBuy).to_owned(),
    };
    Frame::new(
        lang.text(Msg::StoreDialogTitle),
        body,
        SIZE,
        window,
        lang,
        palette,
    )
    .start_buttons(vec![kit::button(
        lang.text(Msg::StoreButtonRestore),
        Some(buttons.restore),
        focus_tone(focus == RESTORE_FOCUS),
        palette,
    )])
    .buttons(vec![
        kit::key_button(
            lang.text(Msg::StoreDialogLaterButton),
            "Esc",
            Some(buttons.later),
            focus_tone(focus == LATER_FOCUS),
            palette,
        ),
        kit::button(&buy_label, Some(buttons.buy), Tone::Primary, palette),
    ])
    .under_keys(KEYS)
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sentence_names_the_action_and_the_count() {
        let sentence = refused_sentence(Refused::Copy, 3, "a.txt", Language::English);
        assert!(
            sentence.starts_with("3 files were not copied."),
            "{sentence}"
        );
        let one = refused_sentence(Refused::Delete, 1, "a.txt", Language::German);
        assert!(one.starts_with("Eine Datei wurde nicht gelöscht."), "{one}");
        assert!(one.ends_with("nichts geändert."), "{one}");
    }
}
