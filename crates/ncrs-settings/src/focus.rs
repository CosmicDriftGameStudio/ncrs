//! The keyboard on the settings tab: two areas, the list of pages and the rows
//! of the page. A pure function turns a key into what happens, from the same
//! list of rows the page draws its focus frame by.

use ncrs_config::SettingsFeature;
use ncrs_ui_kit::setting_rows::RowKey;

use crate::message::SettingsMessage;
use crate::panes::Split;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Area {
    #[default]
    Pages,
    /// The handle between the list of pages and the page.
    Bar,
    Rows,
}

/// Where the keyboard is. `row` counts the rows that have a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Focus {
    pub area: Area,
    pub row: usize,
    /// The highlighted row of the open list of a dropdown row.
    pub open: Option<usize>,
    /// A text field of the row has the keyboard, so Tab stays in the page.
    pub field: bool,
    /// The button of a row with several that Enter presses.
    pub button: usize,
}

impl Focus {
    pub fn in_rows(row: usize) -> Self {
        Self {
            area: Area::Rows,
            row,
            ..Self::default()
        }
    }

    /// Where the rows draw their focus, while the keyboard is in them.
    pub fn row_focus(self) -> Option<ncrs_ui_kit::setting_rows::RowFocus> {
        (self.area == Area::Rows).then_some(ncrs_ui_kit::setting_rows::RowFocus {
            row: self.row,
            open: self.open,
            button: self.button,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusKey {
    Up,
    Down,
    Left,
    Right,
    /// Enter, and Space where it does not mean something of its own.
    Press,
    /// Space: switches the cell of a grid; elsewhere it does what Enter does.
    Space,
    Escape,
    /// Backspace: takes a color row back to what it came from; elsewhere it does nothing.
    Back,
    /// Shift+Left and Shift+Right: only the handle between list and page takes them.
    CoarseLeft,
    CoarseRight,
    /// Home: puts the handle back to its default width.
    Home,
}

/// What a key does. Fields not named stay as they are.
#[derive(Debug, Clone, PartialEq)]
pub struct Step<M> {
    pub focus: Focus,
    pub select: Option<SettingsFeature>,
    /// The message of the row's button, switch or choice.
    pub press: Option<M>,
    /// A text field to give the keyboard to.
    pub focus_field: Option<&'static str>,
    /// A text field that may have the keyboard gives it up.
    pub release_field: bool,
}

impl<M: Clone> Step<M> {
    fn to(focus: Focus) -> Self {
        Self {
            focus,
            select: None,
            press: None,
            focus_field: None,
            release_field: false,
        }
    }
}

/// The step for `key`; `None` leaves the key to the tab as it was (Escape
/// closes it, Left and Right do nothing). `listed` are the pages in the list,
/// `current` the one shown and `rows` its rows that have a key.
pub fn step<M: Clone>(
    focus: Focus,
    key: FocusKey,
    listed: &[SettingsFeature],
    current: SettingsFeature,
    rows: &[RowKey<M>],
) -> Option<Step<M>> {
    let handle_only = matches!(
        key,
        FocusKey::CoarseLeft | FocusKey::CoarseRight | FocusKey::Home
    );
    if handle_only && focus.area != Area::Bar {
        return None;
    }
    match focus.area {
        Area::Pages => step_in_pages(key, listed, current, rows),
        Area::Bar => (key == FocusKey::Escape).then(|| Step::to(Focus::default())),
        Area::Rows if rows.is_empty() => Some(Step::to(Focus::default())),
        Area::Rows => Some(step_in_rows(focus, key, rows)),
    }
}

/// What an arrow does on the handle: the same nudge the arrows give any handle.
pub fn bar_message(key: FocusKey) -> Option<SettingsMessage> {
    use iced::keyboard::key::Named;
    use iced::keyboard::Modifiers;
    let (named, modifiers) = match key {
        FocusKey::Left => (Named::ArrowLeft, Modifiers::empty()),
        FocusKey::Right => (Named::ArrowRight, Modifiers::empty()),
        FocusKey::CoarseLeft => (Named::ArrowLeft, Modifiers::SHIFT),
        FocusKey::CoarseRight => (Named::ArrowRight, Modifiers::SHIFT),
        FocusKey::Home => (Named::Home, Modifiers::empty()),
        _ => return None,
    };
    ncrs_ui_kit::splitter::key_message(
        Split::Nav,
        ncrs_ui_kit::splitter::Axis::Columns,
        ncrs_ui_kit::splitter::PaneSide::Start,
        &iced::keyboard::Key::Named(named),
        modifiers,
    )
    .map(SettingsMessage::Split)
}

fn step_in_pages<M: Clone>(
    key: FocusKey,
    listed: &[SettingsFeature],
    current: SettingsFeature,
    rows: &[RowKey<M>],
) -> Option<Step<M>> {
    let at = listed.iter().position(|&page| page == current)?;
    let neighbour = |next: usize| {
        listed.get(next).map(|&page| Step {
            select: Some(page),
            ..Step::to(Focus::default())
        })
    };
    match key {
        FocusKey::Up => neighbour(at.checked_sub(1)?),
        FocusKey::Down => neighbour(at + 1),
        FocusKey::Right | FocusKey::Press | FocusKey::Space if !rows.is_empty() => {
            // A page of files puts the cursor on the first file, not on the button above it.
            let first_file = rows
                .iter()
                .position(|row| matches!(row, RowKey::Marking { .. }))
                .unwrap_or(0);
            Some(Step::to(Focus::in_rows(first_file)))
        }
        FocusKey::Left
        | FocusKey::Right
        | FocusKey::Press
        | FocusKey::Space
        | FocusKey::Escape
        | FocusKey::Back
        | FocusKey::CoarseLeft
        | FocusKey::CoarseRight
        | FocusKey::Home => None,
    }
}

/// The tones of an open color picker: an arrow moves over the grid and chooses the tone it
/// lands on, so the preview follows; the edges lead on to the neighbouring rows.
fn step_in_tones<M: Clone>(
    focus: Focus,
    key: FocusKey,
    row: usize,
    row_count: usize,
    tones: (&[M], usize),
    outcome: (&M, &M),
) -> Step<M> {
    let (cells, columns) = tones;
    let (apply, cancel) = outcome;
    let here = Focus::in_rows(row);
    let last = cells.len().saturating_sub(1);
    let at = focus.button.min(last);
    let choose = |tone: usize| Step {
        press: cells.get(tone).cloned(),
        ..Step::to(Focus {
            button: tone,
            ..here
        })
    };
    let back_to_color = Focus::in_rows(row.saturating_sub(1));
    match key {
        FocusKey::Left => choose(at.saturating_sub(1)),
        FocusKey::Right => choose((at + 1).min(last)),
        FocusKey::Up if at >= columns => choose(at - columns),
        FocusKey::Up => Step::to(back_to_color),
        FocusKey::Down if at + columns <= last => choose(at + columns),
        FocusKey::Down => Step::to(Focus::in_rows((row + 1).min(row_count - 1))),
        FocusKey::Space => choose(at),
        FocusKey::Press => Step {
            press: Some(apply.clone()),
            ..Step::to(back_to_color)
        },
        FocusKey::Escape => Step {
            press: Some(cancel.clone()),
            ..Step::to(back_to_color)
        },
        FocusKey::Back | FocusKey::CoarseLeft | FocusKey::CoarseRight | FocusKey::Home => {
            Step::to(here)
        }
    }
}

fn step_in_rows<M: Clone>(focus: Focus, key: FocusKey, rows: &[RowKey<M>]) -> Step<M> {
    let row = focus.row.min(rows.len().saturating_sub(1));
    let Some(current) = rows.get(row) else {
        return Step::to(Focus::default());
    };
    let here = Focus::in_rows(row);
    let to_pages = Step {
        release_field: true,
        ..Step::to(Focus::default())
    };
    let pressing = |message: &M| Step {
        press: Some(message.clone()),
        ..Step::to(here)
    };
    if let (Some(highlighted), RowKey::Dropdown { choices, .. }) = (focus.open, current) {
        return step_in_open_list(here, highlighted, key, choices);
    }
    if let RowKey::Tones {
        cells,
        columns,
        apply,
        cancel,
    } = current
    {
        let owner_reset = row
            .checked_sub(1)
            .and_then(|above| rows.get(above))
            .and_then(|owner| match owner {
                RowKey::Color { reset, .. } => reset.clone(),
                _ => None,
            });
        if let (FocusKey::Back, Some(reset)) = (key, owner_reset) {
            return Step {
                press: Some(reset),
                ..Step::to(Focus::in_rows(row - 1))
            };
        }
        return step_in_tones(
            focus,
            key,
            row,
            rows.len(),
            (cells, *columns),
            (apply, cancel),
        );
    }
    if let RowKey::Removable { buttons, remove } = current {
        if key == FocusKey::Back {
            return pressing(remove);
        }
        let mut plain = rows.to_vec();
        if let Some(slot) = plain.get_mut(row) {
            *slot = RowKey::Buttons(buttons.clone());
        }
        return step_in_rows(focus, key, &plain);
    }
    if let (FocusKey::Back, RowKey::Color { reset, .. }) = (key, current) {
        return reset.as_ref().map_or_else(|| Step::to(here), pressing);
    }
    if key == FocusKey::Space {
        return match current {
            RowKey::Marking { mark, .. } => pressing(mark),
            RowKey::Grid { cells, .. } => Step {
                press: cells.get(focus.button).cloned(),
                ..Step::to(Focus {
                    button: focus.button,
                    ..here
                })
            },
            _ => step_in_rows(focus, FocusKey::Press, rows),
        };
    }
    match (key, current) {
        (FocusKey::Left, RowKey::Grid { cells, fold }) => {
            let at = focus.button.min(cells.len().saturating_sub(1));
            match at.checked_sub(1) {
                Some(previous) => Step::to(Focus {
                    button: previous,
                    ..here
                }),
                None => pressing(fold),
            }
        }
        (FocusKey::Right, RowKey::Grid { cells, .. }) => Step::to(Focus {
            button: (focus.button + 1).min(cells.len().saturating_sub(1)),
            ..here
        }),
        (FocusKey::Press, RowKey::Grid { fold, .. }) => pressing(fold),
        (FocusKey::Up, _) => Step {
            release_field: true,
            ..Step::to(Focus::in_rows(row.saturating_sub(1)))
        },
        (FocusKey::Down, _) => Step {
            release_field: true,
            ..Step::to(Focus::in_rows((row + 1).min(rows.len() - 1)))
        },
        (FocusKey::Escape, _) => to_pages,
        (FocusKey::Left, RowKey::Choice { previous, .. }) => pressing(previous),
        (
            FocusKey::Left,
            RowKey::Dropdown {
                choices, selected, ..
            },
        ) => choices
            .get(selected.wrapping_sub(1))
            .map_or_else(|| Step::to(here), pressing),
        (FocusKey::Left, RowKey::Buttons(_)) if focus.button > 0 => Step::to(Focus {
            button: focus.button - 1,
            ..here
        }),
        (
            FocusKey::Left,
            RowKey::Fold {
                is_open: true,
                close,
                ..
            },
        ) => pressing(close),
        (FocusKey::Left, _) => to_pages,
        (FocusKey::Right, RowKey::Fold { open, .. }) => pressing(open),
        (FocusKey::Right, RowKey::Buttons(messages)) => Step::to(Focus {
            button: (focus.button + 1).min(messages.len() - 1),
            ..here
        }),
        (FocusKey::Right, RowKey::Choice { next, .. }) => pressing(next),
        (
            FocusKey::Right,
            RowKey::Dropdown {
                choices, selected, ..
            },
        ) => choices
            .get(selected + 1)
            .map_or_else(|| Step::to(here), pressing),
        (FocusKey::Right, _) => Step::to(here),
        (
            FocusKey::Press,
            RowKey::Press(message)
            | RowKey::Marking { press: message, .. }
            | RowKey::Fold { press: message, .. }
            | RowKey::Color { press: message, .. },
        ) => pressing(message),
        (FocusKey::Press, RowKey::Buttons(messages)) => {
            let button = focus.button.min(messages.len() - 1);
            Step {
                press: messages.get(button).cloned(),
                ..Step::to(Focus { button, ..here })
            }
        }
        (FocusKey::Press, RowKey::Choice { next, .. }) => pressing(next),
        (FocusKey::Press, RowKey::Dropdown { selected, .. }) => Step::to(Focus {
            open: Some(*selected),
            ..here
        }),
        (FocusKey::Press, RowKey::Text(id)) => Step {
            focus_field: Some(id),
            ..Step::to(Focus {
                field: true,
                ..here
            })
        },
        // Space was answered above, before this match.
        // The tones and the removable rows took their keys above.
        (
            FocusKey::Space
            | FocusKey::Back
            | FocusKey::CoarseLeft
            | FocusKey::CoarseRight
            | FocusKey::Home,
            _,
        )
        | (FocusKey::Press, RowKey::Tones { .. } | RowKey::Removable { .. }) => Step::to(here),
    }
}

fn step_in_open_list<M: Clone>(
    here: Focus,
    highlighted: usize,
    key: FocusKey,
    choices: &[M],
) -> Step<M> {
    let highlight = |at: usize| {
        Step::to(Focus {
            open: Some(at),
            ..here
        })
    };
    match key {
        FocusKey::Up => highlight(highlighted.saturating_sub(1)),
        FocusKey::Down => highlight((highlighted + 1).min(choices.len().saturating_sub(1))),
        FocusKey::Press | FocusKey::Space => Step {
            press: choices.get(highlighted).cloned(),
            ..Step::to(here)
        },
        FocusKey::Escape
        | FocusKey::Left
        | FocusKey::Right
        | FocusKey::Back
        | FocusKey::CoarseLeft
        | FocusKey::CoarseRight
        | FocusKey::Home => Step::to(here),
    }
}

#[cfg(test)]
// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
mod tests {
    use super::*;
    use SettingsFeature::{Columns, Language, Look};

    fn rows() -> Vec<RowKey<SettingsMessage>> {
        vec![
            RowKey::Choice {
                previous: SettingsMessage::Close,
                next: SettingsMessage::Toggle,
            },
            RowKey::Press(SettingsMessage::ToggleFileListTags),
            RowKey::Text("field"),
            RowKey::Dropdown {
                labels: vec!["a".into(), "b".into(), "c".into()],
                choices: vec![
                    SettingsMessage::Close,
                    SettingsMessage::Toggle,
                    SettingsMessage::ToggleFileListTags,
                ],
                selected: 1,
            },
        ]
    }

    const PAGES: [SettingsFeature; 3] = [Look, Language, Columns];
    const IN_ROWS: fn(usize) -> Focus = Focus::in_rows;

    fn pages(key: FocusKey, current: SettingsFeature) -> Option<Step<SettingsMessage>> {
        step(Focus::default(), key, &PAGES, current, &rows())
    }

    fn in_rows(row: usize, key: FocusKey) -> Step<SettingsMessage> {
        step(IN_ROWS(row), key, &PAGES, Look, &rows()).expect("handled")
    }

    #[test]
    fn on_the_handle_escape_goes_back_to_the_list_and_the_side_arrows_nudge_it() {
        let on_bar = Focus {
            area: Area::Bar,
            ..Focus::default()
        };
        let back = step(on_bar, FocusKey::Escape, &PAGES, Look, &rows()).expect("handled");
        assert_eq!(back.focus, Focus::default());
        assert!(step(on_bar, FocusKey::Down, &PAGES, Look, &rows()).is_none());
        assert!(matches!(
            bar_message(FocusKey::Right),
            Some(SettingsMessage::Split(
                ncrs_ui_kit::splitter::SplitMessage::Nudge(
                    Split::Nav,
                    _,
                    ncrs_ui_kit::splitter::Direction::Wider
                )
            ))
        ));
        assert!(bar_message(FocusKey::Down).is_none());
    }

    #[test]
    fn shift_arrows_and_home_belong_to_the_handle_alone() {
        use ncrs_ui_kit::splitter::{Direction, SplitMessage, Step as Size};
        let coarse = |key| match bar_message(key) {
            Some(SettingsMessage::Split(SplitMessage::Nudge(Split::Nav, size, way))) => {
                Some((size, way))
            }
            _ => None,
        };
        assert_eq!(
            coarse(FocusKey::CoarseRight),
            Some((Size::Coarse, Direction::Wider))
        );
        assert_eq!(
            coarse(FocusKey::CoarseLeft),
            Some((Size::Coarse, Direction::Narrower))
        );
        assert!(matches!(
            bar_message(FocusKey::Home),
            Some(SettingsMessage::Split(SplitMessage::Reset(Split::Nav)))
        ));
        for key in [FocusKey::CoarseLeft, FocusKey::CoarseRight, FocusKey::Home] {
            assert!(step(Focus::default(), key, &PAGES, Look, &rows()).is_none());
            assert!(step(Focus::in_rows(0), key, &PAGES, Look, &rows()).is_none());
        }
    }

    #[test]
    fn up_and_down_in_the_list_open_the_neighbour_page() {
        assert_eq!(pages(FocusKey::Down, Look).unwrap().select, Some(Language));
        assert_eq!(pages(FocusKey::Up, Columns).unwrap().select, Some(Language));
        assert_eq!(pages(FocusKey::Up, Look), None);
        assert_eq!(pages(FocusKey::Down, Columns), None);
    }

    fn on_button(button: usize, key: FocusKey) -> Step<SettingsMessage> {
        let rows = vec![
            RowKey::Press(SettingsMessage::Close),
            RowKey::Buttons(vec![
                SettingsMessage::Toggle,
                SettingsMessage::ToggleFileListTags,
            ]),
        ];
        let focus = Focus {
            button,
            ..IN_ROWS(1)
        };
        step(focus, key, &PAGES, Look, &rows).expect("handled")
    }

    #[test]
    fn left_and_right_choose_the_button_of_a_row() {
        assert_eq!(on_button(0, FocusKey::Right).focus.button, 1);
        assert_eq!(on_button(1, FocusKey::Right).focus.button, 1);
        assert_eq!(on_button(1, FocusKey::Left).focus.button, 0);
        assert_eq!(on_button(1, FocusKey::Left).focus.area, Area::Rows);
    }

    #[test]
    fn left_on_the_first_button_goes_back_to_the_pages() {
        assert_eq!(on_button(0, FocusKey::Left).focus.area, Area::Pages);
    }

    #[test]
    fn enter_presses_the_chosen_button_and_a_row_change_resets_it() {
        assert_eq!(
            on_button(0, FocusKey::Press).press,
            Some(SettingsMessage::Toggle)
        );
        let second = on_button(1, FocusKey::Press);
        assert_eq!(second.press, Some(SettingsMessage::ToggleFileListTags));
        assert_eq!(second.focus.button, 1);
        assert_eq!(on_button(1, FocusKey::Down).focus.button, 0);
        assert_eq!(on_button(1, FocusKey::Up).focus.button, 0);
    }

    #[test]
    fn right_goes_into_the_page_to_its_first_row() {
        assert_eq!(pages(FocusKey::Right, Look).unwrap().focus, IN_ROWS(0));
        assert_eq!(pages(FocusKey::Press, Look).unwrap().focus, IN_ROWS(0));
    }

    #[test]
    fn a_page_without_rows_keeps_the_keyboard_in_the_list() {
        let none = step(
            Focus::default(),
            FocusKey::Right,
            &PAGES,
            Look,
            &[] as &[RowKey<SettingsMessage>],
        );
        assert_eq!(none, None);
    }

    #[test]
    fn escape_in_the_list_is_left_to_the_tab() {
        assert_eq!(pages(FocusKey::Escape, Look), None);
    }

    #[test]
    fn up_and_down_in_the_rows_stop_at_the_ends() {
        assert_eq!(in_rows(0, FocusKey::Up).focus, IN_ROWS(0));
        assert_eq!(in_rows(1, FocusKey::Down).focus, IN_ROWS(2));
        assert_eq!(in_rows(3, FocusKey::Down).focus, IN_ROWS(3));
    }

    #[test]
    fn left_and_right_change_a_choice() {
        assert_eq!(
            in_rows(0, FocusKey::Left).press,
            Some(SettingsMessage::Close)
        );
        assert_eq!(
            in_rows(0, FocusKey::Right).press,
            Some(SettingsMessage::Toggle)
        );
        assert_eq!(in_rows(0, FocusKey::Left).focus, IN_ROWS(0));
    }

    #[test]
    fn left_on_any_other_row_goes_back_to_the_list() {
        assert_eq!(in_rows(1, FocusKey::Left).focus, Focus::default());
        assert_eq!(in_rows(2, FocusKey::Left).focus, Focus::default());
    }

    #[test]
    fn escape_goes_back_to_the_list_and_lets_go_of_a_field() {
        let back = in_rows(2, FocusKey::Escape);
        assert_eq!(back.focus, Focus::default());
        assert!(back.release_field);
    }

    #[test]
    fn enter_presses_and_focuses_a_text_field() {
        assert_eq!(
            in_rows(1, FocusKey::Press).press,
            Some(SettingsMessage::ToggleFileListTags)
        );
        assert_eq!(in_rows(2, FocusKey::Press).focus_field, Some("field"));
    }

    #[test]
    fn leaving_a_field_with_up_or_down_moves_to_the_next_row() {
        let up = in_rows(2, FocusKey::Up);
        assert_eq!((up.focus, up.release_field), (IN_ROWS(1), true));
    }

    fn open_at(highlighted: usize) -> Focus {
        Focus {
            open: Some(highlighted),
            ..IN_ROWS(3)
        }
    }

    fn in_open_list(highlighted: usize, key: FocusKey) -> Step<SettingsMessage> {
        step(open_at(highlighted), key, &PAGES, Look, &rows()).expect("handled")
    }

    #[test]
    fn enter_opens_a_dropdown_on_its_current_value() {
        assert_eq!(in_rows(3, FocusKey::Press).focus, open_at(1));
    }

    #[test]
    fn in_an_open_list_up_and_down_choose_and_enter_takes_the_row() {
        assert_eq!(in_open_list(1, FocusKey::Down).focus, open_at(2));
        assert_eq!(in_open_list(2, FocusKey::Down).focus, open_at(2));
        assert_eq!(in_open_list(0, FocusKey::Up).focus, open_at(0));
        let taken = in_open_list(2, FocusKey::Press);
        assert_eq!(taken.press, Some(SettingsMessage::ToggleFileListTags));
        assert_eq!(taken.focus, IN_ROWS(3));
    }

    #[test]
    fn escape_closes_the_list_and_stays_on_the_row() {
        assert_eq!(in_open_list(2, FocusKey::Escape).focus, IN_ROWS(3));
    }

    #[test]
    fn left_and_right_change_a_dropdown_without_opening_it() {
        assert_eq!(
            in_rows(3, FocusKey::Left).press,
            Some(SettingsMessage::Close)
        );
        assert_eq!(
            in_rows(3, FocusKey::Right).press,
            Some(SettingsMessage::ToggleFileListTags)
        );
    }

    #[test]
    fn a_text_field_row_marks_the_field_as_having_the_keys() {
        assert!(in_rows(2, FocusKey::Press).focus.field);
        assert!(!in_rows(2, FocusKey::Up).focus.field);
    }

    fn on_fold(is_open: bool, key: FocusKey) -> Step<SettingsMessage> {
        let rows = vec![RowKey::Fold {
            is_open,
            press: SettingsMessage::Toggle,
            open: SettingsMessage::ToggleFileListTags,
            close: SettingsMessage::Close,
        }];
        step(IN_ROWS(0), key, &PAGES, Look, &rows).expect("handled")
    }

    #[test]
    fn right_opens_a_fold_left_closes_it_and_enter_presses() {
        assert_eq!(
            on_fold(false, FocusKey::Right).press,
            Some(SettingsMessage::ToggleFileListTags)
        );
        assert_eq!(
            on_fold(true, FocusKey::Left).press,
            Some(SettingsMessage::Close)
        );
        assert_eq!(on_fold(false, FocusKey::Left).focus, Focus::default());
        assert_eq!(
            on_fold(false, FocusKey::Press).press,
            Some(SettingsMessage::Toggle)
        );
    }

    fn with_picker(focus: Focus, key: FocusKey) -> Step<SettingsMessage> {
        let rows = vec![
            RowKey::Color {
                press: SettingsMessage::Toggle,
                reset: Some(SettingsMessage::Close),
            },
            RowKey::Tones {
                cells: vec![SettingsMessage::Close; 6],
                columns: 3,
                apply: SettingsMessage::ToggleFileListTags,
                cancel: SettingsMessage::Toggle,
            },
            RowKey::Press(SettingsMessage::Close),
        ];
        step(focus, key, &PAGES, Look, &rows).expect("handled")
    }

    fn on_tone(tone: usize, key: FocusKey) -> Step<SettingsMessage> {
        with_picker(
            Focus {
                button: tone,
                ..IN_ROWS(1)
            },
            key,
        )
    }

    #[test]
    fn arrows_over_the_tones_choose_the_tone_they_land_on() {
        assert_eq!(on_tone(0, FocusKey::Right).focus.button, 1);
        assert_eq!(
            on_tone(0, FocusKey::Right).press,
            Some(SettingsMessage::Close)
        );
        assert_eq!(on_tone(4, FocusKey::Up).focus.button, 1);
        assert_eq!(on_tone(1, FocusKey::Down).focus.button, 4);
    }

    #[test]
    fn the_edges_of_the_tones_lead_to_the_neighbouring_rows() {
        assert_eq!(on_tone(1, FocusKey::Up).focus, IN_ROWS(0));
        assert_eq!(on_tone(4, FocusKey::Down).focus, IN_ROWS(2));
    }

    #[test]
    fn enter_applies_and_escape_cancels_the_picker_and_both_return_to_the_color() {
        let applied = on_tone(2, FocusKey::Press);
        assert_eq!(applied.press, Some(SettingsMessage::ToggleFileListTags));
        assert_eq!(applied.focus, IN_ROWS(0));
        let cancelled = on_tone(2, FocusKey::Escape);
        assert_eq!(cancelled.press, Some(SettingsMessage::Toggle));
        assert_eq!(cancelled.focus, IN_ROWS(0));
    }

    #[test]
    fn enter_on_a_color_opens_the_picker_and_backspace_resets_it() {
        assert_eq!(
            with_picker(IN_ROWS(0), FocusKey::Press).press,
            Some(SettingsMessage::Toggle)
        );
        assert_eq!(
            with_picker(IN_ROWS(0), FocusKey::Back).press,
            Some(SettingsMessage::Close)
        );
        assert_eq!(with_picker(IN_ROWS(2), FocusKey::Back).press, None);
    }
}
