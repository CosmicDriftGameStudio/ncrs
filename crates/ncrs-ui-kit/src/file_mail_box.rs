//! The box that takes the place of the mail tab when "Show the mail" of a file cannot reach a
//! mail, and the small list that asks which of two mails is meant: the file name on top, the
//! reason, the step that helps.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column, Row, Space};
use iced::{alignment, Color, Element, Length, Padding};

use crate::kit::{self, Icon, Tone};
use crate::palette::Palette;
use crate::popup_menu::{menu_entry_colors, menu_item};
use crate::theme::{self, font_size, spacing};

/// Indent of the step lines: as far as the text of a reason line, behind its icon.
const STEP_INDENT: f32 = 21.0;
const PICK_HEIGHT_PAD: f32 = 2.0;

/// The frame: `name` in bold on the left and, for a file with a mail, the filed tick and the
/// envelope on the right; `lines` below.
pub fn file_mail_box<'a, M: Clone + 'a>(
    name: &str,
    has_mail_mark: bool,
    lines: Vec<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut marks = row![]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center);
    if has_mail_mark {
        marks = marks
            .push(kit::icon(Icon::CircleCheck, palette.success))
            .push(kit::icon(Icon::Mail, palette.dim_text));
    }
    let head = row![
        text(name.to_owned())
            .size(font_size::BODY)
            .font(crate::APP_FONT_BOLD)
            .color(palette.text)
            .wrapping(Wrapping::None),
        Space::new().width(Length::Fill),
        marks,
    ]
    .align_y(alignment::Vertical::Center);
    container(column![
        container(head).padding([spacing::XS, spacing::L]),
        theme::horizontal_rule(palette.border_inactive),
        container(Column::with_children(lines).spacing(spacing::XS))
            .padding([spacing::M, spacing::L]),
    ])
    .width(Length::Fill)
    .style(theme::dialog(palette))
    .into()
}

/// A dim sentence.
pub fn mail_box_dim<'a, M: 'a>(content: String, palette: &Palette) -> Element<'a, M> {
    text(content)
        .size(font_size::BODY)
        .color(palette.dim_text)
        .wrapping(Wrapping::None)
        .into()
}

/// The reason: an icon, the sentence in `ink` and, below it under the sentence, a dim tail
/// that wraps inside the box.
pub fn mail_box_reason<'a, M: 'a>(
    icon: Icon,
    icon_ink: Color,
    content: String,
    content_ink: Color,
    dim_tail: Option<String>,
    palette: &Palette,
) -> Element<'a, M> {
    let line = row![
        kit::icon(icon, icon_ink),
        text(content)
            .size(font_size::BODY)
            .color(content_ink)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let Some(tail) = dim_tail else {
        return line.into();
    };
    column![
        line,
        container(
            text(tail)
                .size(font_size::BODY)
                .color(palette.dim_text)
                .wrapping(Wrapping::Word),
        )
        .padding(Padding::ZERO.left(STEP_INDENT)),
    ]
    .into()
}

/// The steps that help, as buttons that wrap to a second line when the box is narrow. A step
/// that cannot be taken back is drawn in the danger tone.
pub fn mail_box_steps<'a, M: Clone + 'a>(
    steps: Vec<(String, M, Tone)>,
    palette: &Palette,
) -> Element<'a, M> {
    let line =
        Row::with_children(steps.into_iter().map(|(label, on_press, tone)| {
            kit::small_button(&label, Some(on_press), tone, palette)
        }))
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(spacing::XS);
    container(line)
        .padding(Padding::ZERO.left(STEP_INDENT))
        .into()
}

/// `line` set apart from the lines above it, for a second subject in the box.
pub fn mail_box_apart<'a, M: 'a>(line: Element<'a, M>) -> Element<'a, M> {
    container(line)
        .padding(Padding::ZERO.top(spacing::M))
        .into()
}

/// An entry the user can take: `selected` is the highlighted one; without `on_press` it is grey.
pub fn mail_box_pick<'a, M: Clone + 'a>(
    label: String,
    right: Option<String>,
    selected: bool,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let (ink, hint_ink) = menu_entry_colors(palette, on_press.is_some(), selected);
    let mut content = row![text(label)
        .size(font_size::BODY)
        .color(ink)
        .wrapping(Wrapping::None)]
    .push(Space::new().width(Length::Fill))
    .align_y(alignment::Vertical::Center);
    if let Some(hint) = right {
        content = content.push(
            text(hint)
                .size(font_size::SMALL)
                .color(hint_ink)
                .wrapping(Wrapping::None),
        );
    }
    container(menu_item(content, selected, on_press, None, palette))
        .padding(Padding::ZERO.top(PICK_HEIGHT_PAD))
        .into()
}

/// The keys under the list: a cap and its verb, one after the other.
pub fn mail_box_keys<'a, M: Clone + 'a>(
    keys: Vec<(String, String)>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut line = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    for (cap, verb) in keys {
        line = line.push(
            row![
                kit::key_cap(&cap, palette),
                text(verb)
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None),
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center),
        );
    }
    line.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ThemePreset;

    #[test]
    fn the_box_builds_with_every_kind_of_line() {
        let palette = ThemePreset::Dracula.palette();
        let lines: Vec<Element<'_, u8>> = vec![
            mail_box_dim("Came by mail".to_owned(), &palette),
            mail_box_reason(
                Icon::Trash,
                palette.dim_text,
                "in the trash".to_owned(),
                palette.text,
                Some("note".to_owned()),
                &palette,
            ),
            mail_box_steps(
                vec![
                    ("Read".to_owned(), 1, Tone::Secondary),
                    ("Remove".to_owned(), 2, Tone::Danger),
                ],
                &palette,
            ),
            mail_box_pick(
                "Show".to_owned(),
                Some("no mail".to_owned()),
                false,
                None,
                &palette,
            ),
            mail_box_keys(vec![("Esc".to_owned(), "close".to_owned())], &palette),
        ];
        let _box = file_mail_box("a.pdf", true, lines, &palette);
    }
}
