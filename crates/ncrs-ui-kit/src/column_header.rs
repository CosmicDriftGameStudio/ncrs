//! The column titles above the rows of a file list, and the layout of columns
//! the rows and the titles share.
use iced::mouse::Interaction;
use iced::widget::{
    button, column, container, mouse_area, opaque, pin, stack, text, Column as MenuColumn, Row,
    Space,
};
use iced::{alignment, Background, Element, Length, Point, Theme};
use ncrs_core::{Column, DateFormat, SizeFormat, SortKey};
use ncrs_i18n::{Language, Msg};

use crate::column_grip::{column_grip, grip_hint, GripEvents};
use crate::git_mark::{git_column_title, GIT_COLUMN_WIDTH};
use crate::layout::{
    standard_column_width, COLUMN_DROP_LINE_WIDTH, COLUMN_GRIP_WIDTH, COLUMN_HEADER_HEIGHT,
    HERMES_CELL_GAP, HERMES_COLUMN_WIDTH, ICON_COLUMN_WIDTH, MENU_ITEM_HEIGHT, MENU_PADDING,
    MENU_SEPARATOR_HEIGHT, MENU_WIDTH, TAG_COLUMN_WIDTH,
};
use crate::palette::Palette;
use crate::popup_menu::{popup_layer, RightPress};
use crate::splitter::PaneSide;
use crate::theme::git::SplitterLook;
use crate::theme::size::COLUMN_MIN;
use crate::theme::{self, font_size, spacing};

/// How far the line of a column edge stays from the titles beside it.
const GRIP_CLEARANCE: f32 = spacing::XS;

/// A cell of the titles as the layer of grips over them sees it. `align` is
/// where the title sits; `None` for the drop line, which no grip may use.
struct TitleSlot {
    length: Length,
    align: Option<alignment::Horizontal>,
    at_left: Option<GripPlace>,
    at_right: Option<GripPlace>,
}

impl TitleSlot {
    const fn new(length: Length, align: Option<alignment::Horizontal>) -> Self {
        Self {
            length,
            align,
            at_left: None,
            at_right: None,
        }
    }
}

#[derive(Clone, Copy)]
struct GripPlace {
    column: Column,
    width: f32,
    line_at: alignment::Horizontal,
}

/// Puts the grip of each `(column, own slot, side)` at an edge of a slot. The
/// line keeps clear of the titles beside the edge: inside the left column's
/// right end, or inside a right-aligned column's left end; only where a
/// right-aligned title meets a left-aligned one it lies on the edge.
fn place_grips(slots: &mut [TitleSlot], grips: &[(Column, usize, PaneSide)]) {
    let clear_of_text = 2.0 * GRIP_CLEARANCE;
    for &(column, own, side) in grips {
        let usable = |wanted: Option<usize>| {
            let index = wanted?;
            let align = slots.get(index)?.align?;
            Some((index, align))
        };
        let (before, after) = match side {
            PaneSide::End => (usable(own.checked_sub(1)), usable(Some(own))),
            PaneSide::Start => (usable(Some(own)), usable(Some(own + 1))),
        };
        let grip_at = |line_at, width| GripPlace {
            column,
            width,
            line_at,
        };
        let centered = grip_at(alignment::Horizontal::Center, clear_of_text);
        let on_edge = grip_at(alignment::Horizontal::Left, COLUMN_GRIP_WIDTH);
        let (target, at_right, chosen) = match (before, after) {
            (_, Some((index, alignment::Horizontal::Right))) => (index, false, centered),
            (Some((index, align)), _) if align != alignment::Horizontal::Right => {
                (index, true, centered)
            }
            (_, Some((index, _))) => (index, false, on_edge),
            _ if side == PaneSide::End => (own, false, on_edge),
            _ => (
                own,
                true,
                grip_at(alignment::Horizontal::Right, COLUMN_GRIP_WIDTH),
            ),
        };
        if let Some(slot) = slots.get_mut(target) {
            if at_right {
                slot.at_right = Some(chosen);
            } else {
                slot.at_left = Some(chosen);
            }
        }
    }
}

