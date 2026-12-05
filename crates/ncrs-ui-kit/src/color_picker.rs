//! Choosing a color: the part that opens under a settings row, and a segmented
//! group whose options carry a color dot.

use iced::widget::button as widget_button;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column, Row};
use iced::{alignment, Border, Color, Element, Length};

use crate::kit::{self, Tone};
use crate::palette::{hex, Palette};
use crate::theme::{self, font_size, radius, size, spacing};

/// How many hues and how many lightness steps the grid has.
const HUES: usize = TONE_COLUMNS;
/// Tones to a line of the grid.
pub const TONE_COLUMNS: usize = 12;
const LIGHTNESS_STEPS: [f32; 4] = [0.78, 0.65, 0.52, 0.40];
const TONE_SATURATION: f32 = 0.55;
const TONE_SIZE: f32 = 26.0;
const DOT_SIZE: f32 = 8.0;
const HEX_FIELD_WIDTH: f32 = 130.0;
pub const COLOR_PICKER_HEX_FIELD_ID: &str = "color-picker-hex";

/// An RGB color from hue (degrees), saturation and lightness (0 to 1).
fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let second = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    let (red, green, blue) = match sector {
        s if s < 1.0 => (chroma, second, 0.0),
        s if s < 2.0 => (second, chroma, 0.0),
        s if s < 3.0 => (0.0, chroma, second),
        s if s < 4.0 => (0.0, second, chroma),
        s if s < 5.0 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let shift = lightness - chroma / 2.0;
    Color::from_rgb(red + shift, green + shift, blue + shift)
}

/// The fixed tones of the grid, row by row (lightness steps are the rows).
pub fn tone_grid() -> Vec<Vec<Color>> {
    LIGHTNESS_STEPS
        .iter()
        .map(|&lightness| {
            (0..HUES)
                .map(|step| {
                    from_hsl(
                        step as f32 * 360.0 / HUES as f32,
                        TONE_SATURATION,
                        lightness,
                    )
                })
                .collect()
        })
        .collect()
}

/// The position in the grid (line by line) of the tone that lies closest to `color`.
pub fn nearest_tone(color: Color) -> usize {
    let distance = |tone: &Color| {
        (tone.r - color.r).powi(2) + (tone.g - color.g).powi(2) + (tone.b - color.b).powi(2)
    };
    tone_grid()
        .iter()
        .flatten()
        .enumerate()
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        .map_or(0, |(position, _)| position)
}

/// What the picker shows; every text is already worded.
#[derive(Debug)]
pub struct ColorPicker<M> {
    pub before_title: String,
    pub before: Color,
    /// "#b39ddb aus Cosmic".
    pub before_note: String,
    pub schemes_title: String,
    pub schemes: Vec<(String, Color)>,
    pub tones_title: String,
    pub new_title: String,
    pub draft: String,
    /// The color the draft stands for, `None` while it is not a color.
    pub chosen: Option<Color>,
    /// The tone of the grid the keyboard stands on, outlined.
    pub active_tone: Option<usize>,
    /// The contrast line in plain words and whether it reads well.
    pub contrast: Option<(String, bool)>,
    /// "in config.toml: tagged".
    pub config_name: String,
    pub cancel_label: String,
    pub apply_label: String,
    pub on_tone: fn(String) -> M,
    pub on_draft: fn(String) -> M,
    pub on_cancel: M,
    pub on_apply: M,
}

fn small<'a, M: 'a>(content: String, color: Color) -> Element<'a, M> {
    text(content)
        .size(font_size::SMALL)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

fn dot_swatch<'a, M: 'a>(fill: Color, palette: &Palette) -> Element<'a, M> {
    container("")
        .width(size::ROW / 2.0)
        .height(size::ROW / 2.0)
        .style(theme::swatch(fill, palette.dim_text))
        .into()
}

fn tone_button<'a, M: Clone + 'a>(
    color: Color,
    on_press: M,
    chosen: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let outline = if chosen {
        palette.text
    } else {
        palette.dim_text
    };
    widget_button(
        container("")
            .width(TONE_SIZE)
            .height(TONE_SIZE)
            .style(theme::swatch(color, outline)),
    )
    .padding(0)
    .on_press(on_press)
    .style(|_, _| widget_button::Style::default())
    .into()
}

