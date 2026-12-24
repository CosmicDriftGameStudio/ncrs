//! The keyboard on the settings tab: two areas, the list of pages and the rows
//! of the page. A pure function turns a key into what happens, from the same
//! list of rows the page draws its focus frame by.

use ncrs_config::SettingsFeature;
use ncrs_ui_kit::page::keys::{PageKey, Step as Move};
use ncrs_ui_kit::page::tab_stops::{BarKey, TabStop, TabStops};
use ncrs_ui_kit::setting_rows::RowKey;
use ncrs_ui_kit::splitter::{Axis, PaneSide, SplitMessage};

use crate::panes::Split;
use crate::settings::SEARCH_FIELD_ID;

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
    /// A text field has the keyboard: in the rows the field of the row, so Tab stays in the
    /// page, in the list of pages the search above it.
    pub field: bool,
    /// The button of a row with several that Enter presses.
    pub button: usize,
}

impl Focus {
    /// The search above the list of pages has the keyboard.
    pub const SEARCH: Self = Self {
        area: Area::Pages,
        row: 0,
        open: None,
        field: true,
        button: 0,
    };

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
    Page(PageKey),
    /// Backspace: takes a color back or removes the row.
    Back,
}

const LEFT: PageKey = PageKey::Side {
    right: false,
    coarse: false,
};
const RIGHT: PageKey = PageKey::Side {
    right: true,
    coarse: false,
};

/// The rows of a form differ in height, so a page of them is a fixed number.
const PAGE_STEP: isize = 10;

const STOPS: [TabStop<Area, Split>; 3] = [
    TabStop::Area(Area::Pages),
    TabStop::Bar(Split::Nav, Axis::Columns, PaneSide::Start),
    TabStop::Area(Area::Rows),
];

/// What the list of pages shows while the keyboard moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub listed: Vec<SettingsFeature>,
    /// The page on show; none while the search finds nothing.
    pub current: Option<SettingsFeature>,
    /// The search field holds a text.
    pub searched: bool,
    /// The row to start on when the keys enter the page.
    pub first_hit: Option<usize>,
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
    /// The handle between the list and the page moves.
    pub split: Option<SplitMessage<Split>>,
    /// The text of the search goes.
    pub clear_search: bool,
}

impl<M: Clone> Step<M> {
    fn to(focus: Focus) -> Self {
        Self {
            focus,
            select: None,
            press: None,
            focus_field: None,
            release_field: false,
            split: None,
            clear_search: false,
        }
    }

    fn letting_go_of_the_field(focus: Focus) -> Self {
        Self {
            release_field: true,
            ..Self::to(focus)
        }
    }

    fn pressing(message: &M, focus: Focus) -> Self {
        Self {
            press: Some(message.clone()),
            ..Self::to(focus)
        }
    }
}

/// The step for `key`; `None` leaves the key to the tab as it was (Escape
/// closes it, Left does nothing). `rows` are the rows of the page that have a key.
pub fn step<M: Clone>(
    focus: Focus,
    key: FocusKey,
    shown: &Shown,
    rows: &[RowKey<M>],
) -> Option<Step<M>> {
    let current = rows.get(focus.row.min(rows.len().saturating_sub(1)));
    let row_takes_every_key = focus.area == Area::Rows
        && match current {
            Some(RowKey::Dropdown { .. }) => focus.open.is_some(),
            Some(RowKey::Tones { .. }) => true,
            _ => false,
        };
    if let (FocusKey::Page(page_key), false) = (key, row_takes_every_key) {
        if let Some(step) = walked(focus, page_key, shown, rows) {
            return Some(step);
        }
    }
    match (focus.area, key) {
        (Area::Pages, FocusKey::Page(page_key)) => step_in_pages(focus, page_key, shown, rows),
        (Area::Pages | Area::Bar, _) => None,
        (Area::Rows, _) => current.map_or_else(
            || Some(Step::to(Focus::default())),
            |_| step_in_rows(focus, key, rows),
        ),
    }
}

