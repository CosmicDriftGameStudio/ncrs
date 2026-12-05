//! A setup on one page: a boxed card with a bold title and a line under it, numbered steps (the
//! number, the title with a note in green, the sentence in the text colour, the button at the
//! right) and the lines of a choice with their words in a column of their own.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, rich_text, row, span, text, Column};
use iced::{alignment, Element, Length};

use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

use super::TITLE_SEPARATOR;

/// The room of the number before a step; what hangs under the step is set in by this much.
pub const STEP_LEAD_WIDTH: f32 = 28.0;

/// A group title that starts with this mark is drawn as a boxed card.
const BOXED_MARK: char = '\u{1e}';

/// The title of a group that is drawn as a card with a line under its head.
pub fn boxed_title(title: &str) -> String {
    format!("{BOXED_MARK}{title}")
}

pub(in crate::setting_rows) fn boxed_name(title: &str) -> Option<&str> {
    title.strip_prefix(BOXED_MARK)
}

/// The number before a step; the number of a step that cannot be taken yet is dim.
pub fn step_number<'a, M: Clone + 'a>(
    number: &str,
    locked: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = if locked {
        palette.dim_text
    } else {
        palette.text
    };
    container(
        text(format!("{number}."))
            .size(font_size::BODY)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .width(STEP_LEAD_WIDTH)
    .into()
}

/// How far what hangs under a step is set in: as far as the title of the step.
pub const STEP_INDENT: f32 = STEP_LEAD_WIDTH + spacing::M;

/// The card: the title in bold, `intro` under it (the part before [`TITLE_SEPARATOR`] in the text
/// colour, the rest dim), a line, then the rows.
pub(in crate::setting_rows) fn boxed<'a, M: Clone + 'a>(
    title: &str,
    intro: Option<String>,
    rows: Column<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let head = text(title.to_owned())
        .size(font_size::BODY)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)
        .wrapping(Wrapping::None);
    let mut top = Column::new().push(head).spacing(spacing::XS);
    if let Some(sentences) = intro {
        let (lead, rest) = sentences
            .split_once(TITLE_SEPARATOR)
            .unwrap_or((sentences.as_str(), ""));
        let mut spans = vec![span(lead.to_owned()).color(palette.text)];
        if !rest.is_empty() {
            spans.push(span(format!(" {rest}")).color(palette.dim_text));
        }
        top = top.push(
            rich_text::<(), M, iced::Theme, iced::Renderer>(spans)
                .size(font_size::BODY)
                .wrapping(Wrapping::Word),
        );
    }
    container(
        column![top, kit::divider(palette), rows]
            .spacing(spacing::M)
            .width(Length::Fill),
    )
    .padding(spacing::L)
    .width(Length::Fill)
    .style(theme::outlined(palette))
    .into()
}

/// The title of a step: bold, with `note` after it in green.
fn step_title<'a, M: Clone + 'a>(
    label: String,
    note: Option<String>,
    ink: iced::Color,
    palette: &Palette,
) -> Element<'a, M> {
    let mut spans = vec![span(label).color(ink).font(crate::APP_FONT_BOLD)];
    if let Some(shown) = note {
        spans.push(span(format!(" \u{b7} {shown}")).color(palette.success));
    }
    rich_text::<(), M, iced::Theme, iced::Renderer>(spans)
        .size(font_size::BODY)
        .wrapping(Wrapping::None)
        .into()
}

/// A step: title and sentence over the width that is left, the control at the right. A locked step
/// is dim all over.
pub(in crate::setting_rows) fn step_row<'a, M: Clone + 'a>(
    label: String,
    note: Option<String>,
    description: Option<String>,
    lines_below: Vec<Element<'a, M>>,
    control: Element<'a, M>,
    locked: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = if locked {
        palette.dim_text
    } else {
        palette.text
    };
    let mut head = Column::new().spacing(spacing::XS / 2.0);
    if !label.is_empty() {
        head = head.push(step_title(label, note, ink, palette));
    }
    if let Some(sentence) = description {
        head = head.push(
            text(sentence)
                .size(font_size::BODY)
                .color(ink)
                .wrapping(Wrapping::Word),
        );
    }
    let words = lines_below
        .into_iter()
        .fold(head, |all, line| all.push(line));
    row![container(words).width(Length::Fill), control]
        .spacing(spacing::XL)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// One choice the user will be asked: its name in a column of its own, what it means after it in
/// the text colour.
pub(in crate::setting_rows) fn choice_row<'a, M: Clone + 'a>(
    label: String,
    description: Option<String>,
    palette: &Palette,
) -> Element<'a, M> {
    let name = text(label)
        .size(font_size::BODY)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)
        .wrapping(Wrapping::None);
    let meaning = text(description.unwrap_or_default())
        .size(font_size::BODY)
        .color(palette.text)
        .wrapping(Wrapping::Word);
    row![
        container(name).width(size::LINE_LABEL_WIDTH),
        container(meaning).width(Length::Fill),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Top)
    .into()
}

/// A dim sentence in which what stands between backticks (a key in a file) is set in bold, in the
/// text colour.
pub fn dim_with_code<'a, M: Clone + 'a>(content: &str, palette: &Palette) -> Element<'a, M> {
    let spans: Vec<_> = content
        .split('`')
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(at, part)| {
            if at % 2 == 1 {
                span(part.to_owned())
                    .color(palette.text)
                    .font(crate::APP_FONT_BOLD)
            } else {
                span(part.to_owned()).color(palette.dim_text)
            }
        })
        .collect();
    rich_text::<(), M, iced::Theme, iced::Renderer>(spans)
        .size(font_size::BODY)
        .wrapping(Wrapping::Word)
        .into()
}
