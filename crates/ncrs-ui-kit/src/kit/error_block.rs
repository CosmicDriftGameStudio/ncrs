//! A problem with the ways out of it: the text, up to two buttons and a dim
//! line that says what the first button would change.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Column, Row, Space};
use iced::{Element, Length};

use crate::palette::Palette;
use crate::theme::{font_size, spacing};

use super::{button, dim, error_line, Tone};

/// The place in a monospace field that a problem points at with a `^` under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ErrorMark {
    /// Pixels from the left edge of the block to the left edge of the field.
    pub indent: f32,
    /// Characters of the field's text before the place.
    pub column: usize,
}

/// What a problem shows: its text, the buttons that fix it and what they do.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorBlock<M> {
    pub text: String,
    /// Label and message of each button; more than two do not fit.
    pub fixes: Vec<(String, M)>,
    /// What the fixes change, dim under the text.
    pub preview: Option<String>,
    /// The place in the field above that is wrong.
    pub mark: Option<ErrorMark>,
}

impl<M> ErrorBlock<M> {
    /// A problem without a way out.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fixes: Vec::new(),
            preview: None,
            mark: None,
        }
    }
}

fn mark_line<'a, M: Clone + 'a>(mark: ErrorMark, palette: &Palette) -> Element<'a, M> {
    row![
        Space::new().width(mark.indent + spacing::M),
        text(format!("{}^", " ".repeat(mark.column)))
            .font(crate::APP_FONT)
            .size(font_size::BODY)
            .color(palette.error)
            .wrapping(Wrapping::None),
    ]
    .into()
}

/// The problem in the error color behind its bar, the fixes at the right and
/// the preview under them.
pub fn error_block<'a, M: Clone + 'a>(block: ErrorBlock<M>, palette: &Palette) -> Element<'a, M> {
    let mut fixes = Row::new().spacing(spacing::M);
    let mut has_fixes = false;
    for (label, on_press) in block.fixes.into_iter().take(2) {
        has_fixes = true;
        fixes = fixes.push(button(&label, Some(on_press), Tone::Secondary, palette));
    }
    let mut lines = Column::new().spacing(spacing::XS);
    if let Some(mark) = block.mark {
        lines = lines.push(mark_line(mark, palette));
    }
    lines = lines.push(container(error_line(block.text, palette)).width(Length::Fill));
    if has_fixes {
        lines = lines.push(fixes);
    }
    if let Some(preview) = block.preview {
        lines = lines.push(dim(preview, palette));
    }
    lines.into()
}
