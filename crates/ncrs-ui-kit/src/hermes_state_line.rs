//! The state word of Hermes in its meaning colour with the dim detail behind it, as
//! the second line of a mail and the state of an account write it.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Color, Element, Font, Padding};
use ncrs_i18n::{Language, Msg};

use crate::file_row::{state_glyph, state_glyph_inked};
use crate::format;
use crate::hermes_state::{state_label, HermesFileState};
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use crate::{APP_FONT, APP_FONT_BOLD};

/// What the coloured word says: a state of a file or mail, or an account whose
/// password the server rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateWord {
    File(HermesFileState),
    PasswordRejected,
}

impl StateWord {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::File(state) => state_label(state, lang),
            Self::PasswordRejected => lang.text(Msg::MailViewStatePassword),
        }
    }

    pub fn ink(self, palette: &Palette) -> Color {
        match self {
            Self::File(state) => theme::hermes_state_color(palette, state),
            Self::PasswordRejected => palette.error,
        }
    }
}

/// A state word with detail: `word` + `note` in the state colour, then ` · detail` in
/// `detail_ink`.
#[derive(Debug, Clone, Copy)]
pub struct HermesStateLine<'a> {
    pub word: StateWord,
    /// Written right after the word in its colour, with its own separator: `: passt in zwei Ziele`.
    pub note: &'a str,
    pub detail: &'a str,
    /// The icon of the state before the word, where the board has it.
    pub with_icon: bool,
    /// The colour of the word; `None` for the colour of the state, a plain one on a highlighted row.
    pub word_ink: Option<Color>,
    pub detail_ink: Color,
    pub font: f32,
    pub lang: Language,
}

pub const DETAIL_SEPARATOR: &str = " · ";

pub fn hermes_state_line<'a, M: 'a>(
    line: HermesStateLine<'_>,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = line.word_ink.unwrap_or_else(|| line.word.ink(palette));
    let word = format!("{}{}", line.word.label(line.lang), line.note);
    let word_font = if line.word == StateWord::File(HermesFileState::Inquiry) {
        APP_FONT_BOLD
    } else {
        APP_FONT
    };
    let piece = |content: String, color: Color, font: Font| {
        text(content)
            .size(line.font)
            .font(font)
            .color(color)
            .wrapping(Wrapping::None)
    };
    let mut cells = row![].align_y(alignment::Vertical::Center);
    if line.with_icon {
        if let StateWord::File(state) = line.word {
            cells = cells.push(
                container(state_glyph(state, palette, 0.0))
                    .padding(Padding::ZERO.right(spacing::XS)),
            );
        }
    }
    cells = cells.push(piece(word, ink, word_font));
    if !line.detail.is_empty() {
        cells = cells.push(piece(
            format!("{DETAIL_SEPARATOR}{}", line.detail),
            line.detail_ink,
            APP_FONT,
        ));
    }
    cells.into()
}

/// What the status bar says about the file under the cursor while Hermes waits for an answer:
/// the file, why it waits, and the way to answer it.
#[derive(Debug)]
pub struct WaitingLine<M> {
    pub name: String,
    /// The state and the reason, for example `Wartet auf dich: Keine Regel passt`.
    pub headline: String,
    /// What Hermes does not know; the first thing a narrow bar drops.
    pub explanation: Option<String>,
    /// The key that does what the link does, spelled for this platform.
    pub key: Option<String>,
    pub link: String,
    pub on_press: M,
    pub font: f32,
}

const KEY_CAP_PADDING: f32 = 8.0;
const LINK_PADDING: f32 = 2.0 * spacing::XS;

