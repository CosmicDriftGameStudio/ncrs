//! The card look of a settings page: a bordered box with a head band (title
//! left, a note right) and rows with the label in a column of its own. A
//! group whose rows use a card layout is drawn this way by `sections_with_focus`.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column, Space};
use iced::{alignment, Element, Length, Padding};

use super::RowLayout;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

/// Width of the label column; what a block of items is set in by.
pub const LABEL_WIDTH: f32 = 150.0;

pub const TITLE_SEPARATOR: char = '\u{1f}';

/// In a title "NAME · detail" only the name is set in capitals (an address stays as written).
const NAME_DETAIL_SEPARATOR: &str = " \u{b7} ";

/// The title of a card group with `note` at the right end of the head band.
pub fn card_title(title: &str, note: &str) -> String {
    format!("{title}{TITLE_SEPARATOR}{note}")
}

/// One part of a card, in the form `sections_with_focus` hands it over.
pub(in crate::setting_rows) enum Piece<'a, M> {
    /// A complete row (label column and control).
    Plain {
        element: Element<'a, M>,
        /// The row goes on under the one above: no line between them.
        continues: bool,
    },
    /// A label with a lead line; the items and buttons after it stand under the lead.
    Head {
        label: Element<'a, M>,
        lead: Option<Element<'a, M>>,
    },
    /// An item of the bordered list; a joined one stands on the line of the one before.
    Item {
        element: Element<'a, M>,
        joined: bool,
    },
    /// Buttons under the list.
    Add(Element<'a, M>),
}

struct Block<'a, M> {
    label: Option<Element<'a, M>>,
    lead: Option<Element<'a, M>>,
    lines: Vec<Vec<Element<'a, M>>>,
    adds: Vec<Element<'a, M>>,
}

impl<M> Block<'_, M> {
    fn empty() -> Self {
        Self {
            label: None,
            lead: None,
            lines: Vec::new(),
            adds: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.label.is_none() && self.lead.is_none() && self.lines.is_empty() && self.adds.is_empty()
    }
}

fn block_element<'a, M: Clone + 'a>(block: Block<'a, M>, palette: &Palette) -> Element<'a, M> {
    let mut right = Column::new().spacing(spacing::M);
    if let Some(lead) = block.lead {
        right = right.push(lead);
    }
    if !block.lines.is_empty() {
        let lines =
            block
                .lines
                .into_iter()
                .fold(Column::new().spacing(spacing::XS), |lines, line| {
                    lines.push(
                        line.into_iter().fold(
                            iced::widget::Row::new()
                                .spacing(spacing::XXL)
                                .align_y(alignment::Vertical::Center),
                            |row, item| row.push(item),
                        ),
                    )
                });
        right = right.push(
            container(lines)
                .padding([spacing::M, spacing::L])
                .width(Length::Fill)
                .style(theme::outlined(palette)),
        );
    }
    if !block.adds.is_empty() {
        right = right.push(
            block.adds.into_iter().fold(
                iced::widget::Row::new()
                    .spacing(spacing::M)
                    .align_y(alignment::Vertical::Center),
                |row, add| row.push(add),
            ),
        );
    }
    let label = block
        .label
        .unwrap_or_else(|| Space::new().width(Length::Shrink).into());
    row![
        container(label).width(LABEL_WIDTH),
        container(right).width(Length::Fill)
    ]
    .spacing(spacing::M)
    .into()
}

fn head_band<'a, M: Clone + 'a>(title: &str, palette: &Palette) -> Element<'a, M> {
    let (name, note) = title.split_once(TITLE_SEPARATOR).unwrap_or((title, ""));
    let shown = match name.split_once(NAME_DETAIL_SEPARATOR) {
        Some((head, detail)) => format!("{}{NAME_DETAIL_SEPARATOR}{detail}", head.to_uppercase()),
        None => name.to_uppercase(),
    };
    container(
        row![
            text(shown)
                .size(font_size::SMALL)
                .font(crate::APP_FONT_BOLD)
                .color(palette.text)
                .wrapping(Wrapping::None),
            container(Space::new()).width(Length::Fill),
            text(note.to_owned())
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        ]
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::M, spacing::L])
    .width(Length::Fill)
    .style(theme::statusbar(palette))
    .into()
}

