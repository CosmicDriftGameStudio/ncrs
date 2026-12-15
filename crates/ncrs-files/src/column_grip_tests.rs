//! The grip at a column edge of the file list header, in a view that is built
//! again after every message.

use std::collections::HashSet;
use std::path::PathBuf;

use iced::{Point, Size};
use ncrs_core::{Column, PanelSide};
use ncrs_i18n::Language;
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::running_view::RunningView;

use crate::ctx::{ColumnSettings, ViewCtx};
use crate::message::PanelMessage;
use crate::panel::PanelState;
use crate::view::view;

const WINDOW: Size = Size::new(1740.0, 1000.0);

type Running = RunningView<
    PanelState,
    PanelMessage,
    iced::Renderer,
    fn(&PanelState) -> iced::Element<'_, PanelMessage, iced::Theme, iced::Renderer>,
    fn(&mut PanelState, PanelMessage),
>;

fn the_view(state: &PanelState) -> iced::Element<'_, PanelMessage, iced::Theme, iced::Renderer> {
    // Leaked once per test: the view borrows what it is given for as long as it lives.
    let noted: &'static HashSet<PathBuf> = Box::leak(Box::default());
    view(
        state,
        ViewCtx {
            side: PanelSide::Left,
            lang: Language::English,
            palette: ThemePreset::Cosmic.palette(),
            is_active: true,
            visible_rows: 20,
            compare_marks: None,
            hermes_cell: None,
            columns: ColumnSettings::STANDARD,
            special_folders: &[],
            noted,
            header_drag: None,
            size_run: None,
            mail_origin: None,
            today: crate::mail_origin::tests::today(),
        },
    )
}

/// Only what changes the view: which grip the pointer is on.
fn the_update(state: &mut PanelState, message: PanelMessage) {
    if let PanelMessage::HeaderGripHover { column, .. } = message {
        state.grip_hovered = column;
    }
}

#[tokio::test]
async fn a_double_click_on_a_grip_resets_it_though_the_view_is_built_again_after_each_message() {
    let state = PanelState::new(PathBuf::from("/"));
    let mut running = Running::new(state, WINDOW, the_view, the_update)
        .await
        .expect("the tiny-skia renderer");
    let hovered = |view: &Running| {
        view.seen().iter().any(|message| {
            matches!(
                message,
                PanelMessage::HeaderGripHover {
                    column: Some(Column::Size),
                    ..
                }
            )
        })
    };
    let mut found = None;
    'rows: for y in (2..40).step_by(4) {
        for x in (0..1740).step_by(2) {
            running.at(Point::new(x as f32, y as f32));
            if hovered(&running) {
                found = Some(Point::new(x as f32, y as f32));
                break 'rows;
            }
        }
    }
    let at = found.expect("no grip at the size column");
    running.double_click(at);
    assert!(
        running
            .seen()
            .iter()
            .any(|message| matches!(message, PanelMessage::HeaderResetWidth(Column::Size))),
        "no reset arrived; got {:?}",
        running.seen()
    );
    assert!(
        !running
            .seen()
            .iter()
            .any(|message| matches!(message, PanelMessage::HeaderPressed { .. })),
        "a press on the grip must not be a click on the title"
    );
}
