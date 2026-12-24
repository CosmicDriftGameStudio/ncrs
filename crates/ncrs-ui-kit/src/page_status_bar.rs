//! The bottom bar of a page that takes the whole window (Settings, System):
//! a mode field, one line in the middle, a note at the right.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Row};
use iced::{alignment, Background, Border, Color, Element, Length, Theme};

use crate::format::estimated_width;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

/// What the middle of the bar says; a failure beats a notice beats the hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageStatusLine<'a> {
    Failure(&'a str),
    Notice(&'a str),
    Hint(&'a str),
    /// Keys with what they do, each key on a cap: `(key, label)`.
    Keys(&'a [(&'a str, &'a str)]),
    /// A dim place (`Hermes › Aktivität`) in front of the keys.
    PlaceKeys(&'a str, &'a [(&'a str, &'a str)]),
}

#[derive(Debug, Clone, Copy)]
pub struct PageStatusBar<'a> {
    pub mode: &'a str,
    pub line: PageStatusLine<'a>,
    /// Dim text at the right end.
    pub right: Option<&'a str>,
}

/// A warning in the bar that can be pressed: orange text on a tinted segment with a bar at its left edge.
#[derive(Debug, Clone)]
pub struct WarningSegment<M> {
    pub text: String,
    pub tooltip: Option<String>,
    pub on_press: M,
}

const WARNING_TINT: f32 = 0.14;
const WARNING_EDGE: f32 = 2.0;

/// The drive is nearly full: the bar of any page shows this at its right end, and pressing it sends `on_press`.
#[derive(Debug, Clone)]
pub struct DiskWarning<M> {
    pub percent: u8,
    pub lang: ncrs_i18n::Language,
    pub on_press: M,
    /// The key that opens the Platz tab, shown at the end of the hint; empty when it has none.
    pub key: String,
}

impl<M> DiskWarning<M> {
    /// The warning of a page that has the used share of the drive, when it is past the warn level.
    pub fn of(percent: Option<u8>, lang: ncrs_i18n::Language, on_press: M) -> Option<Self> {
        percent.map(|used_percent| Self {
            percent: used_percent,
            lang,
            on_press,
            key: String::new(),
        })
    }

    /// The warning with the key of the Platz tab (for example `⌘⌥P`) in its text.
    #[must_use]
    pub fn with_key(mut self, key: &str) -> Self {
        self.key = key.to_owned();
        self
    }
}

fn disk_segment<M>(warning: DiskWarning<M>) -> WarningSegment<M> {
    let lang = warning.lang;
    WarningSegment {
        text: if warning.key.is_empty() {
            ncrs_i18n::fill_template(
                lang.text(ncrs_i18n::Msg::StatusDiskHint),
                &[("{percent}", &warning.percent.to_string())],
            )
        } else {
            ncrs_i18n::fill_template(
                lang.text(ncrs_i18n::Msg::StatusDiskHintKey),
                &[
                    ("{percent}", &warning.percent.to_string()),
                    ("{key}", &warning.key),
                ],
            )
        },
        tooltip: Some(lang.text(ncrs_i18n::Msg::StatusDiskHintTooltip).to_owned()),
        on_press: warning.on_press,
    }
}

pub fn warning_segment<'a, M: Clone + 'a>(
    warning: WarningSegment<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let orange = theme::git::orange();
    let pressable = button(
        text(warning.text)
            .size(font_size::SMALL)
            .color(orange)
            .wrapping(Wrapping::None)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
    )
    .on_press(warning.on_press)
    .padding([0.0, spacing::L])
    .height(Length::Fill)
    .style(move |_: &Theme, _| button::Style {
        background: Some(Background::Color(orange.scale_alpha(WARNING_TINT))),
        text_color: orange,
        border: Border::default(),
        ..button::Style::default()
    });
    let segment: Element<'a, M> = container(row![
        container("")
            .width(WARNING_EDGE)
            .height(Length::Fill)
            .style(theme::line(orange)),
        container(pressable).center_y(Length::Fill),
    ])
    .height(Length::Fill)
    .into();
    match warning.tooltip {
        Some(tip) => {
            crate::kit::tooltip(segment, tip, iced::widget::tooltip::Position::Top, palette)
        }
        None => segment,
    }
}