/// The picker as it stands under a settings row.
pub fn color_picker<'a, M: Clone + 'a>(
    picker: ColorPicker<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let dim = palette.dim_text;
    let before = column![
        small(picker.before_title, dim),
        row![
            dot_swatch(picker.before, palette),
            small(picker.before_note, palette.text)
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
        small(picker.schemes_title, dim),
    ]
    .spacing(spacing::XS);
    let schemes = picker.schemes.into_iter().fold(
        Column::new().spacing(spacing::XS),
        |list, (name, color)| {
            let message = (picker.on_tone)(hex(color));
            list.push(
                widget_button(
                    row![dot_swatch(color, palette), small(name, palette.text)]
                        .spacing(spacing::M)
                        .align_y(alignment::Vertical::Center),
                )
                .padding(0)
                .on_press(message)
                .style(|_, _| widget_button::Style::default()),
            )
        },
    );
    let grid = tone_grid().into_iter().enumerate().fold(
        Column::new().spacing(spacing::XS),
        |rows, (line_at, line)| {
            rows.push(line.into_iter().enumerate().fold(
                Row::new().spacing(spacing::XS),
                |cells, (cell_at, color)| {
                    cells.push(tone_button(
                        color,
                        (picker.on_tone)(hex(color)),
                        picker.active_tone == Some(line_at * HUES + cell_at),
                        palette,
                    ))
                },
            ))
        },
    );
    let swatch = picker.chosen.unwrap_or(picker.before);
    let field = kit::text_field(
        "#rrggbb",
        &picker.draft,
        COLOR_PICKER_HEX_FIELD_ID,
        Some(picker.on_draft),
        picker.on_apply.clone(),
        palette,
    );
    let mut new = Column::new()
        .push(small(picker.new_title, dim))
        .push(
            row![
                dot_swatch(swatch, palette),
                container(field).width(HEX_FIELD_WIDTH)
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        )
        .spacing(spacing::XS);
    if let Some((line, good)) = picker.contrast {
        new = new.push(small(
            format!("{} {line}", if good { '\u{2713}' } else { '!' }),
            if good { palette.success } else { palette.error },
        ));
    }
    new = new.push(small(picker.config_name, dim)).push(
        row![
            kit::key_button(
                &picker.cancel_label,
                "Esc",
                Some(picker.on_cancel),
                Tone::Secondary,
                palette
            ),
            kit::key_button(
                &picker.apply_label,
                kit::ENTER_KEY,
                picker.chosen.map(|_| picker.on_apply),
                Tone::Primary,
                palette
            ),
        ]
        .spacing(spacing::M),
    );
    container(
        row![
            column![before, schemes]
                .spacing(spacing::XS)
                .width(Length::Shrink),
            column![
                row![
                    small(picker.tones_title, dim),
                    kit::key_cap("\u{2191}\u{2193}\u{2190}\u{2192}", palette)
                ]
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
                grid
            ]
            .spacing(spacing::XS),
            new.width(Length::Shrink)
        ]
        .spacing(spacing::XL),
    )
    .padding(spacing::M)
    .style(theme::outlined(palette))
    .into()
}

/// [`kit::segmented`] with a dot of the option's color before each label.
pub fn segmented_dotted<'a, M: Clone + 'a>(
    options: &[(&str, M, Option<Color>)],
    selected: usize,
    on_cursor: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let buttons = options
        .iter()
        .enumerate()
        .map(|(index, (label, message, dot))| {
            let mut content = Row::new()
                .spacing(spacing::XS)
                .align_y(alignment::Vertical::Center);
            if let Some(color) = *dot {
                content = content.push(container("").width(DOT_SIZE).height(DOT_SIZE).style(
                    move |_| container::Style {
                        background: Some(color.into()),
                        border: Border {
                            radius: radius::CORNER.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    },
                ));
            }
            content = content.push(
                text((*label).to_owned())
                    .size(font_size::BODY)
                    .wrapping(Wrapping::None),
            );
            Element::from(
                widget_button(container(content).center_y(Length::Fill))
                    .padding([0.0, spacing::M])
                    .height(size::ROW)
                    .on_press(message.clone())
                    .style(move |theme: &iced::Theme, status| {
                        if on_cursor {
                            theme::segment_button_on_cursor(&colors, index == selected)(
                                theme, status,
                            )
                        } else {
                            theme::segment_button(&colors, index == selected)(theme, status)
                        }
                    }),
            )
        });
    let group = container(Row::with_children(buttons));
    if on_cursor {
        group.style(theme::segment_group_on_cursor(palette)).into()
    } else {
        group.style(theme::segment_group(palette)).into()
    }
}

/// A small color square that presses to open the picker of its row.
pub fn swatch_button<'a, M: Clone + 'a>(
    color: Color,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    widget_button(
        container("")
            .width(16.0)
            .height(16.0)
            .style(theme::swatch(color, palette.dim_text)),
    )
    .padding(0)
    .on_press(on_press)
    .style(|_, _| widget_button::Style::default())
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_has_twelve_hues_in_four_lightness_steps_without_repeats() {
        let grid = tone_grid();
        assert_eq!(grid.len(), 4);
        assert!(grid.iter().all(|line| line.len() == 12));
        let mut all: Vec<String> = grid.iter().flatten().map(|&color| hex(color)).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 48);
    }
}