/// Room for the check mark in front of a menu entry.
const MENU_CHECK_WIDTH: f32 = 18.0;

/// Which columns a list shows, how wide they are and how their values are
/// written. The rows and the titles are built from the same one, so they stay
/// in line.
#[derive(Debug, Clone, Copy)]
pub struct ColumnLayout<'a> {
    /// In display order. Columns this system cannot show are skipped.
    pub columns: &'a [Column],
    /// Pixels; a column without an entry has its standard width.
    pub widths: &'a [(Column, u16)],
    /// The column being dragged and its width now, before it is saved.
    pub dragged: Option<(Column, f32)>,
    pub date_format: DateFormat,
    pub size_format: SizeFormat,
    pub lang: Language,
    /// The panel is in a repository: a narrow Git column follows the name.
    pub git: bool,
}

impl ColumnLayout<'static> {
    /// Symbol, name, size and date in the formats the lists had before they
    /// were settings.
    pub const fn standard(lang: Language) -> Self {
        Self {
            columns: &Column::DEFAULT,
            widths: &[],
            dragged: None,
            date_format: DateFormat::Iso,
            size_format: SizeFormat::Readable,
            lang,
            git: false,
        }
    }
}

impl<'a> ColumnLayout<'a> {
    pub fn shown(self) -> impl Iterator<Item = Column> + 'a {
        self.columns
            .iter()
            .copied()
            .filter(|column| column.on_this_system())
    }

    pub fn width_of(&self, column: Column) -> f32 {
        if column == Column::Icon {
            return ICON_COLUMN_WIDTH;
        }
        if let Some((_, width)) = self.dragged.filter(|(dragged, _)| *dragged == column) {
            return width;
        }
        self.widths
            .iter()
            .find(|(wide, _)| *wide == column)
            .map_or_else(
                || standard_column_width(column),
                |(_, width)| f32::from(*width),
            )
            .max(COLUMN_MIN)
    }

    /// How wide `column` may get in a panel `panel_width` wide: what the
    /// other columns leave, the name keeping its minimum.
    pub fn max_width_of(self, column: Column, panel_width: f32, with_hermes: bool) -> f32 {
        let hermes = if with_hermes {
            HERMES_COLUMN_WIDTH
        } else {
            0.0
        };
        let others = self.fixed_width()
            - if column == Column::Name {
                0.0
            } else {
                self.width_of(column)
            };
        (panel_width
            - 2.0 * spacing::CELL_PADDING_X
            - TAG_COLUMN_WIDTH
            - others
            - hermes
            - COLUMN_MIN)
            .max(COLUMN_MIN)
    }

    /// On which side of the name `column` lies decides which edge of it is
    /// the grip: the name takes what the others leave, so the edge towards
    /// the name is the one that follows the pointer.
    pub fn resize_side_of(self, column: Column) -> PaneSide {
        let name_index = self.shown().position(|shown| shown == Column::Name);
        let column_index = self.shown().position(|shown| shown == column);
        match (column_index, name_index) {
            (Some(after), Some(before)) if after > before => PaneSide::End,
            _ => PaneSide::Start,
        }
    }

    /// What the columns besides the name take.
    pub fn fixed_width(self) -> f32 {
        let git = if self.git { GIT_COLUMN_WIDTH } else { 0.0 };
        git + self
            .shown()
            .filter(|column| *column != Column::Name)
            .map(|column| self.width_of(column))
            .sum::<f32>()
    }

    /// The titles and the rows both follow the column `drag` resizes.
    pub const fn with_drag(mut self, drag: Option<HeaderDrag>) -> Self {
        if let Some(HeaderDrag::Resize { column, width, .. }) = drag {
            self.dragged = Some((column, width));
        }
        self
    }

    pub const fn with_git(mut self, git: bool) -> Self {
        self.git = git;
        self
    }
}

