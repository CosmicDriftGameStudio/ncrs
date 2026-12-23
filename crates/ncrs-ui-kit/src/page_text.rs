//! Single-line texts of the full-window pages (System): a line in a chosen
//! size and color, and the heading of a block.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Container, Space};
use iced::{Color, Element, Length};

use crate::palette::Palette;
use crate::theme::{self, font_size};

/// A line that never wraps; the caller has cut it to fit.
pub fn page_line<'a, M: 'a>(content: impl Into<String>, size: f32, color: Color) -> Element<'a, M> {
    text(content.into())
        .size(size)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

/// A line that wraps at words and takes the width it is given, for text that must give way to its neighbours.
pub fn page_wrapped<'a, M: 'a>(
    content: impl Into<String>,
    size: f32,
    color: Color,
) -> Element<'a, M> {
    text(content.into())
        .size(size)
        .color(color)
        .width(Length::Fill)
        .wrapping(Wrapping::Word)
        .into()
}

/// A small bold label in capitals, in the given color.
pub fn caps_label<'a, M: 'a>(content: &str, color: Color) -> Element<'a, M> {
    text(content.to_uppercase())
        .size(font_size::SMALL)
        .font(crate::APP_FONT_BOLD)
        .color(color)
        .into()
}

/// A bold text in a chosen size and color.
pub fn bold_line<'a, M: 'a>(content: impl Into<String>, size: f32, color: Color) -> Element<'a, M> {
    text(content.into())
        .size(size)
        .font(crate::APP_FONT_BOLD)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

/// The heading of a block of a page: bold, in the text color.
pub fn page_heading<'a, M: 'a>(content: &str, palette: &Palette) -> Element<'a, M> {
    text(content.to_owned())
        .size(font_size::ROW)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)
        .wrapping(Wrapping::None)
        .into()
}

/// A region of a full-window page on the darker surface of the bars, so the
/// eye stays on the region that has the plain background.
pub fn page_band<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    padding: f32,
    palette: &Palette,
) -> Container<'a, M> {
    container(content)
        .padding(padding)
        .clip(true)
        .style(theme::statusbar(palette))
}

/// A text that wraps at the width of the page and keeps its line breaks and
/// spaces: a file shown as it is on disk.
pub fn page_source<'a, M: 'a>(content: &str, palette: &Palette) -> Element<'a, M> {
    text(content.to_owned())
        .size(font_size::ROW)
        .font(crate::APP_FONT)
        .color(palette.text)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// [`page_heading`] that wraps at the width of its block instead of running past it.
pub fn page_heading_wrapped<'a, M: 'a>(content: &str, palette: &Palette) -> Element<'a, M> {
    text(content.to_owned())
        .size(font_size::ROW)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}

/// A line of a block that wraps at the width of the block.
pub fn page_paragraph<'a, M: 'a>(
    content: impl Into<String>,
    size: f32,
    color: Color,
) -> Element<'a, M> {
    text(content.into())
        .size(size)
        .color(color)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}

/// Where a text that is too wide for its cell loses its characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutAt {
    /// The end: a sentence or a reason.
    End,
    /// The middle: a file name keeps its extension.
    Middle,
    /// A sentence around a path: the words before the file name and the words after it stay,
    /// the file name loses its middle.
    KeepingFolder,
}

/// Default line height of a text, as a multiple of its size.
const LINE_HEIGHT_FACTOR: f32 = 1.3;

/// A one-line text that takes the width of its cell and shows `…` where it does not fit, cut at
/// `cut`; for cells whose width the caller does not know (a share of the row).
pub fn ellipsis_line<'a, M: 'a>(
    content: String,
    size: f32,
    font: iced::Font,
    color: Color,
    cut: CutAt,
) -> Element<'a, M> {
    let line = iced::widget::responsive(move |bounds| {
        let shown = match cut {
            CutAt::End => crate::format::fit_end(&content, bounds.width, size),
            CutAt::Middle => crate::format::fit_middle(&content, bounds.width, size),
            CutAt::KeepingFolder => crate::format::fit_keeping_folder(&content, bounds.width, size),
        };
        text(shown)
            .size(size)
            .font(font)
            .color(color)
            .wrapping(Wrapping::None)
            .into()
    });
    container(line)
        .width(Length::Fill)
        .height(size * LINE_HEIGHT_FACTOR)
        .into()
}