/// The keys that fit, the others given up for a `…`. The way out (the last) and the menu stay:
/// the menu names what is given up.
fn key_line<'a, M: 'a>(keys: &[(&str, &str)], palette: &Palette) -> Element<'a, M> {
    let owned: Vec<(String, String)> = keys
        .iter()
        .map(|(key, label)| ((*key).to_owned(), (*label).to_owned()))
        .collect();
    let colors = *palette;
    iced::widget::responsive(move |bounds| {
        let room = bounds.width - 2.0 * spacing::L;
        let shown: Vec<(&str, &str)> = owned
            .iter()
            .map(|(key, label)| (key.as_str(), label.as_str()))
            .collect();
        let line = match fitting(&shown, room) {
            Some((first, kept)) => row![
                key_row(&first, &colors),
                text("…").size(font_size::SMALL).color(colors.dim_text),
                key_row(&kept, &colors),
            ]
            .align_y(alignment::Vertical::Center)
            .into(),
            None => key_row(&shown, &colors),
        };
        container(line).center_y(Length::Fill).into()
    })
    .into()
}

fn key_width((key, label): &(&str, &str)) -> f32 {
    estimated_width(key, font_size::KEY_CAP)
        + estimated_width(label, font_size::SMALL)
        + 2.0 * spacing::XS
        + 2.0 * spacing::L
}

type Keys<'k> = Vec<(&'k str, &'k str)>;

/// The keys that fit into `room` before the `…` and the ones kept after it; `None` when all fit.
fn fitting<'k>(keys: &[(&'k str, &'k str)], room: f32) -> Option<(Keys<'k>, Keys<'k>)> {
    let width = |some: &[(&str, &str)]| some.iter().map(key_width).sum::<f32>();
    if width(keys) <= room {
        return None;
    }
    let (last, before) = keys.split_last()?;
    let (mut kept, others): (Keys<'k>, Keys<'k>) = before
        .iter()
        .partition(|(key, _)| *key == crate::format::menu_key_label());
    kept.push(*last);
    let mut used = width(&kept) + estimated_width("…", font_size::SMALL) + 2.0 * spacing::L;
    let first = others
        .into_iter()
        .take_while(|key| {
            used += key_width(key);
            used <= room
        })
        .collect();
    Some((first, kept))
}

fn key_row<'a, M: 'a>(keys: &[(&str, &str)], palette: &Palette) -> Element<'a, M> {
    let mut line = Row::new()
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center);
    for (key, label) in keys {
        let cap = container(
            text((*key).to_owned())
                .size(font_size::KEY_CAP)
                .wrapping(Wrapping::None),
        )
        .padding(iced::Padding {
            top: 0.0,
            right: spacing::XS + 2.0,
            bottom: 0.0,
            left: spacing::XS - 1.0,
        })
        .style(theme::key_cap(palette, false));
        line = line.push(
            row![
                cap,
                text((*label).to_owned())
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None),
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center),
        );
    }
    container(line).padding([0.0, spacing::L]).into()
}

/// The field at the left end of a bar that names the page.
pub fn mode_field<'a, M: 'a>(mode: &str, palette: &Palette) -> Element<'a, M> {
    container(
        text(mode.to_owned())
            .size(font_size::SMALL)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, spacing::L])
    .height(Length::Fill)
    .align_y(alignment::Vertical::Center)
    .style(theme::mode_field(palette))
    .into()
}

/// The bar of a page; the warning of the app (a nearly full drive) gets its own slot at the right end.
pub fn page_status_bar<'a, M: Clone + 'a>(
    bar: PageStatusBar<'_>,
    warning: Option<DiskWarning<M>>,
    palette: &Palette,
) -> Element<'a, M> {
    page_status_bar_with_trouble(bar, warning, None, palette)
}

