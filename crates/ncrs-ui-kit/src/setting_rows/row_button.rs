//! What a settings row carries for the keyboard and its buttons.

use iced::widget::{container, Row};
use iced::{alignment, Element};

use crate::kit::{self, Check, Tone};
use crate::palette::Palette;
use crate::theme::{self, spacing};
use ncrs_i18n::{Language, Msg};

use super::{on_cursor, status_text};

/// What the keyboard can do on a row; a row without one is skipped by it.
#[derive(Debug, Clone, PartialEq)]
pub enum RowKey<M> {
    /// Enter and Space press the row's button, switch or opener.
    Press(M),
    /// A choice among a few values: Left and Right change it, Enter and
    /// Space step on to the next one.
    Choice { previous: M, next: M },
    /// A text field: Enter and Space focus it.
    Text(&'static str),
    /// A dropdown: Enter and Space open its list, Up and Down choose in it,
    /// Enter takes the highlighted row and Escape closes it; Left and Right
    /// change the value without opening it. `choices` is what picking each
    /// of `labels` sends.
    Dropdown {
        labels: Vec<String>,
        choices: Vec<M>,
        selected: usize,
    },
    /// A row with several buttons: Left and Right choose one, Enter and
    /// Space press it. Left on the first goes back to the list of pages.
    Buttons(Vec<M>),
    /// A row of buttons whose Backspace presses `remove`: a list entry the user takes away.
    Removable { buttons: Vec<M>, remove: M },
    /// A row that folds: Enter and Space press it, Right opens what it holds
    /// and Left closes it. Left on a closed row goes back to the list of pages.
    Fold {
        is_open: bool,
        press: M,
        open: M,
        close: M,
    },
    /// A file in a list: Enter presses `press`, Space sends `mark`.
    Marking { press: M, mark: M },
    /// A grid of switches under a row that folds (the folders of an account): Left and Right
    /// choose a cell, Space switches it, Enter folds the row. Left on the first cell folds it too.
    Grid { cells: Vec<M>, fold: M },
    /// A color row: Enter and Space press it, Backspace resets it where it can be reset.
    Color { press: M, reset: Option<M> },
    /// The tones of an open color picker, `columns` to a line: the arrows move over them and
    /// choose the tone they land on, Enter takes the choice and Escape drops it.
    Tones {
        cells: Vec<M>,
        columns: usize,
        apply: M,
        cancel: M,
    },
}

impl<M> RowKey<M> {
    /// The same key for the messages of the page around.
    pub fn map<N>(self, wrap: impl Fn(M) -> N) -> RowKey<N> {
        match self {
            Self::Press(message) => RowKey::Press(wrap(message)),
            Self::Choice { previous, next } => RowKey::Choice {
                previous: wrap(previous),
                next: wrap(next),
            },
            Self::Text(id) => RowKey::Text(id),
            Self::Buttons(messages) => RowKey::Buttons(messages.into_iter().map(wrap).collect()),
            Self::Removable { buttons, remove } => RowKey::Removable {
                buttons: buttons.into_iter().map(&wrap).collect(),
                remove: wrap(remove),
            },
            Self::Marking { press, mark } => RowKey::Marking {
                press: wrap(press),
                mark: wrap(mark),
            },
            Self::Fold {
                is_open,
                press,
                open,
                close,
            } => RowKey::Fold {
                is_open,
                press: wrap(press),
                open: wrap(open),
                close: wrap(close),
            },
            Self::Dropdown {
                labels,
                choices,
                selected,
            } => RowKey::Dropdown {
                labels,
                choices: choices.into_iter().map(wrap).collect(),
                selected,
            },
            Self::Grid { cells, fold } => RowKey::Grid {
                cells: cells.into_iter().map(&wrap).collect(),
                fold: wrap(fold),
            },
            Self::Color { press, reset } => RowKey::Color {
                press: wrap(press),
                reset: reset.map(&wrap),
            },
            Self::Tones {
                cells,
                columns,
                apply,
                cancel,
            } => RowKey::Tones {
                cells: cells.into_iter().map(&wrap).collect(),
                columns,
                apply: wrap(apply),
                cancel: wrap(cancel),
            },
        }
    }
}

/// Where the keyboard is on a page: the number of the row among those that
/// have a key, and the highlighted row of its list while that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowFocus {
    pub row: usize,
    pub open: Option<usize>,
    /// The button of a row with several that Enter presses.
    pub button: usize,
}

/// A button or tick box of a row; one without a message is off.
#[derive(Debug)]
pub struct RowButton<M> {
    pub label: String,
    pub message: Option<M>,
    pub tone: Tone,
    /// A tick box in this state instead of a button.
    pub check: Option<Check>,
    /// The key that presses the button, shown on a small cap after the label.
    pub key: Option<String>,
    /// What a hover over the button says, for a button without a word of its own.
    pub tip: Option<String>,
}