/// Where a value sits in its column: numbers and dates at the right.
pub const fn column_alignment(column: Column) -> alignment::Horizontal {
    match column {
        Column::Size | Column::Modified | Column::Created | Column::Accessed => {
            alignment::Horizontal::Right
        }
        _ => alignment::Horizontal::Left,
    }
}

/// The title of a column; the symbol column shows none in the header, the
/// menu names it.
pub const fn column_message(column: Column) -> Msg {
    match column {
        Column::Icon => Msg::ColumnIcon,
        Column::Name => Msg::ColumnName,
        Column::Size => Msg::ColumnSize,
        Column::Modified => Msg::ColumnModified,
        Column::Created => Msg::ColumnCreated,
        Column::Type => Msg::ColumnType,
        Column::Extension => Msg::ColumnExtension,
        Column::Permissions => Msg::ColumnPermissions,
        Column::Owner => Msg::ColumnOwner,
        Column::Group => Msg::ColumnGroup,
        Column::Accessed => Msg::ColumnAccessed,
        Column::LinkTarget => Msg::ColumnLinkTarget,
    }
}

/// The cell after the shown columns, which is as wide as the Hermes column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrailingColumn {
    #[default]
    None,
    Hermes,
    Compare,
}

impl TrailingColumn {
    const fn title(self) -> Option<Msg> {
        match self {
            Self::None => None,
            Self::Hermes => Some(Msg::ColumnHermes),
            Self::Compare => Some(Msg::ColumnCompare),
        }
    }
}

/// Where a column lies in a list `panel_width` wide, counted from the left
/// edge of the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnSpan {
    pub column: Column,
    pub left: f32,
    pub width: f32,
}

/// The spans of the shown columns. The name takes what the others leave.
pub fn column_spans(
    layout: ColumnLayout<'_>,
    panel_width: f32,
    with_hermes: bool,
) -> Vec<ColumnSpan> {
    let hermes = if with_hermes {
        HERMES_COLUMN_WIDTH
    } else {
        0.0
    };
    let name_width = (panel_width
        - 2.0 * spacing::CELL_PADDING_X
        - TAG_COLUMN_WIDTH
        - layout.fixed_width()
        - hermes)
        .max(COLUMN_MIN);
    let mut left = spacing::CELL_PADDING_X + TAG_COLUMN_WIDTH;
    layout
        .shown()
        .map(|column| {
            let width = if column == Column::Name {
                name_width
            } else {
                layout.width_of(column)
            };
            let span = ColumnSpan {
                column,
                left,
                width,
            };
            left += width;
            if column == Column::Name && layout.git {
                left += GIT_COLUMN_WIDTH;
            }
            span
        })
        .collect()
}

/// A title being dragged, as the header draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeaderDrag {
    /// The title follows the pointer; the line shows where it would land,
    /// before the shown column with index `drop_before`.
    Reorder {
        column: Column,
        /// Left edge of the title, counted from the left edge of the panel.
        ghost_x: f32,
        drop_before: usize,
    },
    /// The right edge of the column follows the pointer.
    Resize {
        column: Column,
        width: f32,
        /// The pointer counted from the left edge of the panel, once it moved.
        pointer_x: Option<f32>,
    },
}

/// What the titles send. A title is pressed rather than clicked, because
/// press, drag and release all mean something on it.
pub struct HeaderEvents<'a, M> {
    pub on_press: Box<dyn Fn(Column) -> M + 'a>,
    pub on_resize: Box<dyn Fn(Column) -> M + 'a>,
    /// A double click on the edge of a column.
    pub on_reset: Box<dyn Fn(Column) -> M + 'a>,
    /// The pointer came to the edge of a column (`Some`) or left it.
    pub on_grip_hover: Box<dyn Fn(Option<Column>) -> M + 'a>,
    /// The column whose edge the pointer is on.
    pub hovered: Option<Column>,
    /// A right click anywhere on the header.
    pub on_context: M,
}