/// The card: head band, then the blocks of `pieces` with a line between them.
pub(in crate::setting_rows) fn card<'a, M: Clone + 'a>(
    title: &str,
    pieces: Vec<Piece<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut blocks: Vec<(bool, Element<'a, M>)> = Vec::new();
    let mut current = Block::empty();
    let flush = |open: &mut Block<'a, M>, finished: &mut Vec<(bool, Element<'a, M>)>| {
        let done = std::mem::replace(open, Block::empty());
        if !done.is_empty() {
            finished.push((false, block_element(done, palette)));
        }
    };
    for piece in pieces {
        match piece {
            Piece::Plain { element, continues } => {
                flush(&mut current, &mut blocks);
                blocks.push((continues, element));
            }
            Piece::Head { label, lead } => {
                flush(&mut current, &mut blocks);
                current.label = Some(label);
                current.lead = lead;
            }
            Piece::Item { element, joined } => match current.lines.last_mut() {
                Some(line) if joined => line.push(element),
                _ => current.lines.push(vec![element]),
            },
            Piece::Add(element) => current.adds.push(element),
        }
    }
    flush(&mut current, &mut blocks);
    let mut body = Column::new();
    for (index, (continues, element)) in blocks.into_iter().enumerate() {
        if index > 0 && !continues {
            body = body.push(theme::horizontal_rule(palette.border_inactive));
        }
        body = body.push(container(element).padding(Padding {
            top: if continues { 0.0 } else { spacing::L },
            bottom: spacing::L,
            left: spacing::L,
            right: spacing::L,
        }));
    }
    let framed = if title.is_empty() {
        column![body]
    } else {
        column![
            head_band(title, palette),
            theme::horizontal_rule(palette.border_inactive),
            body
        ]
    };
    let boxed = container(framed)
        .padding(spacing::BORDER_WIDTH)
        .width(Length::Fill)
        .style(theme::outlined(palette));
    container(boxed)
        .padding(Padding {
            bottom: spacing::L,
            ..Padding::ZERO
        })
        .into()
}

/// A row built for its group: how it is laid out and the element to put on the page.
pub(in crate::setting_rows) struct Built<'a, M> {
    layout: RowLayout,
    continues: bool,
    /// Set for [`RowLayout::CardHead`]: the label that stands left of its lead.
    head_label: Option<Element<'a, M>>,
    /// Set for [`RowLayout::CardHead`]: it has a lead line (its description).
    head_has_lead: bool,
    element: Element<'a, M>,
}

impl<'a, M> Built<'a, M> {
    pub(in crate::setting_rows) fn new(
        layout: RowLayout,
        continues: bool,
        head_label: Option<Element<'a, M>>,
        head_has_lead: bool,
        element: Element<'a, M>,
    ) -> Self {
        Self {
            layout,
            continues,
            head_label,
            head_has_lead,
            element,
        }
    }

    pub(in crate::setting_rows) fn is_card(&self) -> bool {
        self.layout.is_card()
    }

    pub(in crate::setting_rows) fn into_element(self) -> Element<'a, M> {
        self.element
    }
}

/// `content` with the problem and caution lines of its row under it.
pub(in crate::setting_rows) fn with_lines_below<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    lines_below: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    if lines_below.is_empty() {
        return content;
    }
    lines_below
        .into_iter()
        .fold(Column::new().push(content), |column, line| {
            column.push(line)
        })
        .spacing(spacing::XS / 2.0)
        .into()
}

pub(in crate::setting_rows) fn card_group<'a, M: Clone + 'a>(
    title: &str,
    built: Vec<Built<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let pieces = built
        .into_iter()
        .map(|part| match (part.layout, part.head_label) {
            (RowLayout::CardHead, Some(label)) => Piece::Head {
                label,
                lead: part.head_has_lead.then_some(part.element),
            },
            (RowLayout::CardItem | RowLayout::CardListed, _) => Piece::Item {
                element: part.element,
                joined: false,
            },
            (RowLayout::CardItemJoined, _) => Piece::Item {
                element: part.element,
                joined: true,
            },
            (RowLayout::CardAdd, _) => Piece::Add(part.element),
            _ => Piece::Plain {
                element: part.element,
                continues: part.continues,
            },
        })
        .collect();
    card(title, pieces, palette)
}
