//! What the Appearance page remembers besides the config: which sections are
//! open, the question before the own colors go and the color picker.

use ncrs_config::palette::{hex, parse_color, ColorRole};

use crate::message::SettingChange;
use crate::settings::SettingsState;

/// The folding sections of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookSection {
    Colors,
    Advanced,
}

/// The color picker under a color row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorPickerState {
    pub role: ColorRole,
    /// What stands in the hex field.
    pub draft: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LookState {
    /// `None`: the section opens by itself when it has something to show.
    pub colors_open: Option<bool>,
    pub advanced_open: Option<bool>,
    pub reset_asked: bool,
    pub picker: Option<ColorPickerState>,
    /// The page is scrolled past the rows in front of the colors (scheme, font, size, tags).
    pub front_rows_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookEdit {
    Toggle(LookSection, bool),
    AskReset,
    CancelReset,
    ConfirmReset,
    OpenPicker(ColorRole),
    /// A tone, a scheme color or typing in the hex field.
    Draft(String),
    CancelPicker,
    ApplyPicker,
    /// The page scrolled; whether the rows in front of the colors are out of sight.
    FrontRowsHidden(bool),
}

impl SettingsState {
    /// The roles the user set in `[theme]`.
    pub fn own_color_roles(&self) -> Vec<ColorRole> {
        ColorRole::ALL
            .iter()
            .copied()
            .filter(|&role| self.saved_color(role).is_some())
            .collect()
    }

    /// Applies `edit`; a change to write comes back.
    pub fn look_edit(&mut self, edit: LookEdit) -> Option<SettingChange> {
        match edit {
            LookEdit::Toggle(section, open) => {
                match section {
                    LookSection::Colors => self.look.colors_open = Some(open),
                    LookSection::Advanced => self.look.advanced_open = Some(open),
                }
                if !open {
                    self.look.picker = None;
                }
                None
            }
            LookEdit::AskReset => {
                self.look.reset_asked = true;
                None
            }
            LookEdit::CancelReset => {
                self.look.reset_asked = false;
                None
            }
            LookEdit::ConfirmReset => {
                self.look.reset_asked = false;
                self.look.picker = None;
                Some(SettingChange::ColorsCleared(self.own_color_roles()))
            }
            LookEdit::OpenPicker(role) => {
                if self
                    .look
                    .picker
                    .as_ref()
                    .is_some_and(|open| open.role == role)
                {
                    self.look.picker = None;
                    return None;
                }
                let shown = self.config().map(|config| config.palette.color(role))?;
                self.look.picker = Some(ColorPickerState {
                    role,
                    draft: hex(shown),
                });
                None
            }
            LookEdit::Draft(text) => {
                if let Some(picker) = self.look.picker.as_mut() {
                    picker.draft = text;
                }
                None
            }
            LookEdit::CancelPicker => {
                self.look.picker = None;
                None
            }
            LookEdit::FrontRowsHidden(hidden) => {
                self.look.front_rows_hidden = hidden;
                None
            }
            LookEdit::ApplyPicker => {
                let picker = self.look.picker.take()?;
                let color = parse_color(picker.draft.trim()).ok()?;
                Some(SettingChange::Color {
                    role: picker.role,
                    color: Some(hex(color)),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncrs_config::config::Config;

    fn state_with(theme: &str) -> SettingsState {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, theme).unwrap();
        let config = ncrs_config::config::load(&path).unwrap();
        SettingsState::new(false, Ok(Box::<Config>::new(config)), false)
    }

    #[test]
    fn picker_opens_on_the_shown_color_and_applies_a_typed_one() {
        let mut state = state_with("[theme]\ntext = \"#ffffff\"\n");
        assert_eq!(state.look_edit(LookEdit::OpenPicker(ColorRole::Text)), None);
        assert_eq!(state.look.picker.as_ref().unwrap().draft, "#ffffff");
        state.look_edit(LookEdit::Draft("#102030".to_owned()));
        assert_eq!(
            state.look_edit(LookEdit::ApplyPicker),
            Some(SettingChange::Color {
                role: ColorRole::Text,
                color: Some("#102030".to_owned())
            })
        );
        assert_eq!(state.look.picker, None);
    }

    #[test]
    fn a_draft_that_is_no_color_changes_nothing_and_closing_drops_it() {
        let mut state = state_with("[theme]\ntext = \"#ffffff\"\n");
        state.look_edit(LookEdit::OpenPicker(ColorRole::Text));
        state.look_edit(LookEdit::Draft("blau".to_owned()));
        assert_eq!(state.look_edit(LookEdit::ApplyPicker), None);
        state.look_edit(LookEdit::OpenPicker(ColorRole::Text));
        state.look_edit(LookEdit::CancelPicker);
        assert_eq!(state.look.picker, None);
    }

    #[test]
    fn reset_asks_first_and_clears_only_the_own_roles() {
        let mut state = state_with("[theme]\ntext = \"#ffffff\"\nerror = \"#ff0000\"\n");
        assert_eq!(state.look_edit(LookEdit::AskReset), None);
        assert!(state.look.reset_asked);
        assert_eq!(
            state.look_edit(LookEdit::ConfirmReset),
            Some(SettingChange::ColorsCleared(vec![
                ColorRole::Text,
                ColorRole::Error
            ]))
        );
        assert!(!state.look.reset_asked);
        assert_eq!(state.look_edit(LookEdit::AskReset), None);
        assert_eq!(state.look_edit(LookEdit::CancelReset), None);
        assert!(!state.look.reset_asked);
    }
}
