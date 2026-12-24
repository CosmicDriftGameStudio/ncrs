//! A row of a list that stands for rows not shown: an arrow, what they are, and the key
//! that lists them.

use iced::widget::text::Wrapping;
use iced::widget::{container, mouse_area, row, text};
use iced::{alignment, Element, Length};

use crate::kit;
use crate::palette::Palette;
use crate::theme::{font_size, git, size, spacing};

/// `what` is the words of the hidden rows, `key` the cap after them, `word` what the key does.
/// `has_focus`: the row under the cursor, green like every other.
pub fn folded_row<'a, M: Clone + 'a>(
    what: &str,
    key: &str,
    word: &str,
    on_press: M,
    has_focus: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = if has_focus {
        palette.cursor_text
    } else {
        palette.dim_text
    };
    let dim = |content: String| {
        text(content)
            .size(font_size::SMALL)
            .color(ink)
            .wrapping(Wrapping::None)
    };
    let line = row![
        dim("\u{25b8}".to_owned()),
        dim(what.to_owned()),
        kit::key_cap_in_row(key, has_focus, palette),
        dim(word.to_owned()),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    mouse_area(
        container(line)
            .padding([0.0, spacing::XL])
            .width(Length::Fill)
            .height(size::SIZE_ROW)
            .align_y(alignment::Vertical::Center)
            .style(git::marked_row(palette, has_focus, false)),
    )
    .on_press(on_press)
    .into()
}

/// What a [`fold_bar`] shows.
pub struct FoldBar<'a, M> {
    pub open: bool,
    pub title: &'a str,
    /// The cap that opens and closes it, in the spelling of the user's system.
    pub key: Option<String>,
    /// While folded, what is inside; dimmed, behind the title.
    pub folded_note: &'a str,
    /// While open, a count of what is set inside, as a chip behind the title.
    pub chip: Option<String>,
    /// Pinned to the right edge, such as the button of the form it belongs to.
    pub trailing: Option<Element<'a, M>>,
    pub on_press: M,
}

impl<M> std::fmt::Debug for FoldBar<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FoldBar")
            .field("title", &self.title)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// The bar of a form that has a folded part: an arrow that points right while folded and down
/// while open, the title, the key, and what is inside (folded) or how many values are set
/// (open).
pub fn fold_bar<'a, M: Clone + 'a>(bar: FoldBar<'a, M>, palette: &Palette) -> Element<'a, M> {
    let dim = |content: String| {
        text(content)
            .size(font_size::COLUMN_HEADER)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
    };
    let arrow = if bar.open { "\u{25be}" } else { "\u{25b8}" };
    let mut toggle = row![
        dim(arrow.to_owned()),
        text(bar.title.to_owned())
            .size(font_size::COLUMN_HEADER)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if let Some(key) = bar.key.as_deref() {
        toggle = toggle.push(kit::key_cap(key, palette));
    }
    if bar.open {
        if let Some(count) = bar.chip.as_deref() {
            toggle = toggle.push(crate::hermes_kit::chip(
                count,
                crate::hermes_kit::ChipKind::Own,
                None,
                palette,
            ));
        }
    } else {
        toggle = toggle.push(dim(bar.folded_note.to_owned()));
    }
    let clickable = mouse_area(toggle).on_press(bar.on_press);
    let has_trailing = bar.trailing.is_some();
    let toggle_room = container(clickable).clip(true).width(if has_trailing {
        Length::Fill
    } else {
        Length::Shrink
    });
    let mut line = row![toggle_room]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(trailing) = bar.trailing {
        line = line.push(trailing);
    }
    container(line)
        .width(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
}
