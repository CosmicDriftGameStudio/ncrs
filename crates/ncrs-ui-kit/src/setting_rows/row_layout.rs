//! How the parts of a settings row stand.

/// How the parts of a row stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RowLayout {
    /// The label with the description under it, the control at the right.
    #[default]
    Form,
    /// Like [`Self::Form`], but the control takes a fixed share of the width,
    /// so what it starts with stands at the same place in every row.
    Columns,
    /// The heading of the rows under it: the label, the description dimmed
    /// beside it and the buttons at the right, all on one line.
    Heading,
    /// The control is the whole row; the label only names it.
    Bare,
    /// A note under the cards that wraps at a width of its own, with its action at the right and
    /// no line below.
    Note,
    /// A line of dimmed text over the whole width, no line below.
    Intro,
    /// A row of a card: the label in a column of its own, the control and
    /// the description after it on one line.
    Card,
    /// Like [`Self::Card`], but the items and buttons of the rows after it
    /// (card items, card buttons) stand under its control, in the same column.
    CardHead,
    /// An item of the bordered list of a card: the control (a tick box), the
    /// label, the description dimmed after it.
    CardItem,
    /// A card item that stands on the line of the item before it.
    CardItemJoined,
    /// An item of the bordered list of a card with its control at the right.
    CardListed,
    /// The bar of a folding section: one line over a fill of its own, the arrow, the title in
    /// capitals, a dim summary and at the right what the buttons and the fold key do.
    SectionBar,
    /// [`Self::SectionBar`] with the title in running case.
    FoldBar,
    /// [`Self::Line`] under a fine rule, for the rows of a list that stand between rules.
    RuledLine,
    /// A value on one line: the label in a column of its own, the description after it taking
    /// the rest, the control at the right.
    Line,
    /// A numbered step of a setup: the title (with `label_note` in green) over the sentence in the
    /// text colour, which takes the width that is left, the control at the right.
    Step,
    /// A choice the user will be asked: its name in a column of its own, what it means after it.
    Choice,
    /// The buttons under the list of a card.
    CardAdd,
    /// A form row inside a card: label and description at the left, the control at the
    /// right, both starting at the top so a tall control does not push the label down.
    CardForm,
    /// A row of a card with a wide label column (the label, its description dimmed under it) and
    /// the control after it, taking the rest of the width.
    CardDetail,
    /// A row of a table of agreements: a mark, the label, what it is for with
    /// lines under it, and the state with its button, in columns that stand at the
    /// same place in every row (see [`matrix_header`]).
    Matrix,
}

impl RowLayout {
    pub(in crate::setting_rows) fn is_card(self) -> bool {
        matches!(
            self,
            Self::Card
                | Self::CardHead
                | Self::CardItem
                | Self::CardItemJoined
                | Self::CardListed
                | Self::CardAdd
                | Self::CardForm
                | Self::CardDetail
        )
    }
}
