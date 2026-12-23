//! A row of a list by size: tick, a bar against the biggest row, name and
//! folder, the reason, the size. Used by the Platz tab for every group.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, rich_text, row, span, text, Space};
use iced::{alignment, Color, Element, Length};

use crate::format::{ellipsize_end, ellipsize_middle};
use crate::git_rows::{ref_chip, RefChipKind};
use crate::git_state::RunOutcome;
use crate::kit::{self, icon, Check};
use crate::layout::SIZE_COLUMN_WIDTH;
use crate::page_text::{ellipsis_line, CutAt};
use crate::palette::Palette;
use crate::theme::git;
use crate::theme::{self, font_size, size, spacing};
use crate::APP_FONT_BOLD;

/// What fits under the name before the folder is cut in the middle.
const PATH_CHARS: usize = 60;

/// How many characters of a check that stays on one line show; the rest is an ellipsis.
const CHECK_LINE_CHARS: usize = 32;
/// The shares of the name with its path and of the reason in a slim row.
const SLIM_NAME_PORTION: u16 = 3;
const SLIM_REASON_PORTION: u16 = 2;
const TICK_CELL: f32 = 28.0;
const BAR_PORTIONS: u16 = 1000;
const BAR_HEIGHT: f32 = 8.0;
/// How many stripes a full bar of the gone look has.
const HATCH_STRIPES: u16 = 12;

pub struct SizeRow<M> {
    /// `None` for a row that cannot be ticked.
    pub check: Option<Check>,
    pub name: String,
    pub path: String,
    pub size_text: String,
    /// How big the row is against the biggest of the list, `0.0` to `1.0`.
    pub fraction: f32,
    pub color: Color,
    pub reason: String,
    /// What became of the row in a run; takes the place of the reason.
    pub outcome: Option<(RunOutcome, String)>,
    pub cursor: bool,
    pub on_press: Option<M>,
    pub on_toggle: Option<M>,
}

impl<M> std::fmt::Debug for SizeRow<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SizeRow")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

fn filled_portions(fraction: f32) -> u16 {
    if fraction <= 0.0 {
        return 0;
    }
    let portions = (fraction.clamp(0.0, 1.0) * f32::from(BAR_PORTIONS)).round() as u16;
    portions.max(BAR_PORTIONS.div_euclid(60))
}

/// The bar of a row against the biggest of the list.
pub fn size_bar<'a, M: 'a>(fraction: f32, color: Color) -> Element<'a, M> {
    bar_of(fraction, color, false)
}

/// A bar for what is gone: the filled part is cut into stripes.
pub fn size_bar_hatched<'a, M: 'a>(fraction: f32, color: Color) -> Element<'a, M> {
    bar_of(fraction, color, true)
}

fn bar_of<'a, M: 'a>(fraction: f32, color: Color, hatched: bool) -> Element<'a, M> {
    let filled = filled_portions(fraction);
    let part = |portion: u16, tint: Color| {
        container("")
            .width(Length::FillPortion(portion))
            .height(BAR_HEIGHT)
            .style(theme::line(tint))
    };
    let mut bar = row![];
    if filled > 0 {
        if hatched {
            let stripe = filled.div_euclid(2 * HATCH_STRIPES).max(1);
            let mut left = filled;
            while left > 0 {
                let width = stripe.min(left);
                bar = bar.push(part(width, color));
                left -= width;
                if left > 0 {
                    let gap = stripe.min(left);
                    bar = bar.push(part(gap, color.scale_alpha(0.25)));
                    left -= gap;
                }
            }
        } else {
            bar = bar.push(part(filled, color));
        }
    }
    if filled < BAR_PORTIONS {
        bar = bar.push(Space::new().width(Length::FillPortion(BAR_PORTIONS - filled)));
    }
    container(bar).width(size::SIZE_BAR_WIDTH).into()
}