/// What Tab, the handle and the search key do, the same in both areas.
fn walked<M: Clone>(
    focus: Focus,
    key: PageKey,
    shown: &Shown,
    rows: &[RowKey<M>],
) -> Option<Step<M>> {
    // Without rows the page is no stop of its own.
    let stops = STOPS
        .get(..STOPS.len() - usize::from(rows.is_empty()))
        .unwrap_or_default();
    let mut walk = TabStops::new(focus.area);
    if focus.area == Area::Bar {
        walk.go_to(Area::Pages);
        let _ = walk.key(PageKey::NextStop { back: false }, stops);
    }
    match walk.key(key, stops) {
        BarKey::Split(message) => Some(Step {
            split: Some(message),
            ..Step::to(focus)
        }),
        BarKey::Done => Some(Step::letting_go_of_the_field(
            if walk.bar(stops).is_some() {
                Focus {
                    area: Area::Bar,
                    ..Focus::default()
                }
            } else if walk.area(stops) == Area::Rows {
                into_the_rows(shown, rows)
            } else {
                Focus::default()
            },
        )),
        BarKey::NotMine if key == PageKey::Find => Some(Step {
            focus_field: Some(SEARCH_FIELD_ID),
            ..Step::to(Focus::SEARCH)
        }),
        BarKey::NotMine => None,
    }
}

/// Where the keys start in the page. A page of files puts the cursor on the first file, not on
/// the button above it.
fn into_the_rows<M>(shown: &Shown, rows: &[RowKey<M>]) -> Focus {
    let first_file = || {
        rows.iter()
            .position(|row| matches!(row, RowKey::Marking { .. }))
    };
    Focus::in_rows(shown.first_hit.or_else(first_file).unwrap_or(0))
}

/// Where a step leads from `at` in a list of `count`; it stops at the ends.
fn moved(at: usize, count: usize, step: Move) -> usize {
    at.saturating_add_signed(step.rows(PAGE_STEP))
        .min(count.saturating_sub(1))
}

fn step_in_pages<M: Clone>(
    focus: Focus,
    key: PageKey,
    shown: &Shown,
    rows: &[RowKey<M>],
) -> Option<Step<M>> {
    let to_the_list = Step::letting_go_of_the_field(Focus::default());
    match key {
        PageKey::Move(step) => {
            let at = shown
                .listed
                .iter()
                .position(|&page| Some(page) == shown.current)?;
            let next = moved(at, shown.listed.len(), step);
            let select = (next != at).then(|| shown.listed.get(next).copied())?;
            Some(Step {
                select,
                ..Step::to(focus)
            })
        }
        // No page is left to go to: one press is enough to see all of them again.
        PageKey::Escape if focus.field && shown.searched && shown.listed.is_empty() => Some(Step {
            select: shown.current,
            clear_search: true,
            ..to_the_list
        }),
        PageKey::Enter | PageKey::Escape if focus.field => Some(to_the_list),
        PageKey::Enter | PageKey::Space | RIGHT if !rows.is_empty() => {
            Some(Step::to(into_the_rows(shown, rows)))
        }
        PageKey::Escape if shown.searched => Some(Step {
            select: shown.current,
            clear_search: true,
            ..Step::to(Focus::default())
        }),
        _ => None,
    }
}

/// The tones of an open color picker: an arrow moves over the grid and chooses the tone it
/// lands on, so the preview follows; the edges lead on to the neighbouring rows.
fn step_in_tones<M: Clone>(
    focus: Focus,
    key: PageKey,
    row: usize,
    row_count: usize,
    tones: (&[M], usize),
    outcome: (&M, &M),
) -> Step<M> {
    let (cells, columns) = tones;
    let (apply, cancel) = outcome;
    let last = cells.len().saturating_sub(1);
    let at = focus.button.min(last);
    let choose = |tone: usize| Step {
        press: cells.get(tone).cloned(),
        ..Step::to(Focus {
            button: tone,
            ..Focus::in_rows(row)
        })
    };
    let back_to_color = Focus::in_rows(row.saturating_sub(1));
    match key {
        LEFT => choose(at.saturating_sub(1)),
        RIGHT => choose((at + 1).min(last)),
        PageKey::Move(Move::Up) if at >= columns => choose(at - columns),
        PageKey::Move(Move::Up) => Step::to(back_to_color),
        PageKey::Move(Move::Down) if at + columns <= last => choose(at + columns),
        PageKey::Move(Move::Down) => Step::to(Focus::in_rows(moved(row, row_count, Move::Down))),
        PageKey::Space => choose(at),
        PageKey::Enter => Step::pressing(apply, back_to_color),
        PageKey::Escape => Step::pressing(cancel, back_to_color),
        _ => Step::to(focus),
    }
}

