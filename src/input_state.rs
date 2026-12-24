//! The two input sources the keyboard route cannot see: the Option tap and the
//! pointer.

use crate::app::{hermes_dialog_key, HermesDialogKeys, KeyPage};
use crate::messages::MenuMessage;
use crate::messages::OpsMessage;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::{event, mouse, window, Point};
use ncrs_ui_kit::page::keys::{KeyMode, PageKey};

use crate::messages::PanelMessage;
use crate::messages::{
    CommandLineMessage, CommandPaletteMessage, KeyBindingsMessage, Message, PermissionsMessage,
    QuickOpenMessage, RemoteMessage, SearchMessage, ThemeFetchMessage,
};
use crate::transfer_dialog::TransferDialogMessage;

/// A tap of Option (Alt) on its own: pressed and released with no other key,
/// modifier or mouse button in between.
#[derive(Debug, Default)]
pub struct AltTap {
    armed: bool,
    held: Modifiers,
}

impl AltTap {
    /// Returns true when the release completes a tap.
    pub fn modifiers_changed(&mut self, now: Modifiers) -> bool {
        let mut tapped = false;
        if now == Modifiers::ALT {
            if self.held.is_empty() {
                self.armed = true;
            }
        } else if now.is_empty() {
            tapped = self.armed;
            self.armed = false;
        } else {
            self.armed = false;
        }
        self.held = now;
        tapped
    }

    /// Any key other than the Alt key itself spoils the tap, bound or not.
    pub fn key_pressed(&mut self, key: &Key) {
        if !matches!(key, Key::Named(Named::Alt | Named::AltGraph)) {
            self.armed = false;
        }
    }

    pub fn cancel(&mut self) {
        self.armed = false;
    }
}

/// What the window's raw events leave behind that no widget reports: where the
/// pointer is, and whether Option was just tapped.
#[derive(Debug, Default)]
pub struct InputState {
    pub pointer: Point,
    pub alt_tap: AltTap,
    /// The path field or the name input of a row is being edited, so Escape
    /// and Tab leave it (`PathFieldCancel` also ends a rename). Kept here
    /// because the text field captures those keys before the key routing.
    pub path_editing: bool,
    /// The command line has the focus: its text field captures Escape before
    /// the key routing.
    pub command_line: bool,
    /// What the keyboard does in the search view, while that is up and nothing is on top of it.
    pub search: Option<KeyMode>,
    /// The trash hides the panel, so an Option tap opens no menu on it.
    pub trash_open: bool,
    /// A job is running, so Escape stops it before it closes the search.
    pub job_running: bool,
    /// Quick Open is up: Escape closes it, even with a job running, and an
    /// Option tap opens no menu.
    pub quick_open: bool,
    /// The command palette is up: same as Quick Open.
    pub command_palette: bool,
    /// The keyboard shortcuts dialog is up and records no key: same as Quick
    /// Open. While it records, Escape is the routing's, which cancels.
    pub key_bindings: bool,
    /// The theme download card is up: same as Quick Open.
    pub theme_fetch: bool,
    /// The copy or move confirmation is up: its target field takes Escape.
    pub transfer_dialog: bool,
    /// The permissions dialog is up: its octal field takes Escape.
    pub permissions_dialog: bool,
    /// The batch rename dialog is up: Escape closes it, Enter renames.
    pub batch_rename_dialog: bool,
    /// A name or pattern prompt that is not busy, such as "Go to path".
    pub prompt: bool,
    pub connect_dialog: bool,
    /// The dialog of Hermes on top of everything: a captured Escape closes it
    /// as an uncaptured one does in the key routing.
    pub hermes_dialog: HermesDialogKeys,
    /// The page that has the keys while no overlay is on top.
    pub page: Option<KeyPage>,
    /// A dialog or card lies over the page and takes Escape and the Option tap
    /// from it.
    pub page_covered: bool,
    /// A row is held with the left button: the pointer and the button decide
    /// whether it becomes a drag.
    pub panel_drag_armed: bool,
    /// A line between two areas or columns is dragged: Escape sends this, which
    /// gives the drag up, before it closes anything.
    pub line_drag: Option<Message>,
    /// Another app's window has the keyboard. Until the first event it is ours.
    pub window_unfocused: bool,
}

