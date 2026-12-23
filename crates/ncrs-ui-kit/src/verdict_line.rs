//! One line that says how things stand: a dot, a bold beginning, the rest of the sentence with
//! buttons where they belong, and fixed elements at the right end. What does not fit ends in `…`.

use iced::alignment::Vertical;
use iced::widget::text::{Span, Wrapping};
use iced::widget::{container, responsive, rich_text, row, span, Row};
use iced::{Color, Element, Length};

use crate::badge_dot::badge_dot;
use crate::format::{estimated_width, fit_end};
use crate::kit::{self, Tone};
use crate::palette::Palette;
use crate::theme::{font_size, spacing};

const BUTTON_PADDING: f32 = 2.0 * spacing::L;

#[derive(Debug, Clone)]
pub enum LinePart<M> {
    Plain(String),
    Strong(String),
    Faint(String),
    Button(&'static str, M),
}

pub struct VerdictLine<'a, M> {
    pub dot: Color,
    pub lead: String,
    pub parts: Vec<LinePart<M>>,
    pub trailing: Vec<Element<'a, M>>,
}

impl<M> std::fmt::Debug for VerdictLine<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VerdictLine")
            .field("lead", &self.lead)
            .finish_non_exhaustive()
    }
}

pub fn verdict_line<'a, M: Clone + 'a>(
    line: VerdictLine<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let VerdictLine {
        dot,
        lead,
        parts,
        trailing,
    } = line;
    let colors = *palette;
    let sentence =
        responsive(move |room| said(dot, &lead, &parts, room.width, &colors)).height(Length::Fill);
    let mut whole = row![container(sentence).width(Length::Fill).clip(true)]
        .spacing(spacing::L)
        .align_y(Vertical::Center);
    for element in trailing {
        whole = whole.push(element);
    }
    whole.into()
}

fn said<'a, M: Clone + 'a>(
    dot: Color,
    lead: &str,
    parts: &[LinePart<M>],
    width: f32,
    palette: &Palette,
) -> Element<'a, M> {
    let mut left = width - 2.0 * spacing::M;
    if let Some(wrapped) = wrapped(lead, parts, left, palette) {
        return row![badge_dot(dot, spacing::M), wrapped]
            .spacing(spacing::M)
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .into();
    }
    let lead_shown = fit_end(lead, left, font_size::TITLE);
    let mut cut = lead_shown != lead;
    left -= estimated_width(&lead_shown, font_size::TITLE);
    let mut spans: Vec<Span<'a, (), iced::Font>> = vec![span(lead_shown)
        .size(font_size::TITLE)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)];
    let mut line = row![badge_dot(dot, spacing::M)]
        .spacing(spacing::M)
        .height(Length::Fill)
        .align_y(Vertical::Center);
    let reserve = estimated_width("…", font_size::BODY);
    for (position, part) in parts.iter().enumerate() {
        if cut {
            break;
        }
        let (text, font, ink) = match part {
            LinePart::Plain(text) => (text, crate::APP_FONT, palette.text),
            LinePart::Strong(text) => (text, crate::APP_FONT_BOLD, palette.text),
            LinePart::Faint(text) => (text, crate::APP_FONT, palette.dim_text),
            LinePart::Button(label, press) => {
                let wanted = estimated_width(label, font_size::BODY) + BUTTON_PADDING + spacing::M;
                if wanted > left {
                    spans.push(span("…").size(font_size::BODY).color(palette.text));
                    break;
                }
                left -= wanted;
                line = push_text(line, std::mem::take(&mut spans));
                line = line.push(kit::button(
                    label,
                    Some(press.clone()),
                    Tone::Secondary,
                    palette,
                ));
                continue;
            }
        };
        // A sentence that opens with a name is kept or dropped as a whole, never cut after it.
        let opens = spans.last().is_none_or(|said| said.text.ends_with('.'));
        if let (LinePart::Strong(_), true, Some(LinePart::Plain(rest))) =
            (part, opens, parts.get(position + 1))
        {
            let sentence = rest.split_inclusive(". ").next().unwrap_or_default();
            let whole = format!(" {text} {}", sentence.trim_end());
            if estimated_width(&whole, font_size::BODY) > left {
                break;
            }
        }
        let spaced = format!(" {text}");
        let needed = estimated_width(&spaced, font_size::BODY);
        let kept = if position + 1 < parts.len() {
            reserve
        } else {
            0.0
        };
        let shown = if needed <= left - kept {
            spaced
        } else {
            cut = true;
            shortened(&spaced, left, spans.last().map(|last| last.text.as_ref()))
        };
        left -= needed;
        spans.push(span(shown).size(font_size::BODY).font(font).color(ink));
    }
    push_text(line, spans).into()
}

