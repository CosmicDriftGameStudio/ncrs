//! The buttons of the detail pane in the order the keyboard walks them, and the one that has the
//! keyboard.

use std::cell::RefCell;

use ncrs_ui_kit::kit::{self, Tone};

use super::*;
use crate::ui::question;

/// Collects the message of every button that can be pressed while the detail pane is built, and
/// frames the one the keyboard is on.
pub struct DetailButtons {
    focus: Option<usize>,
    /// The answer the keyboard is on while a question is up.
    answer: Option<ConfirmFocus>,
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
        kit::focused_frame(button, self.focus == Some(at), palette)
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

    /// An answer of a question: Enter is written on the one the keyboard is on.
    pub(in crate::ui::activity) fn answer<'a>(
        &self,
        side: ConfirmFocus,
        label: &str,
        message: Message,
        tone: Tone,
        palette: &Palette,
    ) -> Element<'a, Message> {
        question::answer(
            label,
            Some(message),
            tone,
            self.answer == Some(side),
            palette,
        )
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
