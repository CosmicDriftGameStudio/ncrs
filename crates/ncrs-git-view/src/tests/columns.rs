//! Dragging the bars between the commit columns.

use iced::Point;
use ncrs_ui_kit::git_rows::{CommitColumn, CommitColumns};
use ncrs_ui_kit::splitter::{Resized, SplitMessage};
use ncrs_ui_kit::theme::size;

use super::{opened, send};
use crate::{Action, Message, State};

fn column_message(message: SplitMessage<CommitColumn>) -> Message {
    Message::ColumnSplit(message)
}

fn drag_column(state: &mut State, column: CommitColumn, from: f32, to: f32) -> Option<Action> {
    send(state, column_message(SplitMessage::Pressed(column)));
    send(
        state,
        column_message(SplitMessage::Moved(Point::new(from, 0.0))),
    );
    send(
        state,
        column_message(SplitMessage::Moved(Point::new(to, 0.0))),
    );
    send(state, column_message(SplitMessage::Released))
}

#[test]
fn dragging_a_column_bar_resizes_it_and_reports_the_width_once() {
    let mut state = opened(&["aaaaaaa"], 0);
    let standard = CommitColumns::STANDARD;
    assert_eq!(
        drag_column(&mut state, CommitColumn::Author, 500.0, 450.0),
        Some(Action::ColumnResized(Resized {
            id: CommitColumn::Author,
            size: Some(standard.author + 50),
        })),
        "dragging left widens the column on the right of the bar"
    );
    assert_eq!(
        send(&mut state, column_message(SplitMessage::Released)),
        None
    );
}

#[test]
fn a_column_stops_at_the_kit_minimum_and_has_no_fixed_maximum() {
    let mut state = opened(&["aaaaaaa"], 0);
    assert_eq!(
        drag_column(&mut state, CommitColumn::Sha, 100.0, 5_000.0),
        Some(Action::ColumnResized(Resized {
            id: CommitColumn::Sha,
            size: Some(size::COLUMN_MIN as u16),
        }))
    );
    let Some(Action::ColumnResized(Resized {
        size: Some(widest), ..
    })) = drag_column(&mut state, CommitColumn::Sha, 5_000.0, -5_000.0)
    else {
        panic!("a width was reported");
    };
    assert!(
        widest > CommitColumns::STANDARD.sha * 3,
        "the room of the list is the limit: {widest}"
    );
}

#[test]
fn a_double_click_on_a_column_bar_forgets_its_width() {
    let mut state = opened(&["aaaaaaa"], 0);
    assert_eq!(
        send(
            &mut state,
            column_message(SplitMessage::Reset(CommitColumn::Date))
        ),
        Some(Action::ColumnResized(Resized {
            id: CommitColumn::Date,
            size: None,
        }))
    );
}

#[test]
fn escape_lets_go_of_a_dragged_column() {
    let mut state = opened(&["aaaaaaa"], 0);
    send(
        &mut state,
        column_message(SplitMessage::Pressed(CommitColumn::Author)),
    );
    send(&mut state, Message::Escape);
    assert!(!state.column_split.is_dragging());
}