impl<M> std::fmt::Debug for HeaderEvents<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeaderEvents").finish_non_exhaustive()
    }
}

/// The column titles. With `events` they can be pressed, dragged to another
/// place and resized at their right edge; the sorted one carries an arrow for
/// the direction. Without, they are plain text.
pub fn column_header<'a, M: Clone + 'a>(
    palette: &Palette,
    layout: ColumnLayout<'a>,
    sort: Option<SortKey>,
    trailing: TrailingColumn,
    drag: Option<HeaderDrag>,
    events: Option<HeaderEvents<'a, M>>,
) -> Element<'a, M> {
    let lang = layout.lang;
    let title_of = |column: Column| {
        let arrow = match sort.filter(|key| column.sort_column() == Some(key.column)) {
            None => "",
            Some(key) if key.descending => " ▼",
            Some(_) => " ▲",
        };
        format!("{}{arrow}", lang.text(column_message(column)))
    };
    let shown: Vec<Column> = layout.shown().collect();

    let mut cells: Vec<Element<'a, M>> = Vec::with_capacity(shown.len() + 1);
    let mut slots: Vec<TitleSlot> = Vec::with_capacity(shown.len() + 2);
    let mut grips: Vec<(Column, usize, PaneSide)> = Vec::new();
    let git_title = || -> Element<'a, M> {
        container(git_column_title(palette))
            .width(GIT_COLUMN_WIDTH)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center)
            .into()
    };
    let git_slot = || {
        TitleSlot::new(
            Length::Fixed(GIT_COLUMN_WIDTH),
            Some(alignment::Horizontal::Center),
        )
    };
    let drop_slot = || TitleSlot::new(Length::Fixed(COLUMN_DROP_LINE_WIDTH), None);
    for (index, column) in shown.iter().copied().enumerate() {
        if layout.git && index > 0 && shown.get(index - 1) == Some(&Column::Name) {
            cells.push(git_title());
            slots.push(git_slot());
        }
        if matches!(drag, Some(HeaderDrag::Reorder { drop_before, .. }) if drop_before == index) {
            cells.push(drop_line(palette));
            slots.push(drop_slot());
        }
        let title = if column == Column::Icon {
            String::new()
        } else {
            title_of(column)
        };
        let dimmed =
            matches!(drag, Some(HeaderDrag::Reorder { column: dragged, .. }) if dragged == column);
        let sorted = sort.is_some_and(|key| column.sort_column() == Some(key.column));
        let length = if column == Column::Name {
            Length::Fill
        } else {
            Length::Fixed(layout.width_of(column))
        };
        slots.push(TitleSlot::new(length, Some(column_alignment(column))));
        let label = text(title)
            .size(font_size::SMALL)
            .color(if dimmed {
                palette.menu_disabled
            } else if sorted {
                palette.text
            } else {
                palette.dim_text
            })
            .font(if sorted {
                crate::APP_FONT_BOLD
            } else {
                crate::APP_FONT
            })
            .wrapping(text::Wrapping::None)
            .width(Length::Fill)
            .align_x(column_alignment(column));
        let cell = container(label)
            .width(length)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center)
            .clip(true);
        let Some(handlers) = events.as_ref().filter(|_| column != Column::Icon) else {
            cells.push(cell.into());
            continue;
        };
        let pressable = mouse_area(cell)
            .on_press((handlers.on_press)(column))
            .interaction(Interaction::Pointer);
        if column == Column::Name {
            cells.push(pressable.into());
            continue;
        }
        grips.push((column, slots.len() - 1, layout.resize_side_of(column)));
        cells.push(pressable.into());
    }
    if layout.git && shown.last() == Some(&Column::Name) {
        cells.push(git_title());
        slots.push(git_slot());
    }
    if matches!(drag, Some(HeaderDrag::Reorder { drop_before, .. }) if drop_before >= shown.len()) {
        cells.push(drop_line(palette));
        slots.push(drop_slot());
    }
    if trailing.title().is_some() {
        slots.push(TitleSlot::new(
            Length::Fixed(HERMES_COLUMN_WIDTH),
            Some(alignment::Horizontal::Left),
        ));
    }

    let titles = Row::new()
        .push(Space::new().width(TAG_COLUMN_WIDTH))
        .extend(cells)
        .extend(trailing.title().map(|title| {
            container(
                text(lang.text(title))
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(text::Wrapping::None),
            )
            .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP))
            .width(HERMES_COLUMN_WIDTH)
            .into()
        }))
        .align_y(alignment::Vertical::Center);
    let titles_row: Element<'a, M> = container(titles)
        .padding([0.0, spacing::CELL_PADDING_X])
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .into();
    let titles_bar: Element<'a, M> = match events.as_ref() {
        Some(handlers) => {
            place_grips(&mut slots, &grips);
            let strip = |wanted: Option<GripPlace>| -> Element<'a, M> {
                let Some(place) = wanted else {
                    return Space::new().width(0.0).into();
                };
                let column = place.column;
                let look = match drag {
                    Some(HeaderDrag::Resize {
                        column: dragged, ..
                    }) if dragged == column => SplitterLook::Dragged,
                    _ if handlers.hovered == Some(column) => SplitterLook::Hovered,
                    _ => SplitterLook::Idle,
                };
                column_grip(
                    look,
                    place.width,
                    place.line_at,
                    GripEvents {
                        on_press: (handlers.on_resize)(column),
                        on_reset: (handlers.on_reset)(column),
                        on_enter: (handlers.on_grip_hover)(Some(column)),
                        on_exit: (handlers.on_grip_hover)(None),
                        hint: grip_hint(lang, lang.text(column_message(column))),
                    },
                    palette,
                )
            };
            let layer = Row::new()
                .push(Space::new().width(TAG_COLUMN_WIDTH))
                .extend(slots.iter().map(|slot| {
                    container(
                        Row::new()
                            .push(strip(slot.at_left))
                            .push(Space::new().width(Length::Fill))
                            .push(strip(slot.at_right))
                            .height(Length::Fill),
                    )
                    .width(slot.length)
                    .height(Length::Fill)
                    .clip(true)
                    .into()
                }));
            stack![
                titles_row,
                container(layer)
                    .padding([0.0, spacing::CELL_PADDING_X])
                    .width(Length::Fill)
                    .height(Length::Fill)
            ]
            .into()
        }
        None => titles_row,
    };

    let bar = match drag {
        Some(HeaderDrag::Reorder {
            column, ghost_x, ..
        }) => {
            let ghost = container(
                text(lang.text(column_message(column)))
                    .size(font_size::SMALL)
                    .color(palette.border)
                    .wrapping(text::Wrapping::None),
            )
            .padding([1.0, spacing::XS])
            .style(theme::outlined_in(palette.border));
            stack![
                titles_bar,
                pin(ghost)
                    .x(ghost_x)
                    .y(spacing::XS)
                    .width(Length::Fill)
                    .height(Length::Fill)
            ]
            .into()
        }
        _ => titles_bar,
    };

    let header = column![bar, theme::horizontal_rule(palette.border_inactive)]
        .height(COLUMN_HEADER_HEIGHT)
        .width(Length::Fill);
    match events {
        Some(handlers) => mouse_area(header)
            .on_right_press(handlers.on_context)
            .into(),
        None => header.into(),
    }
}