fn wrapped_line<'a, M: 'a>(content: String, font: f32, ink: Color) -> Element<'a, M> {
    text(content)
        .size(font)
        .color(ink)
        .wrapping(Wrapping::Word)
        .into()
}

fn line<'a, M: 'a>(content: String, font: f32, ink: Color) -> Element<'a, M> {
    text(content)
        .size(font)
        .color(ink)
        .wrapping(Wrapping::None)
        .into()
}

/// How the check of a row reads: done and fine, something the user decides, or a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckTone {
    Ok,
    Decide,
    Blocked,
}

impl CheckTone {
    fn ink(self, palette: &Palette) -> Color {
        match self {
            Self::Ok => palette.success,
            Self::Decide => theme::space::decide(),
            Self::Blocked => palette.dim_text,
        }
    }
}

/// What a row can have beyond [`SizeRow`]: the check column, a branch chip, the look of
/// what is gone, and a button at the end.
pub struct SizeRowExt<M> {
    /// The row has its own check cell, empty without `check`.
    pub check_column: bool,
    pub check: Option<(CheckTone, String)>,
    /// A ref chip after the name, like the branch of a worktree.
    pub chip: Option<String>,
    /// The thing is gone: dim name, striped bar.
    pub gone: bool,
    /// A button in a cell at the end of the row.
    pub action: Option<(String, M)>,
    /// The row has the cell for the button, empty without `action`.
    pub action_column: bool,
    /// The folder stands after the name on the same line.
    pub inline_path: bool,
    /// A dim second line under the name; the row is then two lines high.
    pub note: Option<String>,
    /// The layout of a result: mark, name, folder, bar with size, then what became of the row.
    pub result_layout: bool,
    /// Nothing can be chosen on the row: the box is drawn dim, as the row is skipped.
    pub unavailable: bool,
    /// One line: tick, name with its folder, the check only when `check` is set, the size. No
    /// bar, no reason, no check column; `note` is ignored.
    pub slim: bool,
    /// The row's content starts on the page edge, as the head and the text of the page do,
    /// not on the inset of a pane.
    pub page_edge: bool,
}

impl<M> Default for SizeRowExt<M> {
    fn default() -> Self {
        Self {
            check_column: false,
            check: None,
            chip: None,
            gone: false,
            action: None,
            action_column: false,
            inline_path: false,
            note: None,
            result_layout: false,
            unavailable: false,
            slim: false,
            page_edge: false,
        }
    }
}

/// The height of a row with the folder after the name and no second line.
pub const SIZE_ROW_COMPACT: f32 = 28.0;

/// How high a row is: compact when it has no second line to show.
pub fn size_row_height(inline_path: bool, has_note: bool) -> f32 {
    if inline_path && !has_note {
        SIZE_ROW_COMPACT
    } else {
        size::SIZE_ROW
    }
}

/// The size, in bold; struck through and dim when the thing is gone.
fn size_cell<'a, M: 'a>(words: String, ink: Color, gone: bool) -> Element<'a, M> {
    if gone {
        rich_text::<(), M, iced::Theme, iced::Renderer>([span(words)
            .color(ink)
            .strikethrough(true)])
        .size(font_size::BODY)
        .wrapping(Wrapping::None)
        .into()
    } else {
        text(words)
            .size(font_size::BODY)
            .font(APP_FONT_BOLD)
            .color(ink)
            .wrapping(Wrapping::None)
            .into()
    }
}

pub fn size_row<'a, M: Clone + 'a>(item: SizeRow<M>, palette: &Palette) -> Element<'a, M> {
    size_row_ext(item, SizeRowExt::default(), palette)
}

fn row_inks<M>(cursor: bool, ext: &SizeRowExt<M>, palette: &Palette) -> (Color, Color) {
    if cursor && !ext.result_layout {
        (palette.cursor_text, palette.cursor_text)
    } else if ext.gone {
        (palette.dim_text, palette.dim_text)
    } else {
        (palette.text, palette.dim_text)
    }
}

