//! A text pattern with the building blocks that can be added to it.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, text, Row, Space};
use iced::{alignment, Element, Length};

use crate::palette::Palette;
use crate::theme::{font_size, spacing};

use super::{button, dim, error_block, mono_text_field, ErrorBlock, Tone};

/// Two lines of body text: what a block's hint needs at most.
const HINT_HEIGHT: f32 = font_size::BODY * 1.3 * 2.0;

fn token_buttons<'a, M: Clone + 'a>(
    tokens: &[(&str, M)],
    palette: &Palette,
) -> Vec<Element<'a, M>> {
    tokens
        .iter()
        .map(|(label, on_press)| button(label, Some(on_press.clone()), Tone::Secondary, palette))
        .collect()
}

fn focusable_token_buttons<'a, M: Clone + 'a>(
    tokens: &[(&str, M)],
    on_focus: Option<&(dyn Fn(Option<usize>) -> M + 'a)>,
    palette: &Palette,
) -> Vec<Element<'a, M>> {
    let Some(report_focus) = on_focus else {
        return token_buttons(tokens, palette);
    };
    token_buttons(tokens, palette)
        .into_iter()
        .enumerate()
        .map(|(position, token)| {
            mouse_area(token)
                .on_enter(report_focus(Some(position)))
                .on_exit(report_focus(None))
                .into()
        })
        .collect()
}

/// `label` dimmed, then one button per building block; a press sends the
/// block's message.
pub fn token_row<'a, M: Clone + 'a>(
    label: &str,
    tokens: &[(&str, M)],
    palette: &Palette,
) -> Row<'a, M> {
    let line = Row::new()
        .push(dim(label.to_owned(), palette))
        .spacing(spacing::LINE_GAP)
        .align_y(alignment::Vertical::Center);
    token_buttons(tokens, palette)
        .into_iter()
        .fold(line, |so_far, token| so_far.push(token))
}

impl<M> std::fmt::Debug for PatternField<'_, '_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatternField")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

pub struct PatternField<'a, 't, M> {
    pub value: &'a str,
    pub id: &'static str,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
    pub on_submit: M,
    /// What the empty field shows as an example of a pattern.
    pub placeholder: &'a str,
    /// The blocks that can be added: label and what pressing it sends.
    pub tokens: &'t [(&'t str, M)],
    /// What the pattern makes of an example, dimmed under the blocks.
    pub preview: Option<String>,
    /// What is wrong with the pattern, in the error color under the preview.
    pub problem: Option<ErrorBlock<M>>,
    /// The whole pattern as a sentence, above the example.
    pub in_words: Option<String>,
    /// What the block that has the focus does, dim under the blocks.
    pub focused_hint: Option<String>,
    /// Told which block (by position) the pointer is over, `None` when it leaves.
    pub on_token_focus: Option<Box<dyn Fn(Option<usize>) -> M + 'a>>,
}

/// A pattern as a monospace text field, the blocks that can be added to it
/// (they wrap), the example it produces and what is wrong with it.
pub fn pattern_field<'a, 't, M: Clone + 'a>(
    field: PatternField<'a, 't, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut lines = column![
        mono_text_field(
            field.placeholder,
            field.value,
            field.id,
            Some(field.on_input),
            field.on_submit,
            palette,
        ),
        Row::with_children(focusable_token_buttons(
            field.tokens,
            field.on_token_focus.as_deref(),
            palette,
        ))
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(spacing::XS),
    ]
    .spacing(spacing::XS);
    if field.on_token_focus.is_some() {
        // The line has its room before the pointer reaches a chip: a line that appears on hover
        // grows the dialog, the dialog centres again, the chip leaves the pointer and the line
        // goes, over and over.
        let hint = field
            .focused_hint
            .map_or_else(|| Space::new().into(), |hint| dim(hint, palette));
        lines = lines.push(container(hint).height(Length::Fixed(HINT_HEIGHT)));
    } else if let Some(hint) = field.focused_hint {
        lines = lines.push(dim(hint, palette));
    }
    if let Some(words) = field.in_words {
        lines = lines.push(
            text(words)
                .size(font_size::BODY)
                .color(palette.text)
                .wrapping(Wrapping::Word),
        );
    }
    if let Some(example) = field.preview {
        lines = lines.push(dim(example, palette));
    }
    if let Some(problem) = field.problem {
        lines = lines.push(error_block(problem, palette));
    }
    lines.into()
}
