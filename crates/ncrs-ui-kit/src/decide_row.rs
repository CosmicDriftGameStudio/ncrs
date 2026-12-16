//! The pieces of the pane in which the user decides what of their own files goes to the trash:
//! the column titles, a group head with its tick, the rows of files, the "more" row, and the
//! narrow overview beside the list. All of them share the columns of [`FileColumns`].

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, responsive, row, text, Space};
use iced::{alignment, Color, Element, Length};

use crate::kit::{self, Check};
use crate::page_text::{ellipsis_line, CutAt};
use crate::palette::Palette;
use crate::theme::git;
use crate::theme::{self, font_size, size, spacing};
use crate::APP_FONT_BOLD;

/// The tick, the name, the reason, the date, the size and the bar: the widths of the cells that a
/// row, a head and the column titles share, so the columns stay in line.
#[derive(Debug)]
pub struct FileColumns;

impl FileColumns {
    pub const TICK: f32 = 32.0;
    // The reason ("same content in ~/Downloads/…") is longer than a file name.
    pub const NAME_PORTION: u16 = 5;
    pub const REASON_PORTION: u16 = 4;
    pub const DATE: f32 = 100.0;
    pub const SIZE: f32 = 80.0;
    pub const BAR: f32 = 120.0;
    // What a narrow list gives up, in this order: the gap in the date cell, the width of the bar,
    // the bar, the reason. The name keeps at least `NAME_MIN`.
    const NAME_MIN: f32 = 160.0;
    const DATE_MIN: f32 = 76.0;
    const BAR_MIN: f32 = 40.0;
    const BAR_HEIGHT: f32 = 8.0;
    const BAR_PORTIONS: u16 = 1000;
}

/// The widths of the cells that give way when the list is narrow.
#[derive(Debug, Clone, Copy)]
struct Columns {
    date: f32,
    /// The width of the bar; `0.0` when it is left out.
    bar: f32,
    reason: bool,
}

impl Columns {
    /// The cells for a row that is `width` wide inside its margins.
    fn for_width(width: f32) -> Self {
        let name_share = f32::from(FileColumns::NAME_PORTION)
            / f32::from(FileColumns::NAME_PORTION + FileColumns::REASON_PORTION);
        let need = FileColumns::NAME_MIN / name_share;
        let fill = |date: f32, bar: f32| {
            let (bar_cell, bar_cells) = if bar > 0.0 {
                (bar + spacing::XL, 1.0)
            } else {
                (0.0, 0.0)
            };
            width
                - FileColumns::TICK
                - FileColumns::SIZE
                - date
                - bar_cell
                - spacing::M * (4.0 + bar_cells)
        };
        let date = (FileColumns::DATE + fill(FileColumns::DATE, FileColumns::BAR) - need)
            .clamp(FileColumns::DATE_MIN, FileColumns::DATE);
        let bar = (FileColumns::BAR + fill(date, FileColumns::BAR) - need).min(FileColumns::BAR);
        if bar >= FileColumns::BAR_MIN {
            return Self {
                date,
                bar,
                reason: true,
            };
        }
        Self {
            date,
            bar: 0.0,
            reason: fill(date, 0.0) >= need,
        }
    }

    fn bar_cell(self) -> f32 {
        if self.bar > 0.0 {
            self.bar + spacing::XL
        } else {
            0.0
        }
    }
}

fn cell<'a, M: 'a>(content: impl Into<Element<'a, M>>, width: f32) -> Element<'a, M> {
    container(content).width(width).clip(true).into()
}

fn one_line<'a, M: 'a>(content: String, font: f32, ink: Color) -> Element<'a, M> {
    text(content)
        .size(font)
        .color(ink)
        .wrapping(Wrapping::None)
        .into()
}

fn bold_line<'a, M: 'a>(content: String, font: f32, ink: Color) -> Element<'a, M> {
    text(content)
        .size(font)
        .color(ink)
        .font(APP_FONT_BOLD)
        .wrapping(Wrapping::None)
        .into()
}