/// The bar of a page with, after the dim text at the right end, a failure in the error colour
/// (a mail account that is out of reach).
pub fn page_status_bar_with_trouble<'a, M: Clone + 'a>(
    bar: PageStatusBar<'_>,
    warning: Option<DiskWarning<M>>,
    trouble: Option<&str>,
    palette: &Palette,
) -> Element<'a, M> {
    let small = |content: String, color: Color| {
        container(
            text(content)
                .size(font_size::SMALL)
                .color(color)
                .wrapping(Wrapping::None),
        )
        .padding([0.0, spacing::L])
    };
    let mode = mode_field(bar.mode, palette);
    let middle: Element<'a, M> = match bar.line {
        PageStatusLine::Failure(failure) => small(failure.to_owned(), palette.error).into(),
        PageStatusLine::Notice(notice) => {
            small(format!("\u{2713} {notice}"), palette.success).into()
        }
        PageStatusLine::Hint(hint) => small(hint.to_owned(), palette.dim_text).into(),
        PageStatusLine::Keys(keys) => key_line(keys, palette),
        PageStatusLine::PlaceKeys(place, keys) => row![
            small(place.to_owned(), palette.dim_text),
            key_line(keys, palette)
        ]
        .align_y(alignment::Vertical::Center)
        .into(),
    };
    // The keys give way (cut at the right) before the warning at the end loses its room.
    let mut line = row![mode, container(middle).width(Length::Fill).clip(true)]
        .align_y(alignment::Vertical::Center);
    if let Some(right) = bar.right {
        line = line.push(small(right.to_owned(), palette.dim_text));
    }
    if let Some(trouble_text) = trouble {
        line = line.push(small(trouble_text.to_owned(), palette.error));
    }
    if let Some(shown_warning) = warning {
        line = line.push(warning_segment(disk_segment(shown_warning), palette));
    }
    bar_frame(line.into(), palette)
}

/// The bar of a page that shows its keys and nothing else: no mode field, no status.
pub fn page_key_bar<'a, M: 'a>(keys: &[(&str, &str)], palette: &Palette) -> Element<'a, M> {
    bar_frame(key_line(keys, palette), palette)
}

fn bar_frame<'a, M: 'a>(line: Element<'a, M>, palette: &Palette) -> Element<'a, M> {
    container(column![
        theme::horizontal_rule(palette.border_inactive),
        container(line).width(Length::Fill).height(Length::Fill),
    ])
    .height(size::STATUS_BAR)
    .width(Length::Fill)
    .style(theme::statusbar(palette))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_warning_shows_the_key_of_the_platz_tab_when_it_has_one() {
        let warning = DiskWarning::of(Some(91), ncrs_i18n::Language::English, ()).unwrap();
        assert!(!disk_segment(warning.clone()).text.contains('\u{2318}'));
        let keyed = disk_segment(warning.with_key("\u{2318}\u{2325}P"));
        assert!(keyed.text.contains("\u{2318}\u{2325}P"), "{}", keyed.text);
    }

    #[test]
    fn a_narrow_bar_gives_up_keys_in_between_and_keeps_the_menu_and_the_way_out() {
        let menu = (crate::format::menu_key_label(), "menu");
        let keys = [
            ("a", "one"),
            ("b", "two"),
            menu,
            ("Tab", "next"),
            ("Esc", "closes"),
        ];
        let all: f32 = keys.iter().map(key_width).sum();
        assert_eq!(fitting(&keys, all), None);
        let (first, kept) = fitting(&keys, all - 1.0).unwrap();
        assert!(!first.is_empty() && first.len() < 3, "{first:?}");
        assert_eq!(kept, [menu, ("Esc", "closes")]);
        assert_eq!(fitting(&keys, 0.0).unwrap().0, []);
    }
}
