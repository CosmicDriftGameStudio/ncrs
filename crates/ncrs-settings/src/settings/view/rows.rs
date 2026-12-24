//! The rows the settings pages share. A row's control and the message its keys
//! send are built from the same value, so the two cannot differ.
//!
//! They are not in the command list; [`listed`] puts one there.

use super::*;

/// `row` as one the command list offers by its name.
pub fn listed(row: SettingRow<'_>) -> SettingRow<'_> {
    SettingRow {
        in_command_list: true,
        control_width: None,
        ..row
    }
}

/// Rows without a heading of their own.
pub fn untitled(rows: Vec<SettingRow<'_>>) -> Group<'_> {
    Group {
        intro: None,
        title: String::new(),
        rows,
    }
}

impl<'a> SettingsView<'a> {
    pub fn own(&self, msg: Msg) -> String {
        self.lang.text(msg).to_owned()
    }

    pub fn group(&self, title: Msg, rows: Vec<SettingRow<'a>>) -> Group<'a> {
        Group {
            title: self.own(title),
            ..untitled(rows)
        }
    }

    pub fn row(
        &self,
        label: Msg,
        note: Option<Msg>,
        control: Element<'a, Message>,
    ) -> SettingRow<'a> {
        SettingRow::text(self.own(label), note.map(|msg| self.own(msg)), control)
    }

    /// A tick box that Enter and Space press.
    pub fn switch_row(
        &self,
        label: Msg,
        note: Option<Msg>,
        on: bool,
        press: Message,
    ) -> SettingRow<'a> {
        self.row(label, note, Space::new().into())
            .switched(on, press, self.lang, self.palette)
    }

    /// One segment for each of `choices`; Left and Right send what the segment
    /// beside the chosen one sends.
    pub fn choice_row<T: Copy + PartialEq>(
        &self,
        label: Msg,
        note: Option<Msg>,
        choices: &[T],
        chosen: T,
        name: impl Fn(T) -> String,
        send: impl Fn(T) -> Message,
    ) -> SettingRow<'a> {
        let at = choices
            .iter()
            .position(|choice| *choice == chosen)
            .unwrap_or_default();
        let names: Vec<String> = choices.iter().map(|&choice| name(choice)).collect();
        let options: Vec<(&str, Message)> = names
            .iter()
            .zip(choices)
            .map(|(shown, &choice)| (shown.as_str(), send(choice)))
            .collect();
        self.row(label, note, Space::new().into())
            .segments(&options, at, self.palette)
    }

    /// A button that Enter and Space press.
    pub fn action_row(
        &self,
        label: String,
        note: Option<String>,
        caption: &str,
        tone: Tone,
        press: Message,
    ) -> SettingRow<'a> {
        SettingRow::text(label, note, Space::new().into()).buttoned(
            |_| None,
            vec![RowButton::new(caption, Some(press), tone)],
            self.palette,
        )
    }

    /// A value that is only read.
    pub fn value_row(
        &self,
        label: Msg,
        note: Option<Msg>,
        value: String,
        ink: Color,
    ) -> SettingRow<'a> {
        let text = wrapped_value_text(value, font_size::BODY, ink);
        self.row(label, note, text)
    }
}