/// How much of two lines a text may fill and still be sure to end in the second.
const TWO_LINES: f32 = 1.9;

/// A sentence without buttons that is too long for one line, broken at its words: as many of its
/// sentences as are sure to end in the second line.
fn wrapped<'a, M: 'a>(
    lead: &str,
    parts: &[LinePart<M>],
    width: f32,
    palette: &Palette,
) -> Option<Element<'a, M>> {
    let mut needed = estimated_width(lead, font_size::TITLE);
    let mut spans: Vec<Span<'a, (), iced::Font>> = vec![span(lead.to_owned())
        .size(font_size::TITLE)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)];
    // How many spans end with a sentence that still fits.
    let mut whole = 0;
    for part in parts {
        let (text, font, ink) = match part {
            LinePart::Plain(text) => (text, crate::APP_FONT, palette.text),
            LinePart::Strong(text) => (text, crate::APP_FONT_BOLD, palette.text),
            LinePart::Faint(text) => (text, crate::APP_FONT, palette.dim_text),
            LinePart::Button(..) => return None,
        };
        for sentence in text.split_inclusive(". ") {
            let spaced = format!(" {}", sentence.trim_end());
            needed += estimated_width(&spaced, font_size::BODY);
            spans.push(span(spaced).size(font_size::BODY).font(font).color(ink));
            if needed <= TWO_LINES * width && sentence.trim_end().ends_with('.') {
                whole = spans.len();
            }
        }
    }
    spans.truncate(whole);
    (needed > width && whole > 0).then(|| {
        rich_text(spans)
            .width(Length::Fill)
            .wrapping(Wrapping::Word)
            .into()
    })
}

/// `text` cut to `width`: after its last whole sentence that fits, or after `before` where that
/// ended one, and only otherwise in the middle of a sentence with `…`.
fn shortened(text: &str, width: f32, before: Option<&str>) -> String {
    let sentence = text
        .match_indices(". ")
        .filter_map(|(at, _)| text.get(..=at))
        .take_while(|upto| estimated_width(upto, font_size::BODY) <= width)
        .last();
    if let Some(found) = sentence {
        return found.to_owned();
    }
    if before.is_some_and(|said| said.ends_with('.')) {
        return String::new();
    }
    let mut cut = fit_end(text, width, font_size::BODY);
    if cut == text {
        cut.push('…');
    }
    cut
}

fn push_text<'a, M: 'a>(line: Row<'a, M>, spans: Vec<Span<'a, (), iced::Font>>) -> Row<'a, M> {
    if spans.is_empty() {
        return line;
    }
    line.push(rich_text(spans).wrapping(Wrapping::None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_line_ends_with_a_whole_sentence_where_one_fits() {
        let text = " Wait for it. The disk is almost full.";
        let room = estimated_width(" Wait for it. The disk", font_size::BODY);
        assert_eq!(shortened(text, room, None), " Wait for it.");
        assert_eq!(shortened(" The disk is full.", 20.0, Some(" Done.")), "");
        assert!(shortened(" The disk is full", 40.0, Some(" Done")).ends_with('…'));
    }
}
