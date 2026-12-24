//! A row of a card that folds: the arrow hangs before the label column, the closed row says in
//! one line what is inside, and the key that opens or closes it stands at the right.

use iced::widget::{container, row, text, Space};
use iced::{alignment, Element, Length};

use super::{status_text, RowKey, RowLayout, SettingRow};
use crate::palette::Palette;
use crate::theme::{font_size, spacing};

/// The room the arrow takes before the label column; rows without an arrow keep it free so their
/// labels stand under the labels of the rows that fold.
const ARROW_WIDTH: f32 = 14.0;

/// The place of the arrow in a row that does not fold.
pub fn arrow_gutter<'a, M: Clone + 'a>() -> Element<'a, M> {
    Space::new().width(ARROW_WIDTH).into()
}

/// A row of a card that folds. `summary` stands under the label, `content` is what the row shows
/// (the short form when closed, the whole when open), drawn in the colours it gets (`true`: they
/// are those of the cursor row), and `hint` is the key's words at the right.
pub fn disclosure_row<'a, M: Clone + 'a>(
    open: bool,
    label: String,
    summary: Option<String>,
    content: impl Fn(bool, &Palette) -> Element<'a, M>,
    hint: String,
    on_toggle: M,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let arrow = text(if open { "\u{25be}" } else { "\u{25b8}" })
        .size(font_size::SMALL)
        .width(ARROW_WIDTH);
    let control = |on_cursor_row: bool| -> Element<'a, M> {
        let colors = super::on_cursor(palette, on_cursor_row);
        row![
            container(content(on_cursor_row, &colors)).width(Length::Fill),
            status_text(hint.clone(), colors.dim_text),
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Top)
        .into()
    };
    SettingRow {
        layout: RowLayout::CardDetail,
        in_command_list: true,
        label_action: Some(on_toggle.clone()),
        leading: Some(arrow.into()),
        control_width: None,
        ..SettingRow::text(label, summary, Space::new().into())
    }
    .pressed_as(on_toggle, control)
}

/// Running text in bold, for the line of a row that says what it is about.
pub fn strong_text<'a, M: Clone + 'a>(content: String, palette: &Palette) -> Element<'a, M> {
    text(content)
        .size(font_size::BODY)
        .font(crate::APP_FONT_BOLD)
        .color(palette.text)
        .into()
}

/// [`disclosure_row`] for an open grid of switches: `content` draws it with the cell the keyboard is
/// on marked (`None`: none), and `cells` are what Space sends for each cell.
pub fn grid_disclosure_row<'a, M: Clone + 'a>(
    label: String,
    summary: Option<String>,
    content: impl Fn(Option<usize>, &Palette) -> Element<'a, M>,
    cells: Vec<M>,
    hint: String,
    on_toggle: M,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let control = |marked: Option<usize>, colors: &Palette| -> Element<'a, M> {
        row![
            container(content(marked, colors)).width(Length::Fill),
            status_text(hint.clone(), colors.dim_text),
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Top)
        .into()
    };
    let on_row = super::on_cursor(palette, true);
    let marked_controls = (0..cells.len())
        .map(|at| control(Some(at), &on_row))
        .collect();
    let row = disclosure_row(
        true,
        label,
        summary,
        |_, _| Space::new().into(),
        String::new(),
        on_toggle.clone(),
        palette,
    );
    SettingRow {
        key: Some(RowKey::Grid {
            cells,
            fold: on_toggle,
        }),
        control: control(None, palette),
        marked_controls,
        ..row
    }
}
