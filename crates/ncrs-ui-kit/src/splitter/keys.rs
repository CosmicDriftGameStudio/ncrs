//! What the keys do on a bar that has the keyboard.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use super::pane::{Axis, Direction, PaneSide, Step};
use super::state::SplitMessage;

/// The arrows move the bar of `id` by [`Step::Fine`], with Shift by
/// [`Step::Coarse`]; Home resets it. Left and Right move a bar between
/// columns, Up and Down one between rows: the arrow that points away from
/// the pane makes it larger. Other keys are the tab's.
pub fn key_message<Id>(
    id: Id,
    axis: Axis,
    side: PaneSide,
    key: &Key,
    modifiers: Modifiers,
) -> Option<SplitMessage<Id>> {
    let step = if modifiers == Modifiers::SHIFT {
        Step::Coarse
    } else if modifiers.is_empty() {
        Step::Fine
    } else {
        return None;
    };
    let named = match key.as_ref() {
        Key::Named(named) => named,
        _ => return None,
    };
    // Whether the arrow points to where the end of the pane's side lies.
    let towards_end = match (axis, named) {
        (Axis::Columns, Named::ArrowRight) | (Axis::Rows, Named::ArrowDown) => true,
        (Axis::Columns, Named::ArrowLeft) | (Axis::Rows, Named::ArrowUp) => false,
        (_, Named::Home) if modifiers.is_empty() => return Some(SplitMessage::Reset(id)),
        _ => return None,
    };
    let direction = if towards_end == (side == PaneSide::Start) {
        Direction::Wider
    } else {
        Direction::Narrower
    };
    Some(SplitMessage::Nudge(id, step, direction))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(
        axis: Axis,
        side: PaneSide,
        named: Named,
        modifiers: Modifiers,
    ) -> Option<SplitMessage<u8>> {
        key_message(1, axis, side, &Key::Named(named), modifiers)
    }

    #[test]
    fn the_arrow_away_from_the_pane_makes_it_larger_and_shift_takes_the_big_step() {
        let none = Modifiers::empty();
        assert_eq!(
            press(Axis::Columns, PaneSide::Start, Named::ArrowRight, none),
            Some(SplitMessage::Nudge(1, Step::Fine, Direction::Wider))
        );
        assert_eq!(
            press(
                Axis::Columns,
                PaneSide::End,
                Named::ArrowRight,
                Modifiers::SHIFT
            ),
            Some(SplitMessage::Nudge(1, Step::Coarse, Direction::Narrower))
        );
        assert_eq!(
            press(Axis::Rows, PaneSide::Start, Named::ArrowUp, none),
            Some(SplitMessage::Nudge(1, Step::Fine, Direction::Narrower))
        );
        assert_eq!(
            press(Axis::Rows, PaneSide::End, Named::ArrowUp, none),
            Some(SplitMessage::Nudge(1, Step::Fine, Direction::Wider))
        );
    }

    #[test]
    fn home_resets_and_the_wrong_axis_and_other_keys_are_left_alone() {
        let none = Modifiers::empty();
        assert_eq!(
            press(Axis::Rows, PaneSide::Start, Named::Home, none),
            Some(SplitMessage::Reset(1))
        );
        assert_eq!(
            press(Axis::Columns, PaneSide::Start, Named::ArrowUp, none),
            None
        );
        assert_eq!(
            press(Axis::Rows, PaneSide::Start, Named::ArrowLeft, none),
            None
        );
        assert_eq!(
            press(Axis::Columns, PaneSide::Start, Named::Tab, none),
            None
        );
        assert_eq!(
            press(
                Axis::Columns,
                PaneSide::Start,
                Named::ArrowRight,
                Modifiers::CTRL
            ),
            None
        );
    }
}
