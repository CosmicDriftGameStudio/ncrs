//! Rows that pick one of a few values or switch a list entry on and off.

use iced::widget::{row, Space};
use iced::{alignment, Element, Length};

use crate::hermes_kit::{icon_button, CONTROL_HEIGHT};
use crate::palette::Palette;
use crate::setting_rows::{on_cursor, status_text, switch_on_row, SettingRow};
use crate::theme::spacing;
use ncrs_i18n::Language;

/// What the row of one entry of a reorderable list shows and sends.
#[derive(Debug, Clone)]
pub struct ListEntry<M> {
    pub label: String,
    pub description: String,
    pub on: bool,
    /// A word in place of the switch for an entry that cannot be switched off.
    pub always: Option<String>,
    pub on_toggle: M,
    /// `None` for the first entry, which cannot move up.
    pub on_up: Option<M>,
    /// `None` for the last entry, which cannot move down.
    pub on_down: Option<M>,
}

/// The row of an entry of a list the user switches on and off and puts in
/// order: the switch, then the two arrows. The arrows an entry cannot use are
/// left blank so the switches stay in one column. Enter and Space press the switch; an entry
/// without one is skipped by the keyboard.
pub fn list_entry_row<'a, M: Clone + 'a>(
    entry: ListEntry<M>,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let arrow = |label: &str, on_press: &Option<M>, colors: &Palette| -> Element<'a, M> {
        match on_press {
            Some(message) => icon_button(label, message.clone(), colors),
            None => Space::new()
                .width(Length::Fixed(CONTROL_HEIGHT))
                .height(Length::Fixed(CONTROL_HEIGHT))
                .into(),
        }
    };
    let has_no_switch = entry.always.is_some();
    let built = SettingRow {
        list_indent: Some(0.0),
        ..SettingRow::text(entry.label, Some(entry.description), Space::new().into())
    }
    .pressed_as(entry.on_toggle.clone(), |on_cursor_row| {
        let colors = on_cursor(palette, on_cursor_row);
        let toggle = match &entry.always {
            Some(word) => status_text(word.clone(), colors.dim_text),
            None => switch_on_row(
                entry.on,
                entry.on_toggle.clone(),
                lang,
                on_cursor_row,
                palette,
            ),
        };
        row![
            toggle,
            arrow("↑", &entry.on_up, &colors),
            arrow("↓", &entry.on_down, &colors),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    SettingRow {
        key: built.key.filter(|_| !has_no_switch),
        ..built
    }
}