pub fn size_row_ext<'a, M: Clone + 'a>(
    item: SizeRow<M>,
    ext: SizeRowExt<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let (ink, dim_ink) = row_inks(item.cursor, &ext, palette);
    let has_tick = item.check.is_some();
    let tick: Element<'a, M> = match item.check {
        Some(_) if ext.unavailable => kit::checkbox_unavailable(palette),
        Some(state) => kit::checkbox(state, item.on_toggle, palette),
        None => Space::new().into(),
    };
    let name_line: Element<'a, M> = match ext.chip {
        Some(branch) => row![
            line(item.name, font_size::BODY, ink),
            ref_chip(branch, RefChipKind::Branch, palette)
        ]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into(),
        None if ext.inline_path && !ext.result_layout => line(item.name, font_size::BODY, ink),
        None => ellipsis_line(item.name, font_size::BODY, crate::APP_FONT, ink, CutAt::End),
    };
    let has_note = ext.note.is_some();
    let path_line = line(
        ellipsize_middle(&item.path, PATH_CHARS),
        font_size::SMALL,
        dim_ink,
    );
    let names: Element<'a, M> = if ext.result_layout {
        name_line
    } else if ext.inline_path {
        let inline_path = ellipsis_line(
            item.path.clone(),
            font_size::SMALL,
            crate::APP_FONT,
            dim_ink,
            CutAt::End,
        );
        let first = if item.path.is_empty() {
            row![name_line]
        } else {
            row![name_line, inline_path]
        }
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        match ext.note {
            Some(note) => column![
                first,
                ellipsis_line(note, font_size::SMALL, crate::APP_FONT, dim_ink, CutAt::End)
            ]
            .into(),
            None => first.into(),
        }
    } else {
        column![name_line, path_line].into()
    };
    if ext.slim {
        return slim_row(
            SlimCells {
                tick,
                names,
                reason: item.reason,
                dim_ink,
                size_text: item.size_text,
                ink,
                cursor: item.cursor,
                on_press: item.on_press,
                check: ext.check,
                gone: ext.gone,
                action: ext.action,
                action_column: ext.action_column,
                page_edge: ext.page_edge,
            },
            palette,
        );
    }
    let row_height = size_row_height(ext.inline_path || ext.result_layout, has_note);
    let mark_kind = item.outcome.as_ref().map(|(kind, _)| *kind);
    let reason: Element<'a, M> = match item.outcome {
        Some((outcome, words)) => {
            let outcome_ink = outcome.color(palette);
            row![
                outcome_glyph(outcome, ext.result_layout, outcome_ink),
                if ext.result_layout {
                    ellipsis_line(
                        words,
                        font_size::SMALL,
                        crate::APP_FONT,
                        outcome_ink,
                        CutAt::End,
                    )
                } else {
                    wrapped_line(words, font_size::SMALL, outcome_ink)
                }
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center)
            .into()
        }
        None if ext.result_layout => ellipsis_line(
            item.reason,
            font_size::SMALL,
            crate::APP_FONT,
            dim_ink,
            CutAt::End,
        ),
        None => wrapped_line(item.reason, font_size::SMALL, dim_ink),
    };
    // On the cursor fill the row's own colour would vanish into it.
    let bar_color = if item.cursor && !ext.result_layout {
        palette.cursor_text
    } else {
        item.color
    };
    let bar = if ext.gone {
        size_bar_hatched(item.fraction, bar_color)
    } else {
        size_bar(item.fraction, bar_color)
    };
    if ext.result_layout {
        let mark = result_mark(mark_kind, has_tick.then_some(tick), palette);
        let folder = ellipsis_line(
            item.path.clone(),
            font_size::SMALL,
            crate::APP_FONT,
            dim_ink,
            if item.path.starts_with(['~', '/']) {
                CutAt::Middle
            } else {
                CutAt::End
            },
        );
        let mut cells = row![
            container(mark).width(TICK_CELL),
            container(names)
                .width(Length::FillPortion(size::SIZE_RESULT_NAME_PORTION))
                .clip(true),
            container(folder)
                .width(Length::FillPortion(size::SIZE_RESULT_FOLDER_PORTION))
                .clip(true),
            row![
                bar,
                container(size_cell(item.size_text, ink, ext.gone))
                    .width(SIZE_COLUMN_WIDTH)
                    .align_x(alignment::Horizontal::Right),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
            container(reason)
                .width(Length::FillPortion(size::SIZE_RESULT_REASON_PORTION))
                .clip(true),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        if ext.action_column {
            let cell: Element<'a, M> = match ext.action {
                Some((label, message)) => {
                    kit::button(&label, Some(message), kit::Tone::Secondary, palette)
                }
                None => Space::new().into(),
            };
            cells = cells.push(
                container(cell)
                    .width(size::SIZE_ACTION_WIDTH)
                    .align_x(alignment::Horizontal::Right),
            );
        }
        return finish_row(
            cells,
            row_height,
            item.cursor,
            ext.result_layout,
            ext.page_edge,
            item.on_press,
            palette,
        );
    }
    let mut cells = row![
        container(tick).width(TICK_CELL),
        bar,
        container(names)
            .width(Length::FillPortion(size::SIZE_NAME_PORTION))
            .clip(true),
        container(reason)
            .width(Length::FillPortion(size::SIZE_REASON_PORTION))
            .clip(true),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if ext.check_column {
        let cell: Element<'a, M> = match ext.check {
            Some((tone, words)) => {
                let tint = if item.cursor {
                    palette.cursor_text
                } else {
                    tone.ink(palette)
                };
                match tone {
                    CheckTone::Ok => row![
                        line("\u{2713}".to_owned(), font_size::SMALL, tint),
                        line(
                            ellipsize_end(&words, CHECK_LINE_CHARS),
                            font_size::SMALL,
                            ink
                        )
                    ]
                    .spacing(spacing::XS)
                    .into(),
                    CheckTone::Decide => wrapped_line(words, font_size::SMALL, tint),
                    CheckTone::Blocked => line(
                        ellipsize_end(&words, CHECK_LINE_CHARS),
                        font_size::SMALL,
                        tint,
                    ),
                }
            }
            None => Space::new().into(),
        };
        cells = cells.push(
            container(cell)
                .width(Length::FillPortion(size::SIZE_CHECK_PORTION))
                .clip(true),
        );
    }
    cells = cells.push(
        container(size_cell(item.size_text, ink, ext.gone))
            .width(SIZE_COLUMN_WIDTH)
            .align_x(alignment::Horizontal::Right),
    );
    if ext.action_column {
        let cell: Element<'a, M> = match ext.action {
            Some((label, message)) => {
                kit::button(&label, Some(message), kit::Tone::Secondary, palette)
            }
            None => Space::new().into(),
        };
        cells = cells.push(
            container(cell)
                .width(size::SIZE_ACTION_WIDTH)
                .align_x(alignment::Horizontal::Right),
        );
    }
    finish_row(
        cells,
        row_height,
        item.cursor,
        ext.result_layout,
        ext.page_edge,
        item.on_press,
        palette,
    )
}

