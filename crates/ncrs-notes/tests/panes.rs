//! The bars of the notes tab: the keys, the focus and what the app is told to save.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::fs;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_i18n::Language;
use ncrs_notes::panes::tab_stops;
use ncrs_notes::store::scan;
use ncrs_notes::tree::RowKey;
use ncrs_notes::{notes_key, update, Action, Area, Ctx, Message, Mode, SavedPanes, Split, State};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::splitter::SplitMessage;

const WIDE: f32 = 1740.0;

fn ctx(saved: SavedPanes) -> Ctx {
    Ctx {
        lang: Language::English,
        window_width: WIDE,
        panes: saved,
    }
}

fn state_in(root: &std::path::Path) -> State {
    fs::write(root.join("Groceries.md"), "Bread\nMilk\n").unwrap();
    let mut state = State::new(root.to_owned());
    state.open = true;
    let ctx = ctx(SavedPanes::default());
    let _ = update(&mut state, Message::Loaded(Box::new(scan(root))), &ctx);
    let _ = update(
        &mut state,
        Message::Pressed(RowKey::Note(root.join("Groceries.md"))),
        &ctx,
    );
    state
}

fn press(state: &State, key: Named, modifiers: Modifiers) -> Option<Message> {
    notes_key(
        state.key_mode(),
        state.editing(),
        &Key::Named(key),
        modifiers,
        false,
    )
}

/// The bar that has the keys.
fn bar(state: &State) -> Option<Split> {
    let stops = tab_stops(state, state.editing());
    state.nav.focus.bar(&stops).map(|(bar, ..)| bar)
}

fn send(state: &mut State, key: Named, modifiers: Modifiers, ctx: &Ctx) -> Option<Action> {
    let message = press(state, key, modifiers)?;
    update(state, message, ctx).1
}

#[test]
fn tab_walks_over_the_list_its_bar_and_the_note_and_shift_tab_goes_the_other_way() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    assert_eq!(state.key_mode(), KeyMode::List);
    assert!(state.has_keys(Area::List));
    for modifiers in [Modifiers::empty(), Modifiers::SHIFT] {
        let mut seen = Vec::new();
        for _ in 0..3 {
            send(&mut state, Named::Tab, modifiers, &ctx);
            seen.push((bar(&state), state.has_keys(Area::Note)));
        }
        if modifiers == Modifiers::SHIFT {
            seen.swap(0, 1);
        }
        assert_eq!(
            seen,
            [(Some(Split::Sidebar), false), (None, true), (None, false)]
        );
        assert!(state.has_keys(Area::List));
    }
}

#[test]
fn the_preview_bar_is_a_stop_only_while_the_preview_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let wide = ctx(SavedPanes::default());
    send(&mut state, Named::Tab, Modifiers::empty(), &wide);
    let _ = update(&mut state, Message::SetMode(Mode::Edit), &wide);
    // Editing gives the keys to the text.
    assert_eq!(bar(&state), None);
    assert!(state.is_typing());
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert!(state.has_keys(Area::List));
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert_eq!(bar(&state), Some(Split::Preview));
    send(&mut state, Named::Tab, Modifiers::empty(), &wide);
    assert!(state.has_keys(Area::List));

    let narrow = Ctx {
        window_width: 900.0,
        ..wide
    };
    send(&mut state, Named::Tab, Modifiers::SHIFT, &narrow);
    assert_eq!(bar(&state), None);
    assert!(state.is_typing());
}

#[test]
fn tab_stays_with_the_text_while_a_note_is_edited() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    let _ = update(&mut state, Message::SetMode(Mode::Edit), &ctx);
    assert_eq!(state.key_mode(), KeyMode::Text);
    assert_eq!(press(&state, Named::Tab, Modifiers::empty()), None);
}