/// A bar of `fraction` of its width in `color`, on a faint track.
fn bar<'a, M: 'a>(fraction: f32, color: Color, width: f32, palette: &Palette) -> Element<'a, M> {
    let filled = if fraction <= 0.0 {
        0
    } else {
        ((fraction.clamp(0.0, 1.0) * f32::from(FileColumns::BAR_PORTIONS)).round() as u16)
            .max(FileColumns::BAR_PORTIONS.div_euclid(60))
    };
    let part = |portion: u16, tint: Color| {
        container("")
            .width(Length::FillPortion(portion))
            .height(FileColumns::BAR_HEIGHT)
            .style(theme::line(tint))
    };
    let mut line = row![];
    if filled > 0 {
        line = line.push(part(filled, color));
    }
    if filled < FileColumns::BAR_PORTIONS {
        line = line.push(part(
            FileColumns::BAR_PORTIONS - filled,
            palette.border_inactive.scale_alpha(0.4),
        ));
    }
    container(line).width(width).into()
}

/// The titles above the rows: name, reason, date and size.
pub fn file_columns_header<'a, M: 'a>(labels: [&str; 4], palette: &Palette) -> Element<'a, M> {
    let owned_labels = labels.map(str::to_owned);
    let dim = palette.dim_text;
    let colors = *palette;
    let cells = responsive(move |size| {
        let columns = Columns::for_width(size.width);
        let [name, reason, date, size_title] = &owned_labels;
        let title = |label: &str| one_line(label.to_uppercase(), font_size::SMALL, dim);
        let mut line = row![
            cell(Space::new(), FileColumns::TICK),
            container(title(name))
                .width(Length::FillPortion(FileColumns::NAME_PORTION))
                .clip(true),
        ];
        if columns.reason {
            line = line.push(
                container(title(reason))
                    .width(Length::FillPortion(FileColumns::REASON_PORTION))
                    .clip(true),
            );
        }
        line = line.push(cell(title(date), columns.date)).push(
            container(title(size_title))
                .width(FileColumns::SIZE)
                .align_x(alignment::Horizontal::Right),
        );
        if columns.bar > 0.0 {
            line = line.push(Space::new().width(columns.bar_cell()));
        }
        container(
            line.spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    column![
        container(cells)
            .padding([0.0, spacing::XL])
            .height(size::COLUMN_HEADER)
            .style(move |_theme: &iced::Theme| container::Style {
                background: Some(colors.background.into()),
                ..container::Style::default()
            }),
        theme::horizontal_rule(palette.border_inactive),
    ]
    .into()
}

/// The title of a group head and the dim hint after it, cut to the width of the cell: the hint
/// goes first, then the title ends in `…`.
fn head_title<'a, M: 'a>(title: &str, hint: &str, ink: Color, dim: Color) -> Element<'a, M> {
    let upper_title = title.to_uppercase();
    let owned_hint = hint.to_owned();
    let cell = responsive(move |size| {
        let title_width = crate::format::estimated_width(&upper_title, font_size::SMALL);
        let hint_width = crate::format::estimated_width(&owned_hint, font_size::SMALL);
        let mut line = row![].spacing(spacing::M);
        if title_width + spacing::M + hint_width <= size.width {
            line = line
                .push(bold_line(upper_title.clone(), font_size::SMALL, ink))
                .push(one_line(owned_hint.clone(), font_size::SMALL, dim));
        } else {
            let shown = crate::format::fit_end(&upper_title, size.width, font_size::SMALL);
            line = line.push(bold_line(shown, font_size::SMALL, ink));
        }
        container(line)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center)
            .into()
    });
    container(cell).width(Length::Fill).clip(true).into()
}

pub struct GroupHead<M> {
    pub title: String,
    /// What the group means, dim after the title.
    pub hint: String,
    pub count: usize,
    pub size_text: String,
    /// The group against the biggest group, `0.0` to `1.0`.
    pub fraction: f32,
    pub color: Color,
    pub open: bool,
    pub check: Check,
    /// The group is not chosen: grey title and bar.
    pub dimmed: bool,
    /// The keys are on the head.
    pub focused: bool,
    pub on_toggle: M,
    pub on_check: M,
}