fn drop_line<'a, M: 'a>(palette: &Palette) -> Element<'a, M> {
    container(Space::new())
        .width(COLUMN_DROP_LINE_WIDTH)
        .height(Length::Fill)
        .style(theme::line(palette.border))
        .into()
}

/// One line of the menu over the header.
#[derive(Debug, Clone)]
pub enum ColumnMenuItem<M> {
    Entry {
        label: String,
        checked: bool,
        /// Small text at the right, such as "always".
        note: Option<String>,
        /// `None` draws the entry as disabled.
        on_press: Option<M>,
        /// The keyboard highlight, drawn like a hover.
        is_selected: bool,
    },
    Separator,
}

/// The height of a column menu with `entries` entries and `separators`
/// separators, for keeping it inside the window.
pub fn column_menu_height(entries: usize, separators: usize) -> f32 {
    entries as f32 * MENU_ITEM_HEIGHT
        + separators as f32 * MENU_SEPARATOR_HEIGHT
        + 2.0 * MENU_PADDING
}

/// The menu a right click on the header opens, laid over the window at
/// `origin`. A click beside it sends `on_close`.
pub fn column_menu<'a, M: Clone + 'a>(
    items: Vec<ColumnMenuItem<M>>,
    origin: Point,
    on_close: M,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let lines = items.into_iter().map(|item| -> Element<'a, M> {
        match item {
            ColumnMenuItem::Separator => container(
                container(Space::new())
                    .width(Length::Fill)
                    .height(spacing::BORDER_WIDTH)
                    .style(theme::menu_separator(palette)),
            )
            .padding([
                (MENU_SEPARATOR_HEIGHT - spacing::BORDER_WIDTH) / 2.0,
                spacing::CELL_PADDING_X,
            ])
            .height(MENU_SEPARATOR_HEIGHT)
            .into(),
            ColumnMenuItem::Entry {
                label,
                checked,
                note,
                on_press,
                is_selected,
            } => {
                let enabled = on_press.is_some();
                let content = Row::new()
                    .push(
                        text(if checked { "✓" } else { "" })
                            .size(font_size::ROW)
                            .width(MENU_CHECK_WIDTH)
                            .wrapping(text::Wrapping::None),
                    )
                    .push(
                        text(label)
                            .size(font_size::ROW)
                            .width(Length::Fill)
                            .wrapping(text::Wrapping::None),
                    )
                    .push(
                        text(note.unwrap_or_default())
                            .size(font_size::STATUS)
                            .color(colors.menu_shortcut)
                            .wrapping(text::Wrapping::None),
                    )
                    .align_y(alignment::Vertical::Center);
                let line: Element<'a, M> = button(content)
                    .on_press_maybe(on_press)
                    .padding([0.0, spacing::CELL_PADDING_X])
                    .height(MENU_ITEM_HEIGHT)
                    .width(Length::Fill)
                    .style(move |_: &Theme, status| {
                        let hovered =
                            enabled && (is_selected || matches!(status, button::Status::Hovered));
                        button::Style {
                            background: hovered.then_some(Background::Color(colors.cursor)),
                            text_color: if !enabled {
                                colors.menu_disabled
                            } else if hovered {
                                colors.cursor_text
                            } else {
                                colors.text
                            },
                            ..button::Style::default()
                        }
                    })
                    .into();
                line
            }
        }
    });
    let body = container(MenuColumn::with_children(lines))
        .padding(MENU_PADDING)
        .width(MENU_WIDTH)
        .style(theme::menu(palette));
    popup_layer(
        pin(opaque(body))
            .x(origin.x)
            .y(origin.y)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        Some(on_close),
        RightPress::Dismiss,
    )
}