/// What [`slim_row`] takes from the row besides its [`SizeRowExt`].
struct SlimCells<'a, M> {
    tick: Element<'a, M>,
    names: Element<'a, M>,
    /// The plain-language line of the row, dim, between the names and the check.
    reason: String,
    dim_ink: Color,
    size_text: String,
    ink: Color,
    cursor: bool,
    on_press: Option<M>,
    check: Option<(CheckTone, String)>,
    gone: bool,
    action: Option<(String, M)>,
    action_column: bool,
    page_edge: bool,
}

fn slim_row<'a, M: Clone + 'a>(slim: SlimCells<'a, M>, palette: &Palette) -> Element<'a, M> {
    let check_cell: Element<'a, M> = match slim.check {
        Some((tone, words)) => {
            let tint = if slim.cursor {
                palette.cursor_text
            } else {
                tone.ink(palette)
            };
            line(
                ellipsize_end(&words, CHECK_LINE_CHARS),
                font_size::SMALL,
                tint,
            )
        }
        None => Space::new().into(),
    };
    let mut cells = row![
        container(slim.tick).width(TICK_CELL),
        container(slim.names)
            .width(Length::FillPortion(SLIM_NAME_PORTION))
            .clip(true),
        container(ellipsis_line(
            slim.reason,
            font_size::SMALL,
            crate::APP_FONT,
            slim.dim_ink,
            CutAt::End,
        ))
        .width(Length::FillPortion(SLIM_REASON_PORTION))
        .clip(true),
        check_cell,
        container(size_cell(slim.size_text, slim.ink, slim.gone))
            .width(SIZE_COLUMN_WIDTH)
            .align_x(alignment::Horizontal::Right),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if slim.action_column {
        cells = cells.push(action_cell(slim.action, palette));
    }
    finish_row(
        cells,
        SIZE_ROW_COMPACT,
        slim.cursor,
        false,
        slim.page_edge,
        slim.on_press,
        palette,
    )
}

fn action_cell<'a, M: Clone + 'a>(
    action: Option<(String, M)>,
    palette: &Palette,
) -> Element<'a, M> {
    let cell: Element<'a, M> = match action {
        Some((label, message)) => kit::button(&label, Some(message), kit::Tone::Secondary, palette),
        None => Space::new().into(),
    };
    container(cell)
        .width(size::SIZE_ACTION_WIDTH)
        .align_x(alignment::Horizontal::Right)
        .into()
}

