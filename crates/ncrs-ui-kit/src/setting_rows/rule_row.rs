//! A rule of a target as a row: its texts in columns.

use crate::palette::Palette;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, responsive, row, text};
use iced::{alignment, Color, Element, Length};

use crate::activity_rows::{state_chip, ChipTone};
use crate::format::fit_end;
use crate::mail_kit::stage_dots;
use crate::theme::{font_size, spacing};

use super::{
    button_row, button_row_after, on_cursor, pressable, status_text, RowButton, RowLayout,
    SettingRow,
};

/// The columns of a rule; the condition and the pattern share what is left.
const RULE_NAME_WIDTH: f32 = 190.0;
const RULE_STAGE_WIDTH: f32 = 190.0;
const RULE_HITS_WIDTH: f32 = 104.0;
/// One line of text in the body size.
const CELL_HEIGHT: f32 = 16.0;

/// The texts of a rule, one per column.
#[derive(Debug, Clone)]
pub struct RuleCells {
    pub name: String,
    /// The stage column; a rule without one leaves it empty.
    pub stage: Option<RuleStageCell>,
    pub condition: String,
    /// A second, dim line under the condition.
    pub note: Option<String>,
    pub pattern: String,
    pub hits: String,
    /// How the condition and the pattern share the width they have: the caller sets the same
    /// shares for all rules of a list, from the longest texts, so the columns line up and a short
    /// pattern gives room to the condition.
    pub portions: (u16, u16),
}

/// The stage of a rule: a chip when it runs by itself, else the dots of the OKs
/// without a change `done` of `of`, then the label.
#[derive(Debug, Clone)]
pub struct RuleStageCell {
    pub label: String,
    pub done: usize,
    pub of: usize,
    pub runs_by_itself: bool,
}

impl<'a, M: Clone + 'a> SettingRow<'a, M> {
    /// A rule of a target on one line: the tick, the texts in columns that
    /// stand at the same place in every rule, and the buttons. A text that is
    /// too long for its column is cut.
    pub fn listed_rule(
        tick: RowButton<M>,
        cells: &RuleCells,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let before_buttons = usize::from(tick.reachable());
        let mut presses = pressable(std::slice::from_ref(&tick));
        presses.extend(pressable(&buttons));
        let build = |marked: Option<usize>| {
            let colors = on_cursor(palette, marked.is_some());
            row![
                button_row(None, std::slice::from_ref(&tick), marked, palette),
                cell(
                    cells.name.clone(),
                    Length::Fixed(RULE_NAME_WIDTH),
                    colors.text,
                    palette,
                ),
            ]
            .extend(
                cells
                    .stage
                    .as_ref()
                    .map(|stage| stage_column(stage, &colors)),
            )
            .push(condition_column(
                cells.portions.0,
                cell(
                    cells.condition.clone(),
                    Length::Fill,
                    colors.dim_text,
                    palette,
                ),
                cells
                    .note
                    .as_ref()
                    .map(|shown| cell(shown.clone(), Length::Fill, colors.dim_text, palette)),
            ))
            .push(cell(
                cells.pattern.clone(),
                Length::FillPortion(cells.portions.1),
                colors.text,
                palette,
            ))
            .push(
                container(status_text(cells.hits.clone(), colors.dim_text))
                    .width(RULE_HITS_WIDTH)
                    .align_x(alignment::Horizontal::Right),
            )
            .push(button_row_after(
                before_buttons,
                None,
                &buttons,
                marked,
                palette,
            ))
            .spacing(spacing::L)
            .align_y(alignment::Vertical::Center)
            .into()
        };
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(spacing::XXL),
            ..Self::text(
                if cells.name.is_empty() {
                    cells.condition.clone()
                } else {
                    cells.name.clone()
                },
                Some(cells.condition.clone()),
                build(None),
            )
        }
        .with_buttons(presses, build)
    }
}

fn stage_column<'a, M: 'a>(stage: &RuleStageCell, palette: &Palette) -> Element<'a, M> {
    let shown: Element<'a, M> = if stage.runs_by_itself {
        state_chip(&stage.label, ChipTone::Success, palette)
    } else {
        stage_dots(stage.done, stage.of, &stage.label, palette)
    };
    container(shown).width(RULE_STAGE_WIDTH).into()
}

fn condition_column<'a, M: 'a>(
    portion: u16,
    condition: Element<'a, M>,
    note: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let mut lines = column![condition].spacing(spacing::XS);
    if let Some(shown) = note {
        lines = lines.push(shown);
    }
    container(lines).width(Length::FillPortion(portion)).into()
}

/// A text on one line, cut to the width the cell gets.
/// A cut text shows the whole of it on hover.
fn cell<'a, M: Clone + 'a>(
    content: String,
    width: Length,
    color: Color,
    palette: &Palette,
) -> Element<'a, M> {
    let owned_palette = *palette;
    container(responsive(move |room| {
        let fitted = fit_end(&content, room.width, font_size::BODY);
        let cut = fitted != content;
        let shown: Element<'_, M> = text(fitted)
            .size(font_size::BODY)
            .font(crate::APP_FONT)
            .color(color)
            .wrapping(Wrapping::None)
            .into();
        if cut {
            crate::kit::tooltip(
                shown,
                content.clone(),
                iced::widget::tooltip::Position::Bottom,
                &owned_palette,
            )
        } else {
            shown
        }
    }))
    .width(width)
    .height(CELL_HEIGHT)
    .into()
}