impl InputState {
    /// Whether [`Self::handle`] sends something for an Escape no field took. The key routing
    /// sees that press too and then does not answer it.
    pub fn answers_an_ignored_escape(&self) -> bool {
        self.escape(Modifiers::empty(), event::Status::Ignored)
            .is_some()
    }

    /// The one step Escape takes, first match wins.
    fn escape(&self, modifiers: Modifiers, status: event::Status) -> Option<Message> {
        if self.line_drag.is_some() {
            return self.line_drag.clone();
        }
        if self.path_editing {
            return Some(Message::Panel(PanelMessage::PathFieldCancel));
        }
        // Set only while it lies on top. An uncaptured Escape reaches it through
        // the key routing; answering that here too would close two dialogs.
        if status == event::Status::Captured {
            let escape = Key::Named(Named::Escape);
            if let Some(close) = hermes_dialog_key(self.hermes_dialog, &escape, modifiers) {
                return Some(close);
            }
        }
        let uncovered = self.page.filter(|_| !self.page_covered);
        // A field the page does not know of took the key and gave up the
        // keyboard: that was the step.
        let page_escape = uncovered
            .filter(|page| status == event::Status::Ignored || page.takes_text())
            .map(|page| page.escape());
        if uncovered.is_some_and(|page| page.escape_goes_before_the_command_line())
            && page_escape.is_some()
        {
            return page_escape;
        }
        [
            (self.prompt, Message::Ops(OpsMessage::PromptCancel)),
            (self.connect_dialog, Message::Remote(RemoteMessage::Cancel)),
            (
                self.command_line,
                Message::CommandLine(CommandLineMessage::Leave),
            ),
            (self.quick_open, Message::QuickOpen(QuickOpenMessage::Close)),
            (
                self.command_palette,
                Message::CommandPalette(CommandPaletteMessage::Close),
            ),
            (
                self.key_bindings,
                Message::KeyBindings(KeyBindingsMessage::Close),
            ),
            (
                self.theme_fetch,
                Message::ThemeFetch(ThemeFetchMessage::Close),
            ),
            (
                self.transfer_dialog,
                Message::Ops(OpsMessage::TransferDialog(TransferDialogMessage::Cancel)),
            ),
            (
                self.permissions_dialog,
                Message::from(ncrs_ops::OpsMessage::Permissions(
                    PermissionsMessage::Cancel,
                )),
            ),
            (
                self.batch_rename_dialog,
                Message::from(ncrs_ops::OpsMessage::BatchRename(
                    ncrs_ops::BatchRenameMessage::Cancel,
                )),
            ),
        ]
        .into_iter()
        .find_map(|(open, close)| open.then_some(close))
        .or(page_escape)
        // The search's text fields capture Escape, so the routing never sees
        // it there.
        .or_else(|| {
            let mode = self.search?;
            if self.job_running {
                return Some(Message::Ops(OpsMessage::AbortJob));
            }
            (status == event::Status::Ignored || mode.takes_text())
                .then_some(Message::Search(SearchMessage::Key(PageKey::Escape)))
        })
    }

    /// What an Option tap opens; nothing under a card or a dialog, or while
    /// something is typed.
    fn tap(&self) -> Option<Message> {
        let something_else_has_the_keys = self.page_covered
            || self.path_editing
            || self.command_line
            || self.search.is_some_and(KeyMode::takes_text)
            || self.quick_open
            || self.command_palette
            || self.key_bindings
            || self.theme_fetch
            || self.transfer_dialog
            || self.permissions_dialog
            || self.batch_rename_dialog
            || self.prompt
            || self.connect_dialog
            || self.hermes_dialog != HermesDialogKeys::Closed;
        if something_else_has_the_keys {
            return None;
        }
        match &self.page {
            Some(page) => page.menu_key(),
            None => (!self.trash_open).then_some(Message::Files(MenuMessage::ContextMenuKey)),
        }
    }