impl<M: Clone> RowKey<M> {
    /// Left and Right step through `messages`, one per value, and stop at the ends.
    pub fn choice(messages: &[M], selected: usize) -> Option<Self> {
        let last = messages.len().saturating_sub(1);
        let at = |index: usize| messages.get(index.min(last)).cloned();
        Some(Self::Choice {
            previous: at(selected.saturating_sub(1))?,
            next: at(selected + 1)?,
        })
    }
}

impl<M> RowButton<M> {
    pub fn new(label: impl Into<String>, message: Option<M>, tone: Tone) -> Self {
        Self {
            label: label.into(),
            message,
            tone,
            check: None,
            key: None,
            tip: None,
        }
    }

    pub fn with_tip(self, tip: impl Into<String>) -> Self {
        Self {
            tip: Some(tip.into()),
            ..self
        }
    }

    pub fn with_key(self, key: impl Into<String>) -> Self {
        Self {
            key: Some(key.into()),
            ..self
        }
    }

    pub fn check(state: Check, message: Option<M>) -> Self {
        Self {
            check: Some(state),
            ..Self::new("", message, Tone::Secondary)
        }
    }

    pub(in crate::setting_rows) fn reachable(&self) -> bool {
        self.message.is_some()
    }
}

/// What the keyboard presses, one message per reachable button.
pub fn pressable<M: Clone>(buttons: &[RowButton<M>]) -> Vec<M> {
    buttons
        .iter()
        .filter(|button| button.reachable())
        .filter_map(|button| button.message.clone())
        .collect()
}

/// The look of a button of `tone` in a row: on the cursor row every button is drawn in the ink of
/// that row, the marked one filled with it.
pub const fn row_tone(tone: Tone, on_cursor_row: bool, is_marked: bool) -> Tone {
    match (on_cursor_row, is_marked) {
        (true, true) => Tone::OnAccentMarked,
        (true, false) => Tone::OnAccent,
        (false, _) => tone,
    }
}

/// A tick box and the words `after` it. On the cursor row the box is the thing Enter presses and
/// drawn like the marked button of a row.
pub(in crate::setting_rows) fn tick<'a, M: Clone + 'a>(
    on: bool,
    on_press: M,
    after: Option<Element<'a, M>>,
    on_cursor_row: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let state = if on { Check::On } else { Check::Off };
    let checkbox = RowButton::check(state, Some(on_press));
    let marked = on_cursor_row.then_some(0);
    Row::new()
        .push(button_row(None, &[checkbox], marked, palette))
        .extend(after)
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// The tick box with the word "on" or "off", as the cursor row or a plain one draws it.
pub fn switch_on_row<'a, M: Clone + 'a>(
    on: bool,
    on_press: M,
    lang: Language,
    on_cursor_row: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let word = lang.text(if on {
        Msg::SettingsOn
    } else {
        Msg::SettingsOff
    });
    let ink = on_cursor(palette, on_cursor_row).dim_text;
    let after = Some(status_text(word.to_owned(), ink));
    tick(on, on_press, after, on_cursor_row, palette)
}

/// `leading` and the buttons side by side; the `marked`th of those that are
/// on is highlighted. With `marked` the row has the cursor.
pub fn button_row<'a, M: Clone + 'a>(
    leading: Option<Element<'a, M>>,
    buttons: &[RowButton<M>],
    marked: Option<usize>,
    palette: &Palette,
) -> Element<'a, M> {
    button_row_after(0, leading, buttons, marked, palette)
}

/// [`button_row`] for a row whose first `before` keys are not among `buttons` (a tick, the name
/// that folds): `marked` counts the keys of the whole row.
pub fn button_row_after<'a, M: Clone + 'a>(
    before: usize,
    leading: Option<Element<'a, M>>,
    buttons: &[RowButton<M>],
    marked: Option<usize>,
    palette: &Palette,
) -> Element<'a, M> {
    let on_cursor_row = marked.is_some();
    let mut on = before;
    let mut strip = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(lead) = leading {
        strip = strip.push(lead);
    }
    for button in buttons {
        let is_marked = button.reachable() && marked == Some(on);
        on += usize::from(button.reachable());
        let tone = row_tone(button.tone, on_cursor_row, is_marked);
        let drawn: Element<'a, M> = match button.check {
            Some(state) if on_cursor_row => {
                let tick = kit::checkbox_on_cursor(state, button.message.clone(), palette);
                if is_marked {
                    container(tick)
                        .padding(spacing::XS)
                        .style(theme::cursor_row_marked_box(palette))
                        .into()
                } else {
                    tick
                }
            }
            Some(state) => kit::checkbox(state, button.message.clone(), palette),
            None => match &button.key {
                Some(key) => {
                    kit::key_button(&button.label, key, button.message.clone(), tone, palette)
                }
                None => kit::button(&button.label, button.message.clone(), tone, palette),
            },
        };
        strip = strip.push(match &button.tip {
            Some(tip) => kit::tooltip(
                drawn,
                tip.clone(),
                iced::widget::tooltip::Position::Bottom,
                palette,
            ),
            None => drawn,
        });
    }
    strip.into()
}
