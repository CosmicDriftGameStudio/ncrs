//! A rule on the activity page: name and account chip, the stage as "mit OK | automatisch", the
//! count of OKs without a change, and under it what comes next in one dim line.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::activity_rows::{state_chip, ChipTone};
use crate::hermes_state::HermesFileState;
use crate::kit;
use crate::list_kit::segmented_marked;
use crate::palette::Palette;
use crate::setting_rows::{on_cursor, RowLayout, SettingRow};
use crate::theme::{self, font_size, spacing};

const FILLED_DOT: char = '\u{25cf}';
const EMPTY_DOT: char = '\u{25cb}';
const NAME_WIDTH: f32 = 150.0;

/// Which stage is on, and what each side does when pressed. A side with no message is not
/// available and shows dimmed.
#[derive(Debug)]
pub struct StageControl<'a, M> {
    pub with_ok_label: &'a str,
    pub automatic_label: &'a str,
    pub automatic_is_on: bool,
    pub on_with_ok: Option<M>,
    pub on_automatic: Option<M>,
    /// "OK 2 von 3"; shown with its dots.
    pub counter: Option<StageCounter>,
}

#[derive(Debug)]
pub struct StageCounter {
    pub label: String,
    pub done: usize,
    pub of: usize,
}

/// How a note reads: dim, in the yellow of a question that waits, or red for trouble.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteInk {
    Dim,
    Warning,
    Error,
}

fn ink_of(ink: NoteInk, is_cursor: bool, palette: &Palette) -> iced::Color {
    if is_cursor {
        return palette.cursor_text;
    }
    match ink {
        NoteInk::Dim => palette.dim_text,
        NoteInk::Warning => theme::hermes_state_color(palette, HermesFileState::Inquiry),
        NoteInk::Error => palette.error,
    }
}

pub fn dots(done: usize, of: usize) -> String {
    (0..of)
        .map(|at| if at < done { FILLED_DOT } else { EMPTY_DOT })
        .collect()
}

pub fn stage_control<'a, M: Clone + 'a>(
    control: StageControl<'a, M>,
    automatic_is_locked: bool,
    is_cursor: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let choice = segmented_marked(
        &[
            (control.with_ok_label, control.on_with_ok),
            (control.automatic_label, control.on_automatic),
        ],
        usize::from(control.automatic_is_on),
        automatic_is_locked.then_some(1),
        is_cursor,
        palette,
    );
    let mut line = row![choice]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(counter) = control.counter {
        line = line.push(
            text(format!(
                "{} {}",
                counter.label,
                dots(counter.done, counter.of)
            ))
            .size(font_size::BODY)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
        );
    }
    line.into()
}

/// One rule: the texts around a [`StageControl`].
#[derive(Debug)]
pub struct StageRow<'a, M> {
    pub name: String,
    pub account: Option<String>,
    pub control: StageControl<'a, M>,
    /// Right of the control: "48 Treffer", "1 rückgängig", the reason a rule is locked.
    pub trailing: Option<(String, NoteInk)>,
    /// The way back for an automatic rule, after the note: the link and what it sends.
    pub back_to_ok: Option<(String, M)>,
    pub explanation: String,
    pub explanation_ink: NoteInk,
    /// The rule must not run by itself: its "automatisch" is dimmed.
    pub is_locked: bool,
}

/// `keys` are the messages the keyboard reaches on the row, in order.
pub fn stage_row<'a, M: Clone + 'a>(
    stage: StageRow<'a, M>,
    keys: Vec<M>,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let build = |marked: Option<usize>| {
        let is_cursor = marked.is_some();
        let colors = &on_cursor(palette, is_cursor);
        let link_colors = Palette {
            border: if is_cursor {
                palette.cursor_text
            } else {
                palette.border
            },
            ..*colors
        };
        let mut first = row![container(
            text(stage.name.clone())
                .size(font_size::BODY)
                .color(if stage.is_locked {
                    colors.dim_text
                } else {
                    colors.text
                })
                .wrapping(Wrapping::None)
        )
        .width(NAME_WIDTH)
        .clip(true)]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        if let Some(account) = &stage.account {
            first = first.push(state_chip(account, ChipTone::Plain, colors));
        }
        first = first
            .push(Space::new().width(Length::Fill))
            .push(stage_control(
                StageControl {
                    with_ok_label: stage.control.with_ok_label,
                    automatic_label: stage.control.automatic_label,
                    automatic_is_on: stage.control.automatic_is_on,
                    on_with_ok: stage.control.on_with_ok.clone(),
                    on_automatic: stage
                        .control
                        .on_automatic
                        .clone()
                        .filter(|_| !stage.is_locked),
                    counter: stage.control.counter.as_ref().map(|counter| StageCounter {
                        label: counter.label.clone(),
                        done: counter.done,
                        of: counter.of,
                    }),
                },
                stage.is_locked,
                is_cursor,
                colors,
            ));
        if let Some((note, ink)) = &stage.trailing {
            first = first.push(
                text(note.clone())
                    .size(font_size::BODY)
                    .color(ink_of(*ink, is_cursor, colors))
                    .wrapping(Wrapping::None),
            );
        }
        if let Some((label, on_press)) = &stage.back_to_ok {
            first = first.push(kit::text_link(
                label.clone(),
                on_press.clone(),
                &link_colors,
            ));
        }
        column![
            first,
            text(stage.explanation.clone())
                .size(font_size::BODY)
                .color(ink_of(stage.explanation_ink, is_cursor, colors))
                .wrapping(Wrapping::Word)
        ]
        .spacing(spacing::XS)
        .into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(
            stage.name.clone(),
            Some(stage.explanation.clone()),
            build(None),
        )
    }
    .with_buttons(keys, build)
}

#[cfg(test)]
mod tests {
    use super::dots;

    #[test]
    fn the_dots_fill_as_far_as_the_oks_came() {
        assert_eq!(dots(2, 3), "\u{25cf}\u{25cf}\u{25cb}");
        assert_eq!(dots(0, 3), "\u{25cb}\u{25cb}\u{25cb}");
    }
}