/// `quiet`: the cursor row stays grey with the focus frame, as in the decide list, instead of the
/// cursor fill.
fn finish_row<'a, M: Clone + 'a>(
    cells: iced::widget::Row<'a, M>,
    row_height: f32,
    cursor: bool,
    quiet: bool,
    page_edge: bool,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let framed = container(cells)
        .padding([
            0.0,
            if page_edge {
                spacing::PAGE_INSET
            } else {
                spacing::XL
            },
        ])
        .width(Length::Fill)
        // Fixed: the list's scroll and menu maths count rows of exactly this height; two wrapped lines fit.
        .height(row_height)
        .clip(true)
        .align_y(alignment::Vertical::Center)
        .style(move |theme: &iced::Theme| {
            if cursor && quiet {
                let mut style = git::marked_row(&colors, false, false)(theme);
                style.background = Some(iced::Background::Color(colors.tagged_inactive));
                style.border = theme::focus_border(&colors);
                return style;
            }
            git::marked_row(&colors, cursor, false)(theme)
        });
    match on_press {
        Some(message) => mouse_area(framed).on_press(message).into(),
        None => framed.into(),
    }
}

/// The words over the columns of [`size_row_ext`], in the same widths.
#[derive(Debug, Clone)]
pub struct SizeRowHeader {
    pub bar: String,
    pub name: String,
    pub reason: String,
    pub check: Option<String>,
    pub size: String,
    pub action_column: bool,
}

pub fn size_row_header<'a, M: 'a>(header: SizeRowHeader, palette: &Palette) -> Element<'a, M> {
    let label = |words: String| -> Element<'a, M> {
        text(words.to_uppercase())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
            .into()
    };
    let mut cells = row![
        Space::new().width(TICK_CELL),
        container(label(header.bar)).width(size::SIZE_BAR_WIDTH),
        container(label(header.name)).width(Length::FillPortion(size::SIZE_NAME_PORTION)),
        container(label(header.reason)).width(Length::FillPortion(size::SIZE_REASON_PORTION)),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if let Some(check) = header.check {
        cells = cells
            .push(container(label(check)).width(Length::FillPortion(size::SIZE_CHECK_PORTION)));
    }
    cells = cells.push(
        container(label(header.size))
            .width(SIZE_COLUMN_WIDTH)
            .align_x(alignment::Horizontal::Right),
    );
    if header.action_column {
        cells = cells.push(Space::new().width(size::SIZE_ACTION_WIDTH));
    }
    column![
        container(cells)
            .padding([0.0, spacing::XL])
            .width(Length::Fill)
            .height(size::COLUMN_HEADER)
            .align_y(alignment::Vertical::Center),
        theme::horizontal_rule(palette.border_inactive),
    ]
    .into()
}

