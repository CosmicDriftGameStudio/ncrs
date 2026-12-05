//! The columns of a table of agreements: what the user allows, what it is for,
//! and whether it is allowed.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Element, Length};

use super::status_text;
use crate::kit;
use crate::palette::Palette;
use crate::theme::{size, spacing};

/// The mark in front of a row: a tick once done, an empty circle before.
pub fn matrix_mark<'a, M: Clone + 'a>(done: bool, palette: &Palette) -> Element<'a, M> {
    if done {
        status_text("\u{2713}".to_owned(), palette.success)
    } else {
        status_text("\u{25cb}".to_owned(), palette.dim_text)
    }
}

/// The state and the button of a row, in the widths the header uses.
pub fn matrix_control<'a, M: Clone + 'a>(
    state: Element<'a, M>,
    action: Element<'a, M>,
) -> Element<'a, M> {
    row![
        container(state).width(size::MATRIX_STATE),
        container(action)
            .width(size::MATRIX_ACTION)
            .align_x(alignment::Horizontal::Right),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Top)
    .into()
}

/// The titles of the three columns over the rows.
pub fn matrix_header<'a, M: Clone + 'a>(titles: [&str; 3], palette: &Palette) -> Element<'a, M> {
    let [label, purpose, state] = titles;
    let title = |text: &str| kit::dim_line(text.to_owned(), palette);
    row![
        Space::new().width(size::MATRIX_MARK),
        container(title(label)).width(size::MATRIX_LABEL),
        container(title(purpose)).width(Length::Fill),
        container(title(state)).width(size::MATRIX_STATE),
        Space::new().width(size::MATRIX_ACTION),
    ]
    .spacing(spacing::M)
    .into()
}

/// One row: the parts in their columns, a line under it.
pub(in crate::setting_rows) fn matrix_row<'a, M: Clone + 'a>(
    mark: Option<Element<'a, M>>,
    title: Element<'a, M>,
    middle: Vec<Element<'a, M>>,
    control: Element<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let middle_lines = middle
        .into_iter()
        .fold(column![].spacing(spacing::XS / 2.0), |lines, line| {
            lines.push(line)
        });
    column![
        row![
            container(mark.unwrap_or_else(|| Space::new().into())).width(size::MATRIX_MARK),
            container(title).width(size::MATRIX_LABEL),
            container(middle_lines).width(Length::Fill),
            control,
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Top)
        .padding([spacing::XS, 0.0]),
        kit::divider(palette),
    ]
    .into()
}