/// Backspace takes a color back, from its row or its open picker, and removes a row.
fn step_back<M: Clone>(focus: Focus, row: usize, rows: &[RowKey<M>]) -> Step<M> {
    let color_above = row.checked_sub(1).and_then(|above| rows.get(above));
    match (rows.get(row), color_above) {
        (Some(RowKey::Removable { remove, .. }), _) => Step::pressing(remove, Focus::in_rows(row)),
        (
            Some(RowKey::Color {
                reset: Some(reset), ..
            }),
            _,
        ) => Step::pressing(reset, Focus::in_rows(row)),
        (
            Some(RowKey::Tones { .. }),
            Some(RowKey::Color {
                reset: Some(reset), ..
            }),
        ) => Step::pressing(reset, Focus::in_rows(row - 1)),
        (Some(RowKey::Tones { .. }), _) => Step::to(focus),
        _ => Step::to(Focus::in_rows(row)),
    }
}

fn step_in_rows<M: Clone>(focus: Focus, key: FocusKey, rows: &[RowKey<M>]) -> Option<Step<M>> {
    let row = focus.row.min(rows.len().saturating_sub(1));
    let current = rows.get(row)?;
    let here = Focus::in_rows(row);
    let on_button = |button: usize| Step::to(Focus { button, ..here });
    let pressing = |message: &M| Step::pressing(message, here);
    if let (Some(highlighted), RowKey::Dropdown { choices, .. }) = (focus.open, current) {
        return Some(step_in_open_list(here, highlighted, key, choices));
    }
    let FocusKey::Page(page_key) = key else {
        return Some(step_back(focus, row, rows));
    };
    if let RowKey::Tones {
        cells,
        columns,
        apply,
        cancel,
    } = current
    {
        return Some(step_in_tones(
            focus,
            page_key,
            row,
            rows.len(),
            (cells, *columns),
            (apply, cancel),
        ));
    }
    let pressed = match (page_key, current) {
        (PageKey::Space, RowKey::Marking { mark, .. }) => return Some(pressing(mark)),
        (PageKey::Space, RowKey::Grid { cells, .. }) => {
            return Some(Step {
                press: cells.get(focus.button).cloned(),
                ..on_button(focus.button)
            })
        }
        (PageKey::Space, _) => PageKey::Enter,
        (other, _) => other,
    };
    Some(match (pressed, current) {
        (PageKey::Move(step), _) => {
            Step::letting_go_of_the_field(Focus::in_rows(moved(row, rows.len(), step)))
        }
        (PageKey::Escape, _) => Step::letting_go_of_the_field(Focus::default()),
        (LEFT, RowKey::Grid { cells, fold }) => {
            let at = focus.button.min(cells.len().saturating_sub(1));
            at.checked_sub(1).map_or_else(|| pressing(fold), on_button)
        }
        (RIGHT, RowKey::Grid { cells, .. }) => {
            on_button((focus.button + 1).min(cells.len().saturating_sub(1)))
        }
        (PageKey::Enter, RowKey::Grid { fold, .. }) => pressing(fold),
        (LEFT, RowKey::Choice { previous, .. }) => pressing(previous),
        (RIGHT | PageKey::Enter, RowKey::Choice { next, .. }) => pressing(next),
        (
            LEFT,
            RowKey::Dropdown {
                choices, selected, ..
            },
        ) => choices
            .get(selected.wrapping_sub(1))
            .map_or_else(|| Step::to(here), pressing),
        (
            RIGHT,
            RowKey::Dropdown {
                choices, selected, ..
            },
        ) => choices
            .get(selected + 1)
            .map_or_else(|| Step::to(here), pressing),
        (PageKey::Enter, RowKey::Dropdown { selected, .. }) => Step::to(Focus {
            open: Some(*selected),
            ..here
        }),
        (LEFT, RowKey::Buttons(_) | RowKey::Removable { .. }) if focus.button > 0 => {
            on_button(focus.button - 1)
        }
        (
            RIGHT,
            RowKey::Buttons(messages)
            | RowKey::Removable {
                buttons: messages, ..
            },
        ) => on_button((focus.button + 1).min(messages.len().saturating_sub(1))),
        (
            PageKey::Enter,
            RowKey::Buttons(messages)
            | RowKey::Removable {
                buttons: messages, ..
            },
        ) => {
            let button = focus.button.min(messages.len().saturating_sub(1));
            Step {
                press: messages.get(button).cloned(),
                ..on_button(button)
            }
        }
        (
            LEFT,
            RowKey::Fold {
                is_open: true,
                close,
                ..
            },
        ) => pressing(close),
        (RIGHT, RowKey::Fold { open, .. }) => pressing(open),
        (LEFT, _) => Step::letting_go_of_the_field(Focus::default()),
        (RIGHT, _) => Step::to(here),
        (
            PageKey::Enter,
            RowKey::Press(message)
            | RowKey::Marking { press: message, .. }
            | RowKey::Fold { press: message, .. }
            | RowKey::Color { press: message, .. },
        ) => pressing(message),
        (PageKey::Enter, RowKey::Text(id)) => Step {
            focus_field: Some(id),
            ..Step::to(Focus {
                field: true,
                ..here
            })
        },
        _ => return None,
    })
}