/// The name as it is shown in `width` and whether the explanation fits: first the explanation
/// goes, then the middle of the name; the key and the link never.
fn fit_waiting_line<M>(line: &WaitingLine<M>, width: f32) -> (String, bool) {
    let size = line.font;
    let wide = |text: &str| format::estimated_width(text, size);
    let separator = wide(DETAIL_SEPARATOR);
    let icon = size + spacing::XS;
    let answer = separator
        + line.key.as_deref().map_or(0.0, |key| {
            format::estimated_width(key, font_size::KEY_CAP) + KEY_CAP_PADDING + spacing::XS
        })
        + wide(&line.link)
        + LINK_PADDING;
    let without_name = separator + icon + wide(&line.headline) + answer;
    let explanation = line
        .explanation
        .as_deref()
        .map_or(0.0, |sentence| separator + wide(sentence));
    let name_room = width - without_name;
    if wide(&line.name) + explanation <= name_room {
        return (line.name.clone(), line.explanation.is_some());
    }
    let name = format::fit_middle(&line.name, name_room, size);
    (name, false)
}

pub fn hermes_waiting_line<'a, M: Clone + 'a>(
    line: WaitingLine<M>,
    colors: &Palette,
) -> Element<'a, M> {
    let palette = *colors;
    let size = line.font;
    iced::widget::responsive(move |bounds| {
        let (shown_name, with_explanation) = fit_waiting_line(&line, bounds.width);
        let dim = |content: String| {
            text(content)
                .size(size)
                .font(APP_FONT)
                .color(palette.dim_text)
                .wrapping(Wrapping::None)
        };
        let mut cells = row![
            dim(shown_name),
            dim(DETAIL_SEPARATOR.to_owned()),
            container(state_glyph_inked(
                HermesFileState::Inquiry,
                &palette,
                0.0,
                Some(palette.text)
            ))
            .padding(Padding::ZERO.right(spacing::XS)),
            text(line.headline.clone())
                .size(size)
                .font(APP_FONT_BOLD)
                .color(palette.text)
                .wrapping(Wrapping::None),
        ]
        .align_y(alignment::Vertical::Center);
        if let Some(sentence) = line.explanation.as_ref().filter(|_| with_explanation) {
            cells = cells.push(dim(format!("{DETAIL_SEPARATOR}{sentence}")));
        }
        cells = cells.push(dim(DETAIL_SEPARATOR.to_owned()));
        if let Some(label) = &line.key {
            cells = cells.push(
                container(crate::kit::key_cap(label, &palette))
                    .padding(Padding::ZERO.right(spacing::XS)),
            );
        }
        cells = cells.push(
            iced::widget::button(
                iced::widget::rich_text([iced::widget::span::<(), _>(line.link.clone())
                    .color(palette.border)
                    .underline(true)])
                .size(size)
                .font(APP_FONT)
                .wrapping(Wrapping::None),
            )
            .on_press(line.on_press.clone())
            .padding([0.0, spacing::XS])
            .style(theme::named_link_button(&palette)),
        );
        cells.into()
    })
    .into()
}

#[cfg(test)]
mod waiting_tests {
    use super::*;

    fn line(explanation: Option<&str>) -> WaitingLine<()> {
        WaitingLine {
            name: "2026-05 Vertrag ing.pdf".to_owned(),
            headline: "Wartet auf dich: Keine Regel passt".to_owned(),
            explanation: explanation.map(str::to_owned),
            key: Some("\u{2318}\u{21e7}D".to_owned()),
            link: "Frage beantworten".to_owned(),
            on_press: (),
            font: 11.0,
        }
    }

    #[test]
    fn a_wide_bar_shows_everything() {
        let (name, explained) = fit_waiting_line(&line(Some("Hermes weiss es nicht")), 1200.0);
        assert_eq!(name, "2026-05 Vertrag ing.pdf");
        assert!(explained);
    }

    #[test]
    fn the_explanation_goes_before_the_name_is_cut() {
        let line = line(Some("Hermes weiss es nicht"));
        let widths = || {
            (0..1500)
                .rev()
                .map(|width| (width, fit_waiting_line(&line, width as f32)))
        };
        let explanation_gone = widths().find(|(_, (_, explained))| !explained).unwrap().0;
        let name_cut = widths().find(|(_, (name, _))| *name != line.name).unwrap();
        assert!(
            explanation_gone > name_cut.0,
            "{explanation_gone} {}",
            name_cut.0
        );
        assert!(
            name_cut.1 .0.contains('\u{2026}') && name_cut.1 .0.ends_with(".pdf"),
            "{}",
            name_cut.1 .0
        );
    }
}
