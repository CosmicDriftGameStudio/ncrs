//! The two input sources the keyboard route cannot see: the Option tap and the
//! pointer.

use crate::app::{hermes_dialog_key, HermesDialogKeys};
use crate::messages::GitTabId;
use crate::messages::MenuMessage;
use crate::messages::OpsMessage;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::{event, mouse, window, Point};

use crate::messages::PanelMessage;
use crate::messages::{
    CommandLineMessage, CommandPaletteMessage, KeyBindingsMessage, Message, PermissionsMessage,
    QuickOpenMessage, SearchMessage, SettingsMessage, ShownTab, ThemeFetchMessage,
};
use crate::transfer_dialog::TransferDialogMessage;
use ncrs_settings::focus::FocusKey;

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
    /// The search view is up and nothing is on top of it: Escape closes it,
    /// and an Option tap opens no menu on the panel it hides.
    pub search_open: bool,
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
    /// The dialog of Hermes on top of everything: a captured Escape closes it
    /// as an uncaptured one does in the key routing.
    pub hermes_dialog: HermesDialogKeys,
    /// The settings tab is up with nothing on top: Escape closes it, even from
    /// its search field, and an Option tap opens no menu.
    pub settings: bool,
    /// The System page is up: an Option tap opens no menu on the panel it hides.
    pub monitor: bool,
    /// The filter field of the System page has the focus: it captures Escape.
    pub monitor_filter: bool,
    /// The System page is up with nothing over it and its filter field
    /// without the focus: an Option tap opens the page's own menu.
    pub monitor_menu: bool,
    /// The viewer tab is up: an Option tap opens no menu on the panel it hides.
    pub viewer: bool,
    /// The notes tab is up with nothing over it: Escape is its own, whatever
    /// field took it, and an Option tap opens no menu.
    pub notes: bool,
    /// The notes tab is up with the tree under the keys: an Option tap opens the menu of the row.
    pub notes_menu_key: bool,
    /// The filing tab is up and a name is typed in it: Escape leaves the field.
    pub filing_renaming: bool,
    /// A question is open in the filing tab: Escape leaves it alone.
    pub filing_question: bool,
    /// The filing tab is up with nothing over it: an Option tap opens no menu.
    pub filing: bool,
    /// The Git tab is up with nothing over it: Escape is its own.
    pub git: Option<GitTabId>,
    /// The Repos tab is up with nothing over it: Escape is its own.
    pub repos: bool,
    /// The Repos tab is up and neither a field nor its menu has the keys: an
    /// Option tap opens the menu of the row, as in the panels.
    pub repos_menu_key: bool,
    /// The Mail tab is up with nothing over it: Escape is its own.
    pub mail: bool,
    /// The Platz tab is up with nothing over it: Escape is its own.
    pub space: bool,
    /// The Platz tab is up and neither the filter, its menu nor its confirm has the keys: an
    /// Option tap opens the menu of the row.
    pub space_menu_key: bool,
    /// The tags page of the settings is up with nothing over it: an Option tap opens the menu of
    /// the tag the keyboard is on.
    pub tags_menu_key: bool,
    /// The Mail tab is up and neither the delete question, the folder choice, the mailboxes nor
    /// its row menu has the keys: an Option tap opens the menu of the row.
    pub mail_menu_key: bool,
    /// The same for the Git tab.
    pub git_menu_key: bool,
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
    /// The overlay Escape closes, first match wins: the order is the stacking
    /// order, so an overlay on top closes before the one below it.
    fn closes_overlay(
        &self,
        key: &Key,
        modifiers: Modifiers,
        status: event::Status,
    ) -> Option<Message> {
        if !matches!(key, Key::Named(Named::Escape)) {
            return None;
        }
        // Set only while it lies on top. An uncaptured Escape reaches it through
        // the key routing; answering that here too would close two dialogs.
        if status == event::Status::Captured {
            if let Some(close) = hermes_dialog_key(self.hermes_dialog, key, modifiers) {
                return Some(close);
            }
        }
        [
            (
                self.monitor_filter,
                Message::Monitor(ncrs_monitor::MonitorMessage::Escape),
            ),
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
            (
                self.settings,
                Message::Settings(SettingsMessage::FocusKey(FocusKey::Escape)),
            ),
            (self.notes, Message::Notes(ncrs_notes::Message::Escape)),
            (self.repos, Message::Repos(ncrs_repos::Message::Escape)),
            (self.mail, Message::Mail(ncrs_mail_view::Message::Escape)),
            (self.space, Message::Space(ncrs_space_view::Message::Escape)),
            (
                self.git.is_some(),
                Message::GitView(self.git.unwrap_or_default(), ncrs_git_view::Message::Escape),
            ),
            (
                self.filing_renaming,
                Message::FilingView(ncrs_filing_view::Message::RenameCancel),
            ),
            (
                self.filing_question,
                Message::FilingView(ncrs_filing_view::Message::QuestionLeave),
            ),
            // The plan stays; Escape only goes back to the panels.
            (self.filing, Message::ShowTab(ShownTab::Panels)),
        ]
        .into_iter()
        .find_map(|(open, close)| open.then_some(close))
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
                if matches!(key, Key::Named(Named::Escape)) && self.line_drag.is_some() {
                    return self.line_drag.clone();
                }
                let leaves_field = matches!(key, Key::Named(Named::Escape | Named::Tab));
                if self.path_editing && leaves_field {
                    return Some(Message::Panel(PanelMessage::PathFieldCancel));
                }
                if let Some(close) = self.closes_overlay(key, *modifiers, status) {
                    return Some(close);
                }
                // The search's text fields capture Escape, so the routing
                // never sees it there.
                if !(self.search_open && matches!(key, Key::Named(Named::Escape))) {
                    return None;
                }
                Some(if self.job_running {
                    Message::Ops(OpsMessage::AbortJob)
                } else {
                    Message::Search(SearchMessage::Close)
                })
            }
            event::Event::Mouse(mouse::Event::WheelScrolled { .. }) => {
                self.alt_tap.cancel();
                None
            }
            event::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                // Still fed, so the tap's bookkeeping stays right, but a tap
                // while a path is being typed opens nothing.
                let tapped = self.alt_tap.modifiers_changed(*modifiers);
                let nothing_else_up = tapped
                    && !self.path_editing
                    && !self.command_line
                    && !self.search_open
                    && !self.quick_open
                    && !self.command_palette
                    && !self.key_bindings
                    && !self.theme_fetch
                    && !self.transfer_dialog
                    && !self.permissions_dialog
                    && !self.batch_rename_dialog
                    && self.hermes_dialog == HermesDialogKeys::Closed
                    && !self.settings;
                if self.settings {
                    return (tapped && self.tags_menu_key).then_some(Message::OpenTagsRowMenu);
                }
                if self.repos {
                    return (nothing_else_up && self.repos_menu_key)
                        .then_some(Message::Repos(ncrs_repos::Message::OpenMenuKey));
                }
                if self.space {
                    return (nothing_else_up && self.space_menu_key)
                        .then_some(Message::Space(ncrs_space_view::Message::OpenMenuKey));
                }
                if let Some(git) = self.git {
                    return (nothing_else_up && self.git_menu_key)
                        .then_some(Message::GitView(git, ncrs_git_view::Message::OpenMenuKey));
                }
                if self.mail {
                    return (nothing_else_up && self.mail_menu_key)
                        .then_some(Message::Mail(ncrs_mail_view::Message::OpenMenuKey));
                }
                if self.notes {
                    return (nothing_else_up && self.notes_menu_key)
                        .then_some(Message::Notes(ncrs_notes::Message::OpenMenuKey));
                }
                if self.viewer || self.filing {
                    return None;
                }
                if self.monitor {
                    return (nothing_else_up && self.monitor_menu)
                        .then_some(Message::Monitor(ncrs_monitor::MonitorMessage::MenuKey));
                }
                (nothing_else_up).then_some(Message::Files(MenuMessage::ContextMenuKey))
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
            settings: true,
            tags_menu_key: true,
            ..InputState::default()
        };
        assert_eq!(feed(&mut tags, &tap), [Message::OpenTagsRowMenu]);

        let mut other = InputState {
            settings: true,
            ..InputState::default()
        };
        assert_eq!(feed(&mut other, &tap), []);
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
    fn escape_closes_the_search_whatever_captured_it_and_a_tap_opens_no_menu_over_it() {
        let mut input = InputState::default();
        let escape = key_pressed(Key::Named(Named::Escape));
        assert_eq!(input.handle(&escape, event::Status::Captured), None);

        input.search_open = true;
        for status in [event::Status::Captured, event::Status::Ignored] {
            assert_eq!(
                input.handle(&escape, status),
                Some(Message::Search(SearchMessage::Close))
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
    fn escape_goes_back_from_the_filing_tab_to_the_panels() {
        let mut input = InputState {
            filing: true,
            ..InputState::default()
        };
        assert_eq!(
            input.handle(
                &key_pressed(Key::Named(Named::Escape)),
                event::Status::Captured
            ),
            Some(Message::ShowTab(ShownTab::Panels))
        );
    }

    /// Each overlay that Escape closes also keeps the Option tap from opening
    /// a menu behind it: the two lists name the same overlays.
    #[test]
    fn every_overlay_escape_closes_also_blocks_the_tap() {
        type OpenOverlay = fn(&mut InputState);
        let overlays: [(&str, OpenOverlay); 17] = [
            ("monitor_filter", |input| {
                input.monitor = true;
                input.monitor_filter = true;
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
            ("hermes_dialog", |input| {
                input.hermes_dialog = HermesDialogKeys::Source;
            }),
            ("settings", |input| input.settings = true),
            ("notes", |input| input.notes = true),
            ("repos", |input| input.repos = true),
            ("mail", |input| input.mail = true),
            ("space", |input| input.space = true),
            ("filing_renaming", |input| {
                input.filing = true;
                input.filing_renaming = true;
            }),
            ("filing_question", |input| {
                input.filing = true;
                input.filing_question = true;
            }),
        ];
        for (name, open) in overlays {
            let mut input = InputState::default();
            open(&mut input);
            assert!(
                input
                    .handle(
                        &key_pressed(Key::Named(Named::Escape)),
                        event::Status::Captured
                    )
                    .is_some(),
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
        for settings in [false, true] {
            let mut input = InputState {
                hermes_dialog: HermesDialogKeys::Source,
                settings,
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
