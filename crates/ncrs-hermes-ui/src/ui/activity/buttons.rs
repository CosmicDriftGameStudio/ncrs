//! The buttons of the detail pane in the order the keyboard walks them, and the one that has the
//! keyboard.

use std::cell::RefCell;

use iced::alignment;
use iced::widget::Row;

use ncrs_ui_kit::kit::{self, Tone};

use super::*;

/// The id of what the keyboard is on in the detail pane, for scrolling it into view.
pub const IN_VIEW_ID: &str = "activity-detail-focus";

/// Collects the message of every button that can be pressed while the detail pane is built, and
/// frames the one the keyboard is on.
pub struct DetailButtons {
    focus: Option<usize>,
    /// The answer the keyboard is on while a question is up.
    pub(in crate::ui::activity) answer: Option<ConfirmFocus>,
    messages: RefCell<Vec<Message>>,
}

impl DetailButtons {
    pub(in crate::ui::activity) fn new(focus: Option<usize>, answer: Option<ConfirmFocus>) -> Self {
        Self {
            focus,
            answer,
            messages: RefCell::new(Vec::new()),
        }
    }

    pub(in crate::ui::activity) fn into_messages(self) -> Vec<Message> {
        self.messages.into_inner()
    }

    /// `button` as it is, or with the frame of the keyboard when it is the one in focus. A
    /// disabled one is skipped by the keyboard.
    pub(in crate::ui::activity) fn take<'a>(
        &self,
        button: Element<'a, Message>,
        message: Option<&Message>,
        palette: &Palette,
    ) -> Element<'a, Message> {
        let Some(pressed) = message else {
            return button;
        };
        let at = self.messages.borrow().len();
        self.messages.borrow_mut().push(pressed.clone());
        let has_focus = self.focus == Some(at);
        let framed = kit::focused_frame(button, has_focus, palette);
        if has_focus {
            container(framed).id(IN_VIEW_ID).into()
        } else {
            framed
        }
    }

    pub(in crate::ui::activity) fn button<'a>(
        &self,
        label: &str,
        message: Option<Message>,
        tone: Tone,
        palette: &Palette,
    ) -> Element<'a, Message> {
        self.take(
            kit::button(label, message.clone(), tone, palette),
            message.as_ref(),
            palette,
        )
    }

    /// The buttons of a row side by side.
    pub(in crate::ui::activity) fn strip<'a>(
        &self,
        buttons: Vec<RowButton<Message>>,
        palette: &Palette,
    ) -> Element<'a, Message> {
        let drawn = buttons
            .into_iter()
            .map(|button| self.button(&button.label, button.message, button.tone, palette));
        Row::with_children(drawn)
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center)
            .into()
    }

    /// A file of a run with the button that shows it.
    pub(in crate::ui::activity) fn file_row<'a>(
        &self,
        path: &Path,
        place: String,
        lang: Language,
        palette: &Palette,
    ) -> SettingRow<'a, Message> {
        let show = self.button(
            lang.text(Msg::HermesPagesShowFile),
            Some(send(ActivityMessage::ShowFile(path.to_path_buf()))),
            Tone::Secondary,
            palette,
        );
        SettingRow {
            list_indent: Some(0.0),
            ..SettingRow::text(file_name(path), Some(place), show)
        }
    }

    pub(in crate::ui::activity) fn enter_button<'a>(
        &self,
        label: &str,
        message: Option<Message>,
        tone: Tone,
        palette: &Palette,
    ) -> Element<'a, Message> {
        self.take(
            kit::enter_button(label, message.clone(), tone, palette),
            message.as_ref(),
            palette,
        )
    }
}