/// The head of a group of rows: fold arrow, tick for the whole group, title, hint, count, size
/// and a bar. A click folds, the tick chooses the group.
pub fn group_head<'a, M: Clone + 'a>(head: GroupHead<M>, palette: &Palette) -> Element<'a, M> {
    let colors = *palette;
    let focused = head.focused;
    let ink = if head.dimmed {
        palette.dim_text
    } else {
        palette.text
    };
    let arrow = if head.open { "\u{25be}" } else { "\u{25b8}" };
    let GroupHead {
        title,
        hint,
        count,
        size_text,
        fraction,
        color,
        dimmed,
        check,
        on_check,
        ..
    } = head;
    let dim = palette.dim_text;
    let border = palette.border_inactive;
    let bar_colors = *palette;
    let cells = responsive(move |size| {
        let columns = Columns::for_width(size.width);
        let tick = container(
            row![
                one_line(arrow.to_owned(), font_size::SMALL, ink),
                kit::checkbox(check, Some(on_check.clone()), &bar_colors),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        )
        .width(FileColumns::TICK);
        let mut line = row![
            tick,
            head_title(&title, &hint, ink, dim),
            container(one_line(
                if count > 0 {
                    count.to_string()
                } else {
                    String::new()
                },
                font_size::SMALL,
                dim,
            ))
            .width(columns.date),
            container(bold_line(size_text.clone(), font_size::SMALL, ink))
                .width(FileColumns::SIZE)
                .align_x(alignment::Horizontal::Right),
        ];
        if columns.bar > 0.0 {
            line = line.push(
                container(bar(
                    fraction,
                    if dimmed { border } else { color },
                    columns.bar,
                    &bar_colors,
                ))
                .width(columns.bar_cell()),
            );
        }
        container(
            line.spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    let framed = column![
        theme::horizontal_rule(palette.border_inactive),
        container(cells)
            .padding([0.0, spacing::XL])
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center)
            .style(move |theme: &iced::Theme| {
                if focused {
                    git::section_head_focused(&colors)(theme)
                } else {
                    git::section_head(&colors, false)(theme)
                }
            }),
        theme::horizontal_rule(palette.border_inactive),
    ];
    mouse_area(
        container(framed)
            .height(size::SECTION_HEAD)
            .width(Length::Fill),
    )
    .interaction(iced::mouse::Interaction::Pointer)
    .on_press(head.on_toggle)
    .into()
}

pub struct FileRow<M> {
    /// `None` for a row that cannot be ticked.
    pub check: Option<Check>,
    pub name: String,
    pub reason: String,
    pub date: String,
    pub size_text: String,
    pub fraction: f32,
    pub color: Color,
    /// Not chosen: name and size in the dim ink.
    pub dimmed: bool,
    /// The row of the cursor.
    pub cursor: bool,
    /// The cursor row while the list has the keys: outlined in the focus color.
    pub focused: bool,
    pub on_press: Option<M>,
    pub on_toggle: Option<M>,
}

fn row_frame<'a, M: Clone + 'a>(
    cells: Element<'a, M>,
    cursor: bool,
    focused: bool,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let framed = container(cells)
        .padding([0.0, spacing::XL])
        .width(Length::Fill)
        .height(size::ROW_TALL)
        .align_y(alignment::Vertical::Center)
        .style(move |theme: &iced::Theme| {
            let mut style = git::marked_row(&colors, false, false)(theme);
            if cursor {
                style.background = Some(iced::Background::Color(colors.tagged_inactive));
                style.text_color = Some(colors.text);
            }
            if cursor && focused {
                style.border = theme::focus_border(&colors);
            }
            style
        });
    match on_press {
        Some(message) => mouse_area(framed).on_press(message).into(),
        None => framed.into(),
    }
}

/// One file or folder: tick, name, reason, date, size and a bar against the biggest row.
pub fn file_row<'a, M: Clone + 'a>(item: FileRow<M>, palette: &Palette) -> Element<'a, M> {
    let on_cursor = item.cursor;
    let (ink, dim_ink) = if on_cursor {
        (palette.text, palette.text)
    } else if item.dimmed {
        (palette.dim_text, palette.dim_text)
    } else {
        (palette.text, palette.dim_text)
    };
    let tint = if item.dimmed {
        palette.border_inactive
    } else {
        item.color
    };
    let FileRow {
        check,
        name,
        reason,
        date,
        size_text,
        fraction,
        on_toggle,
        ..
    } = item;
    let colors = *palette;
    let cells = responsive(move |size| {
        let columns = Columns::for_width(size.width);
        let tick: Element<'a, M> = match check {
            Some(state) => kit::checkbox(state, on_toggle.clone(), &colors),
            None => Space::new().into(),
        };
        let mut line = row![
            cell(tick, FileColumns::TICK),
            container(ellipsis_line(
                name.clone(),
                font_size::BODY,
                crate::APP_FONT,
                ink,
                CutAt::Middle
            ))
            .width(Length::FillPortion(FileColumns::NAME_PORTION))
            .clip(true),
        ];
        if columns.reason {
            line = line.push(
                container(ellipsis_line(
                    reason.clone(),
                    font_size::SMALL,
                    crate::APP_FONT,
                    dim_ink,
                    CutAt::End,
                ))
                .width(Length::FillPortion(FileColumns::REASON_PORTION))
                .clip(true),
            );
        }
        line = line
            .push(cell(
                one_line(date.clone(), font_size::SMALL, dim_ink),
                columns.date,
            ))
            .push(
                container(one_line(size_text.clone(), font_size::BODY, ink))
                    .width(FileColumns::SIZE)
                    .align_x(alignment::Horizontal::Right),
            );
        if columns.bar > 0.0 {
            line = line.push(
                container(bar(fraction, tint, columns.bar, &colors)).width(columns.bar_cell()),
            );
        }
        container(
            line.spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    row_frame(
        cells.into(),
        on_cursor,
        item.focused,
        item.on_press,
        palette,
    )
}

/// The row that ends a long group: "5 more", their size, and a click opens them.
pub fn more_row<'a, M: Clone + 'a>(
    text_line: String,
    size_text: String,
    cursor: bool,
    focused: bool,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = if cursor {
        palette.text
    } else {
        palette.dim_text
    };
    let cells = responsive(move |size| {
        let columns = Columns::for_width(size.width);
        let mut line = row![
            cell(Space::new(), FileColumns::TICK),
            container(ellipsis_line(
                text_line.clone(),
                font_size::SMALL,
                crate::APP_FONT,
                ink,
                CutAt::End
            ))
            .width(Length::Fill)
            .clip(true),
            container(one_line(size_text.clone(), font_size::SMALL, ink))
                .width(FileColumns::SIZE)
                .align_x(alignment::Horizontal::Right),
        ];
        if columns.bar > 0.0 {
            line = line.push(Space::new().width(columns.bar_cell()));
        }
        container(
            line.spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    row_frame(cells.into(), cursor, focused, Some(on_press), palette)
}

/// The head of a group in the narrow overview: title and the size of the group.
pub fn side_head<'a, M: 'a>(title: &str, size_text: String, palette: &Palette) -> Element<'a, M> {
    let colors = *palette;
    column![
        theme::horizontal_rule(palette.border_inactive),
        container(
            row![
                one_line("\u{25be}".to_owned(), font_size::SMALL, palette.dim_text),
                bold_line(title.to_uppercase(), font_size::SMALL, palette.text),
                Space::new().width(Length::Fill),
                bold_line(size_text, font_size::SMALL, palette.text),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        )
        .padding(iced::Padding {
            top: 0.0,
            right: spacing::PANE_INSET,
            bottom: 0.0,
            left: spacing::PAGE_INSET,
        })
        .width(Length::Fill)
        .height(size::SECTION_HEAD)
        .align_y(alignment::Vertical::Center)
        .style(move |_theme: &iced::Theme| container::Style {
            background: Some(colors.background.into()),
            ..container::Style::default()
        }),
    ]
    .into()
}

/// How the overview row relates to the pane that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideLook {
    Normal,
    /// The folder the pane shows.
    Current,
    /// Left alone by "delete all safe ones" or not offered: dim.
    Dim,
}

pub struct SideRow<M> {
    pub name: String,
    pub size_text: String,
    pub fraction: f32,
    pub color: Color,
    pub look: SideLook,
    /// The row of the overview keys, outlined while the overview has the keys.
    pub focused: bool,
    /// `None` for a row that cannot be opened here.
    pub on_press: Option<M>,
}

const SIDE_BAR: f32 = 36.0;

/// A row of the narrow overview: name, a small bar and the size.
pub fn side_row<'a, M: Clone + 'a>(item: SideRow<M>, palette: &Palette) -> Element<'a, M> {
    let current = item.look == SideLook::Current;
    let ink = match item.look {
        SideLook::Dim => palette.dim_text,
        SideLook::Current | SideLook::Normal => palette.text,
    };
    let tint = if item.look == SideLook::Dim {
        palette.border_inactive
    } else {
        item.color
    };
    let name = if current {
        ellipsis_line(
            item.name,
            font_size::BODY,
            APP_FONT_BOLD,
            palette.text,
            CutAt::End,
        )
    } else {
        ellipsis_line(item.name, font_size::BODY, crate::APP_FONT, ink, CutAt::End)
    };
    let size_ink = if current {
        palette.text
    } else {
        palette.dim_text
    };
    let cells = row![
        container(name).width(Length::Fill).clip(true),
        container(one_line(item.size_text, font_size::SMALL, size_ink))
            .width(FileColumns::SIZE - spacing::XL - spacing::M)
            .align_x(alignment::Horizontal::Right),
        bar(item.fraction, tint, SIDE_BAR, palette),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let colors = *palette;
    let focused = item.focused;
    let framed = container(cells)
        .padding(iced::Padding {
            top: 0.0,
            right: spacing::PANE_INSET,
            bottom: 0.0,
            left: spacing::PAGE_INSET,
        })
        .width(Length::Fill)
        .height(size::ROW_TALL)
        .align_y(alignment::Vertical::Center)
        .style(move |theme: &iced::Theme| {
            let mut style = git::marked_row(&colors, false, false)(theme);
            if current {
                // The open folder is the cursor of this list: grey like the file row, never
                // the cursor fill, so the pane that has no keys shows its selection quiet.
                style.background = Some(iced::Background::Color(colors.tagged_inactive));
                style.text_color = Some(colors.text);
            }
            if focused {
                style.border = theme::focus_border(&colors);
            }
            style
        });
    match item.on_press {
        Some(message) => mouse_area(framed).on_press(message).into(),
        None => framed.into(),
    }
}

impl<M> std::fmt::Debug for GroupHead<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupHead")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for FileRow<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileRow")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for SideRow<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SideRow")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod cursor_tests {
    use super::*;
    use crate::palette::ThemePreset;

    #[test]
    fn the_cursor_row_is_grey_with_a_focus_frame_not_filled_in_the_cursor_color() {
        let palette = ThemePreset::Cosmic.palette();
        let framed: Element<'_, u8> = row_frame(Space::new().into(), true, true, None, &palette);
        drop(framed);
        assert_ne!(palette.tagged_inactive, palette.cursor);
    }
}

#[cfg(test)]
mod column_tests {
    use super::*;

    const FILL: f32 = FileColumns::TICK
        + FileColumns::SIZE
        + FileColumns::DATE
        + (FileColumns::BAR + spacing::XL)
        + spacing::M * 5.0;

    fn name_width(width: f32, columns: Columns) -> f32 {
        let gaps =
            3.0 + f32::from(u8::from(columns.reason)) + f32::from(u8::from(columns.bar > 0.0));
        let fill = width
            - FileColumns::TICK
            - FileColumns::SIZE
            - columns.date
            - columns.bar_cell()
            - spacing::M * gaps;
        if columns.reason {
            fill * f32::from(FileColumns::NAME_PORTION)
                / f32::from(FileColumns::NAME_PORTION + FileColumns::REASON_PORTION)
        } else {
            fill
        }
    }

    fn same(left: f32, right: f32) -> bool {
        (left - right).abs() < 0.01
    }

    #[test]
    fn a_wide_list_keeps_every_column_as_it_was() {
        let columns = Columns::for_width(FILL + 600.0);
        assert!(same(columns.date, FileColumns::DATE));
        assert!(same(columns.bar, FileColumns::BAR));
        assert!(columns.reason);
    }

    #[test]
    fn a_narrow_list_gives_up_the_gap_then_the_bar_then_the_reason_and_the_name_keeps_its_room() {
        let mut last = Columns::for_width(2000.0);
        for width in (300..2000).rev().step_by(10) {
            let columns = Columns::for_width(width as f32);
            assert!(columns.date <= last.date && columns.bar <= last.bar);
            assert!(columns.date >= FileColumns::DATE_MIN);
            assert!(same(columns.bar, 0.0) || columns.bar >= FileColumns::BAR_MIN);
            if columns.date > FileColumns::DATE_MIN {
                assert!(same(columns.bar, FileColumns::BAR) && columns.reason);
            }
            if columns.bar > 0.0 {
                assert!(columns.reason);
            }
            if width >= 400 {
                assert!(name_width(width as f32, columns) >= FileColumns::NAME_MIN - 1.0);
            }
            last = columns;
        }
        assert!(!last.reason && same(last.bar, 0.0));
    }
}