/// A key the open list has no use for closes it.
fn step_in_open_list<M: Clone>(
    here: Focus,
    highlighted: usize,
    key: FocusKey,
    choices: &[M],
) -> Step<M> {
    match key {
        FocusKey::Page(PageKey::Move(step)) => Step::to(Focus {
            open: Some(moved(highlighted, choices.len(), step)),
            ..here
        }),
        FocusKey::Page(PageKey::Enter | PageKey::Space) => Step {
            press: choices.get(highlighted).cloned(),
            ..Step::to(here)
        },
        _ => Step::to(here),
    }
}

#[cfg(test)]
// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
mod tests {
    use super::*;
    use crate::message::SettingsMessage;
    use ncrs_ui_kit::splitter::{Direction, Step as Size};
    use SettingsFeature::{Columns, Language, Look};

    const UP: FocusKey = FocusKey::Page(PageKey::Move(Move::Up));
    const DOWN: FocusKey = FocusKey::Page(PageKey::Move(Move::Down));
    const HOME: FocusKey = FocusKey::Page(PageKey::Move(Move::First));
    const TO_LEFT: FocusKey = FocusKey::Page(LEFT);
    const TO_RIGHT: FocusKey = FocusKey::Page(RIGHT);
    const ENTER: FocusKey = FocusKey::Page(PageKey::Enter);
    const ESCAPE: FocusKey = FocusKey::Page(PageKey::Escape);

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

    fn shown(current: SettingsFeature) -> Shown {
        Shown {
            listed: vec![Look, Language, Columns],
            current: Some(current),
            searched: false,
            first_hit: None,
        }
    }

    const IN_ROWS: fn(usize) -> Focus = Focus::in_rows;

    fn pages(key: FocusKey, current: SettingsFeature) -> Option<Step<SettingsMessage>> {
        step(Focus::default(), key, &shown(current), &rows())
    }

    fn in_rows(row: usize, key: FocusKey) -> Step<SettingsMessage> {
        step(IN_ROWS(row), key, &shown(Look), &rows()).expect("handled")
    }

    const ON_BAR: Focus = Focus {
        area: Area::Bar,
        row: 0,
        open: None,
        field: false,
        button: 0,
    };

    fn on_bar(key: FocusKey) -> Step<SettingsMessage> {
        step(ON_BAR, key, &shown(Look), &rows()).expect("handled")
    }

    #[test]
    fn on_the_handle_escape_goes_back_to_the_list_and_the_side_arrows_nudge_it() {
        assert_eq!(on_bar(ESCAPE).focus, Focus::default());
        assert_eq!(on_bar(DOWN).focus, ON_BAR);
        assert_eq!(on_bar(DOWN).split, None);
        let nudged = on_bar(TO_RIGHT);
        assert_eq!(nudged.focus, ON_BAR);
        assert!(matches!(
            nudged.split,
            Some(SplitMessage::Nudge(Split::Nav, _, Direction::Wider))
        ));
    }

    #[test]
    fn shift_arrows_belong_to_the_handle_alone_and_home_resets_it() {
        let coarse = |right| {
            FocusKey::Page(PageKey::Side {
                right,
                coarse: true,
            })
        };
        for (right, direction) in [(true, Direction::Wider), (false, Direction::Narrower)] {
            assert_eq!(
                on_bar(coarse(right)).split,
                Some(SplitMessage::Nudge(Split::Nav, Size::Coarse, direction))
            );
            assert!(pages(coarse(right), Look).is_none());
            assert!(step(IN_ROWS(0), coarse(right), &shown(Look), &rows()).is_none());
        }
        assert_eq!(on_bar(HOME).split, Some(SplitMessage::Reset(Split::Nav)));
    }