/// As many of the leading `parts` as fit whole, at the right of the width left over: half a
/// figure would read as another number.
pub fn fitting_line<'a, M: 'a>(parts: Vec<String>, size: f32, color: Color) -> Element<'a, M> {
    fitting(parts, size, color, iced::alignment::Horizontal::Right)
}

/// The first of `wordings` that fits, at the right; the longest comes first.
pub fn first_fitting<'a, M: 'a>(wordings: Vec<String>, size: f32, color: Color) -> Element<'a, M> {
    let line = iced::widget::responsive(move |bounds| {
        let shown = wordings
            .iter()
            .find(|wording| crate::format::estimated_width(wording, size) <= bounds.width)
            .cloned()
            .unwrap_or_default();
        text(shown)
            .size(size)
            .color(color)
            .wrapping(Wrapping::None)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .into()
    });
    container(line)
        .width(Length::Fill)
        .height(size * LINE_HEIGHT_FACTOR)
        .into()
}

/// As [`fitting_line`], read from the left: a part that does not fit goes as a whole.
pub fn parts_line<'a, M: 'a>(parts: Vec<String>, size: f32, color: Color) -> Element<'a, M> {
    fitting(parts, size, color, iced::alignment::Horizontal::Left)
}

fn fitting<'a, M: 'a>(
    parts: Vec<String>,
    size: f32,
    color: Color,
    side: iced::alignment::Horizontal,
) -> Element<'a, M> {
    let line = iced::widget::responsive(move |bounds| {
        let shown = (1..=parts.len())
            .rev()
            .filter_map(|count| parts.get(..count))
            .map(|kept| kept.join(" \u{b7} "))
            .find(|joined| crate::format::estimated_width(joined, size) <= bounds.width)
            .unwrap_or_default();
        text(shown)
            .size(size)
            .color(color)
            .wrapping(Wrapping::None)
            .width(Length::Fill)
            .align_x(side)
            .into()
    });
    container(line)
        .width(Length::Fill)
        .height(size * LINE_HEIGHT_FACTOR)
        .into()
}

/// One part of a [`figure_line`].
#[derive(Debug, Clone, PartialEq)]
pub struct FigurePart {
    pub text: String,
    /// Said instead where the whole line has no room.
    pub brief: Option<String>,
    /// Dim without one.
    pub color: Option<Color>,
}

/// `lead`, then `parts` as one text at the right of the width left over. Nothing is cut: the
/// parts turn brief, then they go from the end; `lead` stands only where there is room besides
/// them. `tip` explains the parts.
pub fn figure_line<'a, M: 'a>(
    lead: Option<String>,
    parts: Vec<FigurePart>,
    tip: Option<String>,
    size: f32,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let line = iced::widget::responsive(move |bounds| {
        let fits = |content: &str| crate::format::estimated_width(content, size) <= bounds.width;
        let whole: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
        let brief = || {
            let short = parts
                .iter()
                .map(|part| part.brief.as_deref().unwrap_or(&part.text));
            short.collect()
        };
        let mut words: Vec<&str> = if fits(&whole.concat()) {
            whole
        } else {
            brief()
        };
        while !words.is_empty() && !fits(&words.concat()) {
            words.pop();
        }
        let said = words.concat();
        let opening = lead
            .as_ref()
            .map(|first| {
                if said.is_empty() {
                    first.clone()
                } else {
                    format!("{first} \u{b7} ")
                }
            })
            .filter(|opened| fits(&format!("{opened}{said}")));
        let dim = |content: String, color: Color| {
            text(content)
                .size(size)
                .color(color)
                .wrapping(Wrapping::None)
        };
        let mut shown = row![Space::new().width(Length::Fill)];
        if let Some(opened) = opening {
            shown = shown.push(dim(opened, colors.dim_text));
        }
        if !said.is_empty() {
            let figures = row(words.iter().zip(&parts).map(|(word, part)| {
                dim((*word).to_owned(), part.color.unwrap_or(colors.dim_text)).into()
            }));
            shown = match &tip {
                Some(explained) => shown.push(crate::kit::tooltip(
                    figures,
                    explained.clone(),
                    iced::widget::tooltip::Position::Bottom,
                    &colors,
                )),
                None => shown.push(figures),
            };
        }
        shown.into()
    });
    container(line)
        .width(Length::Fill)
        .height(size * LINE_HEIGHT_FACTOR)
        .into()
}
