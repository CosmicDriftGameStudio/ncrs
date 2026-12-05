//! What a delete dialog lists: a line per thing with its name, its folder, what was checked,
//! a bar and the size, and a sum line closing the bordered box.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, scrollable, text};
use iced::{alignment, Color, Element, Length, Padding};

use crate::format::ellipsize_path_middle;
use crate::kit;
use crate::layout::SIZE_COLUMN_WIDTH;
use crate::page_text::{ellipsis_line, CutAt};
use crate::palette::Palette;
use crate::size_row::size_bar;
use crate::theme::{self, font_size, spacing};
use crate::APP_FONT_BOLD;

/// The check text takes its own column so the name never gives way to it.
const CHECK_CELL: f32 = 180.0;
/// One line per thing: the name, then the dim folder.
pub const LINE_HEIGHT: f32 = 28.0;
const BAR_CELL: f32 = 96.0;
/// The path keeps its first and its last folder whole within this many characters.
const PATH_CHARS: usize = 30;

#[derive(Debug, Clone)]
pub struct ConfirmLine {
    pub name: String,
    pub path: String,
    /// The first check that was made, shown with a tick.
    pub check: Option<String>,
    pub size_text: String,
    /// Against the biggest line, `0.0` to `1.0`.
    pub fraction: f32,
    pub color: Color,
}

/// The sum under the lines: its label and the size.
#[derive(Debug, Clone)]
pub struct ConfirmSum {
    pub label: String,
    pub size_text: String,
}

fn line_view<'a, M: 'a>(line: ConfirmLine, palette: &Palette) -> Element<'a, M> {
    let words = |content: String, font: f32, ink: Color| {
        text(content).size(font).color(ink).wrapping(Wrapping::None)
    };
    let check = line
        .check
        .map_or_else(String::new, |check| format!("{check} \u{2713}"));
    container(
        row![
            words(line.name, font_size::BODY, palette.text),
            container(kit::tooltip(
                ellipsis_line(
                    ellipsize_path_middle(&line.path, PATH_CHARS),
                    font_size::SMALL,
                    crate::APP_FONT,
                    palette.dim_text,
                    CutAt::Middle,
                ),
                line.path.clone(),
                iced::widget::tooltip::Position::Top,
                palette,
            ))
            .width(Length::Fill)
            .clip(true),
            container(words(check, font_size::SMALL, palette.success))
                .width(CHECK_CELL)
                .align_x(alignment::Horizontal::Right),
            container(size_bar(line.fraction, line.color)).width(BAR_CELL),
            container(words(line.size_text, font_size::BODY, palette.text))
                .width(SIZE_COLUMN_WIDTH)
                .align_x(alignment::Horizontal::Right),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
    )
    .height(LINE_HEIGHT)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The lines in a bordered box that scrolls at `scroll_height`; the sum stays under them.
pub fn confirm_list<'a, M: Clone + 'a>(
    lines: Vec<ConfirmLine>,
    sum: Option<ConfirmSum>,
    scroll_height: f32,
    palette: &Palette,
) -> Element<'a, M> {
    let body = container(column(
        lines.into_iter().map(|line| line_view(line, palette)),
    ))
    .padding(Padding {
        top: spacing::XS,
        bottom: spacing::XS,
        left: spacing::M,
        right: spacing::XL,
    });
    let sum_fill = iced::Background::Color(palette.panel);
    let mut inside = column![scrollable(body).height(scroll_height)];
    if let Some(shown_sum) = sum {
        inside = inside
            .push(theme::horizontal_rule(palette.border_inactive))
            .push(
                container(
                    row![
                        text(shown_sum.label)
                            .size(font_size::BODY)
                            .font(APP_FONT_BOLD)
                            .wrapping(Wrapping::None),
                        iced::widget::Space::new().width(Length::Fill),
                        text(shown_sum.size_text)
                            .size(font_size::BODY)
                            .font(APP_FONT_BOLD)
                            .wrapping(Wrapping::None),
                    ]
                    .align_y(alignment::Vertical::Center),
                )
                .padding([spacing::XS, spacing::M])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(sum_fill),
                    ..container::Style::default()
                }),
            );
    }
    container(inside)
        .width(Length::Fill)
        .style(theme::outlined(palette))
        .into()
}