    #[test]
    fn up_and_down_in_the_list_open_the_neighbour_page() {
        assert_eq!(pages(DOWN, Look).unwrap().select, Some(Language));
        assert_eq!(pages(UP, Columns).unwrap().select, Some(Language));
        assert_eq!(pages(UP, Look), None);
        assert_eq!(pages(DOWN, Columns), None);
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
        step(focus, key, &shown(Look), &rows).expect("handled")
    }

    #[test]
    fn left_and_right_choose_the_button_of_a_row() {
        assert_eq!(on_button(0, TO_RIGHT).focus.button, 1);
        assert_eq!(on_button(1, TO_RIGHT).focus.button, 1);
        assert_eq!(on_button(1, TO_LEFT).focus.button, 0);
        assert_eq!(on_button(1, TO_LEFT).focus.area, Area::Rows);
    }

    #[test]
    fn left_on_the_first_button_goes_back_to_the_pages() {
        assert_eq!(on_button(0, TO_LEFT).focus.area, Area::Pages);
    }

    #[test]
    fn enter_presses_the_chosen_button_and_a_row_change_resets_it() {
        assert_eq!(on_button(0, ENTER).press, Some(SettingsMessage::Toggle));
        let second = on_button(1, ENTER);
        assert_eq!(second.press, Some(SettingsMessage::ToggleFileListTags));
        assert_eq!(second.focus.button, 1);
        assert_eq!(on_button(1, DOWN).focus.button, 0);
        assert_eq!(on_button(1, UP).focus.button, 0);
    }

    #[test]
    fn right_goes_into_the_page_to_its_first_row() {
        assert_eq!(pages(TO_RIGHT, Look).unwrap().focus, IN_ROWS(0));
        assert_eq!(pages(ENTER, Look).unwrap().focus, IN_ROWS(0));
    }

    #[test]
    fn a_page_without_rows_keeps_the_keyboard_in_the_list() {
        let none = step(
            Focus::default(),
            TO_RIGHT,
            &shown(Look),
            &[] as &[RowKey<SettingsMessage>],
        );
        assert_eq!(none, None);
    }

    #[test]
    fn escape_in_the_list_is_left_to_the_tab() {
        assert_eq!(pages(ESCAPE, Look), None);
    }

    #[test]
    fn up_and_down_in_the_rows_stop_at_the_ends() {
        assert_eq!(in_rows(0, UP).focus, IN_ROWS(0));
        assert_eq!(in_rows(1, DOWN).focus, IN_ROWS(2));
        assert_eq!(in_rows(3, DOWN).focus, IN_ROWS(3));
    }

    #[test]
    fn left_and_right_change_a_choice() {
        assert_eq!(in_rows(0, TO_LEFT).press, Some(SettingsMessage::Close));
        assert_eq!(in_rows(0, TO_RIGHT).press, Some(SettingsMessage::Toggle));
        assert_eq!(in_rows(0, TO_LEFT).focus, IN_ROWS(0));
    }

    #[test]
    fn left_on_any_other_row_goes_back_to_the_list() {
        assert_eq!(in_rows(1, TO_LEFT).focus, Focus::default());
        assert_eq!(in_rows(2, TO_LEFT).focus, Focus::default());
    }

    #[test]
    fn escape_goes_back_to_the_list_and_lets_go_of_a_field() {
        let back = in_rows(2, ESCAPE);
        assert_eq!(back.focus, Focus::default());
        assert!(back.release_field);
    }

    #[test]
    fn escape_in_the_search_clears_it_at_once_when_nothing_was_found() {
        let search = |listed: Vec<SettingsFeature>| Shown {
            current: listed.first().copied(),
            listed,
            searched: true,
            first_hit: None,
        };
        let press =
            |shown: &Shown| step_in_pages(Focus::SEARCH, PageKey::Escape, shown, &rows()).unwrap();
        let nothing = press(&search(Vec::new()));
        assert!(nothing.clear_search && nothing.release_field);
        let found = press(&search(vec![Look]));
        assert!(!found.clear_search && found.release_field);
    }

    #[test]
    fn enter_presses_and_focuses_a_text_field() {
        assert_eq!(
            in_rows(1, ENTER).press,
            Some(SettingsMessage::ToggleFileListTags)
        );
        assert_eq!(in_rows(2, ENTER).focus_field, Some("field"));
    }

    #[test]
    fn leaving_a_field_with_up_or_down_moves_to_the_next_row() {
        let up = in_rows(2, UP);
        assert_eq!((up.focus, up.release_field), (IN_ROWS(1), true));
    }