/// The column titles of a list that cannot be sorted or changed.
pub fn plain_column_header<'a, M: Clone + 'a>(
    palette: &Palette,
    layout: ColumnLayout<'a>,
) -> Element<'a, M> {
    column_header(palette, layout, None, TrailingColumn::None, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREE: [Column; 3] = [Column::Icon, Column::Name, Column::Size];

    fn layout<'a>(columns: &'a [Column], widths: &'a [(Column, u16)]) -> ColumnLayout<'a> {
        ColumnLayout {
            columns,
            widths,
            ..ColumnLayout::standard(Language::English)
        }
    }

    #[test]
    fn a_column_grows_until_the_name_keeps_its_minimum_and_follows_the_name_side() {
        let columns = [Column::Size, Column::Name, Column::Modified];
        let shown = layout(&columns, &[]);
        let room = 2.0 * spacing::CELL_PADDING_X + TAG_COLUMN_WIDTH;
        let panel = 800.0;
        let others = standard_column_width(Column::Size);
        assert_eq!(
            shown.max_width_of(Column::Modified, panel, false),
            panel - room - others - COLUMN_MIN
        );
        assert_eq!(shown.resize_side_of(Column::Size), PaneSide::Start);
        assert_eq!(shown.resize_side_of(Column::Modified), PaneSide::End);
        assert_eq!(
            shown.max_width_of(Column::Modified, 10.0, false),
            COLUMN_MIN
        );
    }

    #[test]
    fn a_dragged_width_replaces_the_standard_and_has_a_minimum_only() {
        let widths = [
            (Column::Size, 120),
            (Column::Modified, 5),
            (Column::Type, 9000),
        ];
        let shown = layout(&THREE, &widths);
        assert_eq!(shown.width_of(Column::Size), 120.0);
        assert_eq!(shown.width_of(Column::Modified), COLUMN_MIN);
        assert_eq!(shown.width_of(Column::Type), 9000.0);
        assert_eq!(
            shown.width_of(Column::Owner),
            standard_column_width(Column::Owner)
        );
        assert_eq!(shown.width_of(Column::Icon), ICON_COLUMN_WIDTH);
    }

    #[test]
    fn the_dragged_column_has_its_width_in_the_titles_and_the_rows() {
        let drag = HeaderDrag::Resize {
            column: Column::Size,
            width: 260.0,
            pointer_x: None,
        };
        let widths = [(Column::Size, 120)];
        let dragged = layout(&THREE, &widths).with_drag(Some(drag));
        assert_eq!(dragged.width_of(Column::Size), 260.0);
        assert_eq!(
            dragged.width_of(Column::Type),
            standard_column_width(Column::Type)
        );
        assert_eq!(
            layout(&THREE, &widths)
                .with_drag(None)
                .width_of(Column::Size),
            120.0
        );
    }

    #[test]
    fn the_name_takes_what_the_other_columns_leave() {
        let widths = [(Column::Size, 100)];
        let spans = column_spans(layout(&THREE, &widths), 600.0, false);
        let name = spans
            .iter()
            .find(|span| span.column == Column::Name)
            .unwrap();
        let used: f32 = spans.iter().map(|span| span.width).sum();
        assert_eq!(
            used + TAG_COLUMN_WIDTH + 2.0 * spacing::CELL_PADDING_X,
            600.0
        );
        assert_eq!(
            name.left,
            spacing::CELL_PADDING_X + TAG_COLUMN_WIDTH + ICON_COLUMN_WIDTH
        );
        let with_hermes = column_spans(layout(&THREE, &widths), 600.0, true);
        let narrower = with_hermes
            .iter()
            .find(|span| span.column == Column::Name)
            .unwrap();
        assert_eq!(narrower.width, name.width - HERMES_COLUMN_WIDTH);
    }

    #[test]
    fn the_columns_follow_each_other_in_the_order_of_the_layout() {
        let columns = [Column::Name, Column::Size, Column::Icon];
        let spans = column_spans(layout(&columns, &[]), 800.0, false);
        let order: Vec<Column> = spans.iter().map(|span| span.column).collect();
        assert_eq!(order, columns);
        for (first, second) in spans.iter().zip(spans.iter().skip(1)) {
            assert_eq!(first.left + first.width, second.left);
        }
    }

    #[test]
    fn a_column_this_system_cannot_show_is_left_out() {
        let columns = [Column::Name, Column::Owner];
        let shown: Vec<Column> = layout(&columns, &[]).shown().collect();
        assert_eq!(shown.contains(&Column::Owner), cfg!(unix));
    }
}