#[test]
fn shift_tab_leaves_the_text_for_the_list_bar_the_list_the_preview_bar_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let wide = ctx(SavedPanes::default());
    let _ = update(&mut state, Message::SetMode(Mode::Edit), &wide);
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert_eq!(bar(&state), Some(Split::Sidebar));
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert!(state.has_keys(Area::List));
    assert_eq!(state.key_mode(), KeyMode::List);
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert_eq!(bar(&state), Some(Split::Preview));
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert!(state.is_typing(), "the text has the keys again");

    // Tab on the bar beside the text goes back to it.
    send(&mut state, Named::Tab, Modifiers::SHIFT, &wide);
    assert_eq!(bar(&state), Some(Split::Sidebar));
    send(&mut state, Named::Tab, Modifiers::empty(), &wide);
    assert!(state.is_typing());
}

#[test]
fn escape_on_a_bar_goes_back_to_the_text_and_does_not_end_the_editing() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    let _ = update(&mut state, Message::SetMode(Mode::Edit), &ctx);
    send(&mut state, Named::Tab, Modifiers::SHIFT, &ctx);
    let action = send(&mut state, Named::Escape, Modifiers::empty(), &ctx);
    assert_eq!(action, None);
    assert_eq!(bar(&state), None);
    assert!(state.is_typing(), "Esc on a bar does not end the editing");
}

#[test]
fn the_arrows_move_the_list_bar_and_the_app_is_told_the_new_width() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    send(&mut state, Named::Tab, Modifiers::empty(), &ctx);
    let standard = ncrs_ui_kit::theme::size::SIDE_PANE;
    let Some(Action::PaneResized(resized)) =
        send(&mut state, Named::ArrowRight, Modifiers::empty(), &ctx)
    else {
        panic!("a nudge saves the width");
    };
    assert_eq!(resized.id, Split::Sidebar);
    assert_eq!(resized.size, Some((standard + 16.0) as u16));
    let Some(Action::PaneResized(coarse)) =
        send(&mut state, Named::ArrowLeft, Modifiers::SHIFT, &ctx)
    else {
        panic!("a coarse nudge saves the width");
    };
    assert_eq!(coarse.size, Some((standard - 64.0) as u16));
}

#[test]
fn home_sets_a_dragged_bar_back_and_the_preview_bar_grows_to_the_left() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let saved = SavedPanes {
        sidebar: Some(400),
        preview: Some(500),
    };
    let ctx = ctx(saved);
    send(&mut state, Named::Tab, Modifiers::empty(), &ctx);
    let reset = send(&mut state, Named::Home, Modifiers::empty(), &ctx);
    assert_eq!(
        reset,
        Some(Action::PaneResized(ncrs_ui_kit::splitter::Resized {
            id: Split::Sidebar,
            size: None
        }))
    );
    // Left arrow on the preview bar makes the preview wider.
    let _ = update(&mut state, Message::SetMode(Mode::Edit), &ctx);
    for _ in 0..3 {
        send(&mut state, Named::Tab, Modifiers::SHIFT, &ctx);
    }
    assert_eq!(bar(&state), Some(Split::Preview));
    let Some(Action::PaneResized(resized)) =
        send(&mut state, Named::ArrowLeft, Modifiers::empty(), &ctx)
    else {
        panic!("a nudge saves the width");
    };
    assert_eq!(resized.id, Split::Preview);
    assert_eq!(resized.size, Some(516));
}

#[test]
fn escape_on_a_bar_goes_back_to_the_tree_and_keeps_the_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    send(&mut state, Named::Tab, Modifiers::empty(), &ctx);
    let action = send(&mut state, Named::Escape, Modifiers::empty(), &ctx);
    assert_eq!(action, None);
    assert!(state.open, "Esc on a bar does not close the tab");
    assert!(state.has_keys(Area::List));
    let closing = send(&mut state, Named::Escape, Modifiers::empty(), &ctx);
    assert_eq!(closing, Some(Action::Close));
}

#[test]
fn clicking_a_row_takes_the_keys_back_from_a_bar() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    send(&mut state, Named::Tab, Modifiers::empty(), &ctx);
    let note = dir.path().join("Groceries.md");
    let _ = update(&mut state, Message::Pressed(RowKey::Note(note)), &ctx);
    assert!(state.has_keys(Area::List));
}

