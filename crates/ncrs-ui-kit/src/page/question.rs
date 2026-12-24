//! The keys of a question. One that destroys something starts on Cancel, unless undo brings it
//! back.

use crate::confirm::ConfirmFocus;
use crate::kit::Tone;
use crate::page::keys::PageKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "a question that was answered has to close"]
pub enum Answer {
    Yes,
    No,
    /// The question stays.
    Open,
}

/// Which button of an open question has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Question {
    focus: ConfirmFocus,
}

impl Question {
    /// `tone` is the look of the confirm button.
    pub const fn new(tone: Tone) -> Self {
        let focus = match tone {
            Tone::Danger | Tone::DangerOutline => ConfirmFocus::Cancel,
            Tone::Primary
            | Tone::Secondary
            | Tone::OnAccent
            | Tone::OnAccentMarked
            | Tone::Warning
            | Tone::Focused => ConfirmFocus::Confirm,
        };
        Self { focus }
    }

    /// Whatever its look, Enter confirms: undo takes the answer back.
    pub const fn undoable() -> Self {
        Self {
            focus: ConfirmFocus::Confirm,
        }
    }

    /// Starts on `focus` whatever the look of the button says.
    pub const fn starting_on(focus: ConfirmFocus) -> Self {
        Self { focus }
    }

    pub const fn focus(&self) -> ConfirmFocus {
        self.focus
    }

    pub const fn key(&mut self, key: PageKey) -> Answer {
        match key {
            PageKey::Escape => Answer::No,
            PageKey::Enter => match self.focus {
                ConfirmFocus::Cancel => Answer::No,
                ConfirmFocus::Confirm => Answer::Yes,
            },
            PageKey::Side { .. } | PageKey::NextStop { .. } => {
                self.focus = match self.focus {
                    ConfirmFocus::Cancel => ConfirmFocus::Confirm,
                    ConfirmFocus::Confirm => ConfirmFocus::Cancel,
                };
                Answer::Open
            }
            PageKey::Space
            | PageKey::Move(_)
            | PageKey::Extend(_)
            | PageKey::MarkAll
            | PageKey::Find
            | PageKey::Menu => Answer::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::keys::Step;

    #[test]
    fn enter_alone_never_confirms_what_destroys_something() {
        for tone in [Tone::Danger, Tone::DangerOutline] {
            let mut question = Question::new(tone);
            assert_eq!(question.focus(), ConfirmFocus::Cancel);
            assert_eq!(question.key(PageKey::Enter), Answer::No);
        }
    }

    #[test]
    fn any_other_question_starts_on_confirm() {
        for tone in [Tone::Primary, Tone::Secondary, Tone::Warning] {
            assert_eq!(Question::new(tone).key(PageKey::Enter), Answer::Yes);
        }
        assert_eq!(Question::undoable().key(PageKey::Enter), Answer::Yes);
    }

    #[test]
    fn a_question_starts_on_the_button_it_was_told() {
        for (focus, answer) in [
            (ConfirmFocus::Cancel, Answer::No),
            (ConfirmFocus::Confirm, Answer::Yes),
        ] {
            assert_eq!(Question::starting_on(focus).key(PageKey::Enter), answer);
        }
    }

    #[test]
    fn tab_and_the_sides_change_the_button_and_keep_the_question_open() {
        let sides = [false, true].map(|right| PageKey::Side {
            right,
            coarse: false,
        });
        let tabs = [false, true].map(|back| PageKey::NextStop { back });
        for key in sides.into_iter().chain(tabs) {
            let mut question = Question::new(Tone::Danger);
            assert_eq!(question.key(key), Answer::Open);
            assert_eq!(question.focus(), ConfirmFocus::Confirm);
            assert_eq!(question.key(key), Answer::Open);
            assert_eq!(question.focus(), ConfirmFocus::Cancel);
        }
    }

    #[test]
    fn escape_says_no_on_either_button() {
        for tone in [Tone::Danger, Tone::Primary] {
            assert_eq!(Question::new(tone).key(PageKey::Escape), Answer::No);
        }
    }

    #[test]
    fn space_and_the_arrows_do_nothing() {
        let mut question = Question::new(Tone::Danger);
        assert_eq!(question.key(PageKey::Space), Answer::Open);
        assert_eq!(question.key(PageKey::Move(Step::Down)), Answer::Open);
        assert_eq!(question.focus(), ConfirmFocus::Cancel);
    }
}