/// The words over the columns of a row in the result layout.
#[derive(Debug, Clone)]
pub struct ResultRowHeader {
    pub name: String,
    pub folder: String,
    pub size: String,
    pub result: String,
    pub action_column: bool,
}

pub fn result_row_header<'a, M: 'a>(header: ResultRowHeader, palette: &Palette) -> Element<'a, M> {
    let label = |words: String| -> Element<'a, M> {
        text(words.to_uppercase())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
            .into()
    };
    let mut cells = row![
        Space::new().width(TICK_CELL),
        container(label(header.name)).width(Length::FillPortion(size::SIZE_RESULT_NAME_PORTION)),
        container(label(header.folder))
            .width(Length::FillPortion(size::SIZE_RESULT_FOLDER_PORTION)),
        container(label(header.size)).width(size::SIZE_BAR_WIDTH + spacing::M + SIZE_COLUMN_WIDTH),
        container(label(header.result))
            .width(Length::FillPortion(size::SIZE_RESULT_REASON_PORTION)),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if header.action_column {
        cells = cells.push(Space::new().width(size::SIZE_ACTION_WIDTH));
    }
    column![
        container(cells)
            .padding([0.0, spacing::PAGE_INSET])
            .width(Length::Fill)
            .height(size::COLUMN_HEADER)
            .align_y(alignment::Vertical::Center),
        theme::horizontal_rule(palette.border_inactive),
    ]
    .into()
}

impl<M> std::fmt::Debug for SizeRowExt<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SizeRowExt")
            .field("gone", &self.gone)
            .finish_non_exhaustive()
    }
}

/// The mark of an outcome: a bare glyph in the result layout (the board's ✓ and pause), an icon
/// elsewhere. Text glyphs only where they are no color emoji on a Mac. The pause is always the
/// icon: Menlo has no `‖`, and the font macOS falls back to differs between its versions.
fn outcome_glyph<'a, M: 'a>(outcome: RunOutcome, bare: bool, ink: Color) -> Element<'a, M> {
    if !bare || matches!(outcome, RunOutcome::Skipped) {
        return icon(outcome.icon(), ink);
    }
    let glyph = match outcome {
        RunOutcome::Running => "\u{2026}",
        RunOutcome::Updated | RunOutcome::Behind | RunOutcome::AlreadyCurrent => "\u{2713}",
        RunOutcome::Skipped => "",
        RunOutcome::Failed => "\u{2717}",
    };
    text(glyph)
        .size(font_size::SMALL)
        .font(APP_FONT_BOLD)
        .color(ink)
        .wrapping(Wrapping::None)
        .into()
}

/// The first cell of a result row: the mark of what became of it, else its box when it can still
/// be ticked.
fn result_mark<'a, M: 'a>(
    outcome: Option<RunOutcome>,
    box_cell: Option<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    match (outcome, box_cell) {
        (Some(kind), _) => outcome_glyph(kind, true, kind.color(palette)),
        (None, Some(cell)) => cell,
        (None, None) => Space::new().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_row_keeps_a_visible_bar_and_an_empty_one_has_none() {
        assert_eq!(filled_portions(0.0), 0);
        assert!(filled_portions(0.001) >= BAR_PORTIONS.div_euclid(60));
        assert_eq!(filled_portions(1.0), BAR_PORTIONS);
        assert_eq!(filled_portions(5.0), BAR_PORTIONS);
    }
}