    pub fn handle(&mut self, event: &event::Event, status: event::Status) -> Option<Message> {
        match event {
            event::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                self.pointer = *position;
                self.panel_drag_armed
                    .then_some(Message::Panel(PanelMessage::PanelDragMoved(*position)))
            }
            event::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if self.panel_drag_armed =>
            {
                Some(Message::Panel(PanelMessage::PanelDragReleased))
            }
            event::Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                self.alt_tap.cancel();
                // A press nothing took (not a row, not a menu, not the field)
                // is a click elsewhere.
                (status == event::Status::Ignored).then_some(Message::ClickedOutside)
            }
            event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                self.alt_tap.key_pressed(key);
                match key {
                    Key::Named(Named::Escape) => self.escape(*modifiers, status),
                    Key::Named(Named::Tab) if self.path_editing => {
                        Some(Message::Panel(PanelMessage::PathFieldCancel))
                    }
                    _ => None,
                }
            }
            event::Event::Mouse(mouse::Event::WheelScrolled { .. }) => {
                self.alt_tap.cancel();
                None
            }
            event::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                // Fed also where a tap opens nothing, so its bookkeeping stays
                // right.
                let tapped = self.alt_tap.modifiers_changed(*modifiers);
                tapped.then(|| self.tap()).flatten()
            }
            event::Event::Window(window::Event::Focused) => {
                self.window_unfocused = false;
                None
            }
            event::Event::Window(window::Event::Unfocused) => {
                self.window_unfocused = true;
                self.alt_tap.cancel();
                self.panel_drag_armed
                    .then_some(Message::Panel(PanelMessage::PanelDragCancelled))
            }
            _ => None,
        }
    }
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{key::Physical, Location};
    use ncrs_hermes_ui::{HermesPage, ListKeys, ListMessage};
    use ncrs_ui_kit::page::list_page::PageMessage;

    fn key_pressed(key: Key) -> event::Event {
        event::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::ALT,
            text: None,
            repeat: false,
        })
    }

    fn modifiers(modifiers: Modifiers) -> event::Event {
        event::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers))
    }

    fn settings_page() -> KeyPage {
        KeyPage::Settings {
            mode: KeyMode::List,
            list: None,
        }
    }

    /// The tags of the settings with the keyboard in their rows.
    fn tags_page(mode: KeyMode) -> KeyPage {
        KeyPage::Settings {
            mode: KeyMode::List,
            list: Some(ListKeys {
                mode,
                page: HermesPage::Tags,
            }),
        }
    }

    fn feed(input: &mut InputState, events: &[event::Event]) -> Vec<Message> {
        events
            .iter()
            .filter_map(|event| input.handle(event, event::Status::Ignored))
            .collect()
    }

    #[test]
    fn tapping_option_opens_the_menu() {
        let mut input = InputState::default();
        let messages = feed(
            &mut input,
            &[
                modifiers(Modifiers::ALT),
                key_pressed(Key::Named(Named::Alt)),
                modifiers(Modifiers::empty()),
            ],
        );
        assert_eq!(messages, [Message::Files(MenuMessage::ContextMenuKey)]);
    }

    #[test]
    fn tapping_option_on_the_tags_page_opens_the_menu_of_its_row_and_nothing_elsewhere_in_settings()
    {
        let tap = [
            modifiers(Modifiers::ALT),
            key_pressed(Key::Named(Named::Alt)),
            modifiers(Modifiers::empty()),
        ];
        let mut tags = InputState {
            page: Some(tags_page(KeyMode::List)),
            ..InputState::default()
        };
        let menu = Message::HermesList(ListMessage::Page(PageMessage::Key(PageKey::Menu)));
        assert_eq!(feed(&mut tags, &tap), [menu]);

        let mut other = InputState {
            page: Some(settings_page()),
            ..InputState::default()
        };
        assert_eq!(feed(&mut other, &tap), []);
    }

    #[test]
    fn a_tap_with_the_menu_open_goes_to_the_page_which_shuts_it() {
        const MENU: KeyMode = KeyMode::Menu;
        let git = ncrs_git_view::KeyContext {
            mode: MENU,
            ..ncrs_git_view::State::default().key_context()
        };
        let pages = [
            tags_page(MENU),
            KeyPage::Monitor {
                mode: MENU,
                on_drives: false,
            },
            KeyPage::Notes {
                mode: MENU,
                editing: false,
            },
            KeyPage::Git {
                id: crate::messages::GitTabId(1),
                context: git,
            },
            KeyPage::Repos(MENU),
            KeyPage::Space(MENU),
            KeyPage::Mail(ncrs_mail_view::KeyMode {
                page: MENU,
                ..ncrs_mail_view::KeyMode::LIST
            }),
            KeyPage::Filing(ncrs_filing_view::KeyFacts {
                session: true,
                mode: MENU,
                ..ncrs_filing_view::KeyFacts::default()
            }),
        ];
        for page in pages {
            let mut input = InputState {
                page: Some(page),
                ..InputState::default()
            };
            let tap = [modifiers(Modifiers::ALT), modifiers(Modifiers::empty())];
            let sent = format!("{:?}", feed(&mut input, &tap));
            let told = sent.trim_end_matches([')', ']']);
            assert!(told.ends_with("Key(Menu"), "{page:?}: {sent}");
        }
    }

    #[test]
    fn option_with_any_key_does_not_open_it() {
        for key in [
            Key::Named(Named::F1),
            Key::Character("c".into()),
            Key::Named(Named::F11),
            Key::Named(Named::Super),
            Key::Named(Named::ArrowLeft),
            Key::Named(Named::ArrowRight),
        ] {
            let mut input = InputState::default();
            let messages = feed(
                &mut input,
                &[
                    modifiers(Modifiers::ALT),
                    key_pressed(key.clone()),
                    modifiers(Modifiers::empty()),
                ],
            );
            assert!(messages.is_empty(), "{key:?} did not cancel the tap");
        }
    }

    #[test]
    fn option_with_another_modifier_does_not_open_it() {
        let mut input = InputState::default();
        let with_alt_first = feed(
            &mut input,
            &[
                modifiers(Modifiers::ALT),
                modifiers(Modifiers::ALT | Modifiers::SHIFT),
                modifiers(Modifiers::ALT),
                modifiers(Modifiers::empty()),
            ],
        );
        assert!(with_alt_first.is_empty());

        let with_shift_first = feed(
            &mut input,
            &[
                modifiers(Modifiers::SHIFT),
                modifiers(Modifiers::SHIFT | Modifiers::ALT),
                modifiers(Modifiers::SHIFT),
                modifiers(Modifiers::empty()),
            ],
        );
        assert!(with_shift_first.is_empty());
    }

    #[test]
    fn option_with_a_mouse_click_does_not_open_it() {
        let mut input = InputState::default();
        let _ = feed(&mut input, &[modifiers(Modifiers::ALT)]);
        let click = event::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert_eq!(
            input.handle(&click, event::Status::Captured),
            None,
            "a click on a row is not a click beside the menu"
        );
        assert!(feed(&mut input, &[modifiers(Modifiers::empty())]).is_empty());
    }

    #[test]
    fn losing_focus_while_option_is_held_does_not_open_it_later() {
        let mut input = InputState::default();
        let _ = feed(&mut input, &[modifiers(Modifiers::ALT)]);
        let _ = feed(
            &mut input,
            &[event::Event::Window(window::Event::Unfocused)],
        );
        assert!(feed(&mut input, &[modifiers(Modifiers::empty())]).is_empty());
    }

    #[test]
    fn losing_focus_while_a_row_is_held_cancels_the_drag() {
        let mut input = InputState {
            panel_drag_armed: true,
            ..InputState::default()
        };
        assert_eq!(
            feed(
                &mut input,
                &[event::Event::Window(window::Event::Unfocused)]
            ),
            vec![Message::Panel(PanelMessage::PanelDragCancelled)]
        );
    }

    #[test]
    fn a_wheel_turn_while_option_is_held_spoils_the_tap() {
        let mut input = InputState::default();
        let wheel = event::Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        });
        let messages = feed(
            &mut input,
            &[
                modifiers(Modifiers::ALT),
                wheel,
                modifiers(Modifiers::empty()),
            ],
        );
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn a_tap_while_the_path_is_edited_opens_nothing() {
        let mut input = InputState {
            path_editing: true,
            ..InputState::default()
        };
        let while_editing = feed(
            &mut input,
            &[modifiers(Modifiers::ALT), modifiers(Modifiers::empty())],
        );
        assert!(while_editing.is_empty(), "{while_editing:?}");
        input.path_editing = false;
        let after_editing = feed(
            &mut input,
            &[modifiers(Modifiers::ALT), modifiers(Modifiers::empty())],
        );
        assert_eq!(
            after_editing,
            [Message::Files(MenuMessage::ContextMenuKey)],
            "the next tap still works"
        );
    }

    #[test]
    fn escape_goes_to_the_search_whatever_captured_it_and_a_tap_opens_no_menu_over_it() {
        let mut input = InputState::default();
        let escape = key_pressed(Key::Named(Named::Escape));
        assert_eq!(input.handle(&escape, event::Status::Captured), None);

        input.search = Some(KeyMode::Field);
        for status in [event::Status::Captured, event::Status::Ignored] {
            assert_eq!(
                input.handle(&escape, status),
                Some(Message::Search(SearchMessage::Key(PageKey::Escape)))
            );
        }
        input.job_running = true;
        assert_eq!(
            input.handle(&escape, event::Status::Ignored),
            Some(Message::Ops(OpsMessage::AbortJob)),
            "a running job is stopped before the search is closed"
        );
        input.job_running = false;
        let letter = key_pressed(Key::Character("a".into()));
        assert_eq!(input.handle(&letter, event::Status::Ignored), None);
        let tap = feed(
            &mut input,
            &[modifiers(Modifiers::ALT), modifiers(Modifiers::empty())],
        );
        assert!(tap.is_empty(), "{tap:?}");
    }

    #[test]
    fn escape_closes_quick_open_even_with_a_job_running_and_a_tap_opens_no_menu() {
        let mut input = InputState::default();
        let escape = key_pressed(Key::Named(Named::Escape));
        input.quick_open = true;
        input.job_running = true;
        for status in [event::Status::Captured, event::Status::Ignored] {
            assert_eq!(
                input.handle(&escape, status),
                Some(Message::QuickOpen(QuickOpenMessage::Close))
            );
        }
        let tap = feed(
            &mut input,
            &[modifiers(Modifiers::ALT), modifiers(Modifiers::empty())],
        );
        assert!(tap.is_empty(), "{tap:?}");
    }

    #[test]
    fn the_pointer_position_is_remembered_and_unclaimed_clicks_close() {
        let mut input = InputState::default();
        let moved = event::Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(12.0, 34.0),
        });
        assert_eq!(input.handle(&moved, event::Status::Ignored), None);
        assert_eq!(input.pointer, Point::new(12.0, 34.0));
        let click = event::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right));
        assert_eq!(
            input.handle(&click, event::Status::Ignored),
            Some(Message::ClickedOutside)
        );
    }

    #[test]
    fn escape_goes_to_the_filing_tab() {
        let mut input = InputState {
            page: Some(KeyPage::Filing(ncrs_filing_view::KeyFacts::default())),
            ..InputState::default()
        };
        assert_eq!(
            input.handle(
                &key_pressed(Key::Named(Named::Escape)),
                event::Status::Ignored
            ),
            Some(Message::FilingView(ncrs_filing_view::Message::Page(
                PageMessage::Key(PageKey::Escape)
            )))
        );
    }

    #[test]
    fn an_escape_a_field_took_that_the_page_does_not_know_of_only_leaves_the_field() {
        let escape = key_pressed(Key::Named(Named::Escape));
        let mut space = InputState {
            page: Some(KeyPage::Space(KeyMode::List)),
            ..InputState::default()
        };
        assert_eq!(space.handle(&escape, event::Status::Captured), None);
        assert_eq!(
            space.handle(&escape, event::Status::Ignored),
            Some(Message::Space(ncrs_space_view::Message::Page(
                PageMessage::Key(PageKey::Escape)
            )))
        );
    }

    #[test]
    fn under_a_card_the_tap_opens_nothing_on_a_page_or_the_panels() {
        let tap = [modifiers(Modifiers::ALT), modifiers(Modifiers::empty())];
        let space = KeyPage::Space(KeyMode::List);
        for page in [None, Some(space)] {
            let mut input = InputState {
                page,
                ..InputState::default()
            };
            assert_eq!(feed(&mut input, &tap).len(), 1, "{page:?}");
            input.page_covered = true;
            assert!(feed(&mut input, &tap).is_empty(), "{page:?}");
        }
    }

    #[test]
    fn the_tap_opens_nothing_over_the_trash_or_the_end_task_question() {
        let tap = [modifiers(Modifiers::ALT), modifiers(Modifiers::empty())];
        let mut trash = InputState {
            trash_open: true,
            ..InputState::default()
        };
        assert!(feed(&mut trash, &tap).is_empty());
        let mut question = InputState {
            page: Some(KeyPage::Monitor {
                mode: KeyMode::Question,
                on_drives: false,
            }),
            ..InputState::default()
        };
        assert!(feed(&mut question, &tap).is_empty());
    }

    /// Each overlay that Escape closes also keeps the Option tap from opening
    /// a menu behind it: the two lists name the same overlays.
    #[test]
    fn every_overlay_escape_closes_also_blocks_the_tap() {
        type OpenOverlay = fn(&mut InputState);
        let overlays: [(&str, OpenOverlay); 20] = [
            ("monitor_filter", |input| {
                input.page = Some(KeyPage::Monitor {
                    mode: KeyMode::Field,
                    on_drives: false,
                });
            }),
            ("command_line", |input| input.command_line = true),
            ("quick_open", |input| input.quick_open = true),
            ("command_palette", |input| input.command_palette = true),
            ("key_bindings", |input| input.key_bindings = true),
            ("theme_fetch", |input| input.theme_fetch = true),
            ("transfer_dialog", |input| input.transfer_dialog = true),
            ("permissions_dialog", |input| {
                input.permissions_dialog = true
            }),
            ("batch_rename_dialog", |input| {
                input.batch_rename_dialog = true;
            }),
            ("prompt", |input| input.prompt = true),
            ("connect_dialog", |input| input.connect_dialog = true),
            ("hermes_dialog", |input| {
                input.hermes_dialog = HermesDialogKeys::Source;
            }),
            ("settings", |input| input.page = Some(settings_page())),
            ("notes", |input| {
                input.page = Some(KeyPage::Notes {
                    mode: KeyMode::Question,
                    editing: false,
                });
            }),
            ("repos", |input| {
                input.page = Some(KeyPage::Repos(KeyMode::Field));
            }),
            ("mail", |input| {
                input.page = Some(KeyPage::Mail(ncrs_mail_view::KeyMode {
                    page: KeyMode::Question,
                    ..ncrs_mail_view::KeyMode::LIST
                }));
            }),
            ("mail_filter", |input| {
                input.page = Some(KeyPage::Mail(ncrs_mail_view::KeyMode {
                    page: KeyMode::Field,
                    ..ncrs_mail_view::KeyMode::LIST
                }));
            }),
            ("space", |input| {
                input.page = Some(KeyPage::Space(KeyMode::Question));
            }),
            ("filing_renaming", |input| {
                input.page = Some(KeyPage::Filing(ncrs_filing_view::KeyFacts {
                    session: true,
                    mode: KeyMode::Field,
                    ..ncrs_filing_view::KeyFacts::default()
                }));
            }),
            ("filing_question", |input| {
                input.page = Some(KeyPage::Filing(ncrs_filing_view::KeyFacts {
                    session: true,
                    mode: KeyMode::Question,
                    ..ncrs_filing_view::KeyFacts::default()
                }));
            }),
        ];
        // These have no text field that takes the key first; in all others one may.
        let without_field = ["notes", "mail", "space", "filing_question"];
        for (name, open) in overlays {
            let mut input = InputState::default();
            open(&mut input);
            let escape = key_pressed(Key::Named(Named::Escape));
            let status = if without_field.contains(&name) {
                event::Status::Ignored
            } else {
                event::Status::Captured
            };
            assert!(
                input.handle(&escape, status).is_some(),
                "Escape does not close {name}"
            );
            let tap = [modifiers(Modifiers::ALT), modifiers(Modifiers::empty())];
            assert!(
                feed(&mut input, &tap).is_empty(),
                "the tap opens a menu behind {name}"
            );
        }
    }

    #[test]
    fn a_captured_escape_closes_the_hermes_dialog_over_every_page() {
        let close = Some(Message::from(ncrs_hermes_ui::Message::Sorting(
            ncrs_hermes_ui::message::SortingMessage::Cancel,
        )));
        for page in [None, Some(settings_page())] {
            let mut input = InputState {
                hermes_dialog: HermesDialogKeys::Source,
                page,
                ..InputState::default()
            };
            assert_eq!(
                input.handle(
                    &key_pressed(Key::Named(Named::Escape)),
                    event::Status::Captured
                ),
                close
            );
        }
    }

    #[test]
    fn an_uncaptured_escape_leaves_the_hermes_dialog_to_the_key_routing() {
        let mut input = InputState {
            hermes_dialog: HermesDialogKeys::Source,
            ..InputState::default()
        };
        assert_eq!(
            input.handle(
                &key_pressed(Key::Named(Named::Escape)),
                event::Status::Ignored
            ),
            None
        );
    }

    #[test]
    fn escape_leaves_the_command_line_and_tab_does_not() {
        let mut input = InputState {
            command_line: true,
            ..InputState::default()
        };
        assert_eq!(
            input.handle(
                &key_pressed(Key::Named(Named::Escape)),
                event::Status::Captured
            ),
            Some(Message::CommandLine(CommandLineMessage::Leave))
        );
        assert_eq!(
            input.handle(
                &key_pressed(Key::Named(Named::Tab)),
                event::Status::Captured
            ),
            None
        );
    }

    #[test]
    fn a_tap_while_the_command_line_has_the_focus_opens_nothing() {
        let mut input = InputState {
            command_line: true,
            ..InputState::default()
        };
        let tap = [modifiers(Modifiers::ALT), modifiers(Modifiers::empty())];
        assert!(feed(&mut input, &tap).is_empty());
    }

    #[test]
    fn escape_and_tab_leave_the_path_field_whatever_captured_them() {
        let mut input = InputState::default();
        let escape = key_pressed(Key::Named(Named::Escape));
        assert_eq!(input.handle(&escape, event::Status::Captured), None);
        input.path_editing = true;
        for key in [Named::Escape, Named::Tab] {
            assert_eq!(
                input.handle(&key_pressed(Key::Named(key)), event::Status::Captured),
                Some(Message::Panel(PanelMessage::PathFieldCancel))
            );
        }
        let letter = key_pressed(Key::Character("a".into()));
        assert_eq!(input.handle(&letter, event::Status::Ignored), None);
    }
}
