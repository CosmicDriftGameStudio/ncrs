//! The table of a dry run: what is there now on the left, what the rule makes of it on the
//! right. The rule dialog and the card that confirms a mail rule both show their dry run in it.

use iced::widget::{container, Column, Row};
use iced::{alignment, Element, Length};

use super::{hint, value, value_dim, GAP_S, GAP_XS};
use crate::palette::Palette;

/// One line of the table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProbeRow {
    /// Dimmed in front of `left`, e.g. the date of a mail.
    pub lead: Option<String>,
    pub left: String,
    pub right: String,
    /// Dimmed at the far end of the right column, e.g. the number of the target.
    pub tag: Option<String>,
}

fn line<'a, M: 'a>(left: Element<'a, M>, right: Element<'a, M>) -> Element<'a, M> {
    Row::new()
        .push(container(left).width(Length::FillPortion(1)).clip(true))
        .push(container(right).width(Length::FillPortion(1)).clip(true))
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// The two column heads and the lines under them.
pub fn probe_table<'a, M: 'a>(
    heads: (String, String),
    rows: Vec<ProbeRow>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut table = Column::new()
        .push(line(hint(heads.0, palette), hint(heads.1, palette)))
        .spacing(GAP_XS);
    for row in rows {
        let left: Element<'a, M> = match row.lead {
            Some(lead) => Row::new()
                .push(value_dim(lead, palette))
                .push(value(row.left, palette))
                .spacing(GAP_S)
                .into(),
            None => value(row.left, palette),
        };
        let mut right = Row::new()
            .push(container(value_dim(row.right, palette)).width(Length::Fill))
            .spacing(GAP_S);
        if let Some(tag) = row.tag {
            right = right.push(value_dim(tag, palette));
        }
        table = table.push(line(left, right.into()));
    }
    table.into()
}