    fn open_at(highlighted: usize) -> Focus {
        Focus {
            open: Some(highlighted),
            ..IN_ROWS(3)
        }
    }

    fn in_open_list(highlighted: usize, key: FocusKey) -> Step<SettingsMessage> {
        step(open_at(highlighted), key, &shown(Look), &rows()).expect("handled")
    }

    #[test]
    fn enter_opens_a_dropdown_on_its_current_value() {
        assert_eq!(in_rows(3, ENTER).focus, open_at(1));
    }

    #[test]
    fn in_an_open_list_up_and_down_choose_and_enter_takes_the_row() {
        assert_eq!(in_open_list(1, DOWN).focus, open_at(2));
        assert_eq!(in_open_list(2, DOWN).focus, open_at(2));
        assert_eq!(in_open_list(0, UP).focus, open_at(0));
        let taken = in_open_list(2, ENTER);
        assert_eq!(taken.press, Some(SettingsMessage::ToggleFileListTags));
        assert_eq!(taken.focus, IN_ROWS(3));
    }

    #[test]
    fn escape_closes_the_list_and_stays_on_the_row() {
        assert_eq!(in_open_list(2, ESCAPE).focus, IN_ROWS(3));
    }

    #[test]
    fn left_and_right_change_a_dropdown_without_opening_it() {
        assert_eq!(in_rows(3, TO_LEFT).press, Some(SettingsMessage::Close));
        assert_eq!(
            in_rows(3, TO_RIGHT).press,
            Some(SettingsMessage::ToggleFileListTags)
        );
    }

    #[test]
    fn a_text_field_row_marks_the_field_as_having_the_keys() {
        assert!(in_rows(2, ENTER).focus.field);
        assert!(!in_rows(2, UP).focus.field);
    }

    fn on_fold(is_open: bool, key: FocusKey) -> Step<SettingsMessage> {
        let rows = vec![RowKey::Fold {
            is_open,
            press: SettingsMessage::Toggle,
            open: SettingsMessage::ToggleFileListTags,
            close: SettingsMessage::Close,
        }];
        step(IN_ROWS(0), key, &shown(Look), &rows).expect("handled")
    }

    #[test]
    fn right_opens_a_fold_left_closes_it_and_enter_presses() {
        assert_eq!(
            on_fold(false, TO_RIGHT).press,
            Some(SettingsMessage::ToggleFileListTags)
        );
        assert_eq!(on_fold(true, TO_LEFT).press, Some(SettingsMessage::Close));
        assert_eq!(on_fold(false, TO_LEFT).focus, Focus::default());
        assert_eq!(on_fold(false, ENTER).press, Some(SettingsMessage::Toggle));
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
        step(focus, key, &shown(Look), &rows).expect("handled")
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
        assert_eq!(on_tone(0, TO_RIGHT).focus.button, 1);
        assert_eq!(on_tone(0, TO_RIGHT).press, Some(SettingsMessage::Close));
        assert_eq!(on_tone(4, UP).focus.button, 1);
        assert_eq!(on_tone(1, DOWN).focus.button, 4);
    }

    #[test]
    fn the_edges_of_the_tones_lead_to_the_neighbouring_rows() {
        assert_eq!(on_tone(1, UP).focus, IN_ROWS(0));
        assert_eq!(on_tone(4, DOWN).focus, IN_ROWS(2));
    }

    #[test]
    fn enter_applies_and_escape_cancels_the_picker_and_both_return_to_the_color() {
        let applied = on_tone(2, ENTER);
        assert_eq!(applied.press, Some(SettingsMessage::ToggleFileListTags));
        assert_eq!(applied.focus, IN_ROWS(0));
        let cancelled = on_tone(2, ESCAPE);
        assert_eq!(cancelled.press, Some(SettingsMessage::Toggle));
        assert_eq!(cancelled.focus, IN_ROWS(0));
    }

    #[test]
    fn enter_on_a_color_opens_the_picker_and_backspace_resets_it() {
        assert_eq!(
            with_picker(IN_ROWS(0), ENTER).press,
            Some(SettingsMessage::Toggle)
        );
        assert_eq!(
            with_picker(IN_ROWS(0), FocusKey::Back).press,
            Some(SettingsMessage::Close)
        );
        assert_eq!(with_picker(IN_ROWS(2), FocusKey::Back).press, None);
    }
}