#[test]
fn a_drag_of_the_list_bar_changes_the_shown_width_at_once_and_saves_on_release() {
    use iced::Point;
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    let standard = ncrs_ui_kit::theme::size::SIDE_PANE;
    let shown = |current: &State| ncrs_notes::sidebar_width(current, WIDE, SavedPanes::default());
    assert_eq!(shown(&state), standard);
    for message in [
        SplitMessage::Pressed(Split::Sidebar),
        SplitMessage::Moved(Point::new(standard, 300.0)),
        SplitMessage::Moved(Point::new(standard + 240.0, 300.0)),
    ] {
        let (_, action) = update(&mut state, Message::Split(message), &ctx);
        assert_eq!(action, None);
    }
    assert_eq!(shown(&state), standard + 240.0);
    let (_, action) = update(&mut state, Message::Split(SplitMessage::Released), &ctx);
    assert_eq!(
        action,
        Some(Action::PaneResized(ncrs_ui_kit::splitter::Resized {
            id: Split::Sidebar,
            size: Some((standard + 240.0) as u16)
        }))
    );
}

type Running = ncrs_ui_kit::running_view::RunningView<
    State,
    Message,
    iced::Renderer,
    fn(&State) -> iced::Element<'_, Message, iced::Theme, iced::Renderer>,
    fn(&mut State, Message),
>;

fn the_view(state: &State) -> iced::Element<'_, Message, iced::Theme, iced::Renderer> {
    // Leaked once per test: the view borrows its palette for as long as it lives.
    let palette: &'static ncrs_ui_kit::palette::Palette = Box::leak(Box::new(
        ncrs_ui_kit::palette::ThemePreset::Cosmic.palette(),
    ));
    ncrs_notes::view(
        state,
        ncrs_notes::ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::English,
            palette,
            home: std::path::Path::new("/home/anna"),
            date_format: ncrs_ui_kit::format::DateFormat::Iso,
            window: iced::Size::new(WIDE, 1130.0),
            panes: SavedPanes::default(),
        },
    )
}

fn the_update(state: &mut State, message: Message) {
    drop(update(state, message, &ctx(SavedPanes::default())));
}

#[tokio::test]
async fn a_double_click_on_either_bar_resets_it_though_the_view_is_built_again_after_each_message()
{
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let _ = update(
        &mut state,
        Message::SetMode(Mode::Edit),
        &ctx(SavedPanes::default()),
    );
    let side = ncrs_notes::sidebar_width(&state, WIDE, SavedPanes::default());
    let preview = ncrs_notes::preview_width(&state, WIDE, SavedPanes::default());
    let splitter = ncrs_ui_kit::theme::size::SPLITTER;
    let list_bar = iced::Point::new(side + splitter / 2.0, 400.0);
    let preview_bar = iced::Point::new(WIDE - preview - splitter / 2.0, 400.0);

    let mut running = Running::new(state, iced::Size::new(WIDE, 1130.0), the_view, the_update)
        .await
        .expect("the tiny-skia renderer");
    running.double_click(list_bar);
    running.double_click(preview_bar);
    for split in [Split::Sidebar, Split::Preview] {
        assert!(
            running
                .seen()
                .iter()
                .any(|message| *message == Message::Split(SplitMessage::Reset(split))),
            "no Reset of {split:?} arrived; got {:?}",
            running.seen()
        );
    }
}

#[test]
fn a_drag_of_a_bar_and_a_new_read_of_the_folder_leave_the_keys_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = state_in(dir.path());
    let ctx = ctx(SavedPanes::default());
    send(&mut state, Named::Tab, Modifiers::empty(), &ctx);
    for message in [Message::Split(SplitMessage::Released), Message::Reload] {
        let _ = update(&mut state, message, &ctx);
        assert_eq!(bar(&state), Some(Split::Sidebar));
    }
}
