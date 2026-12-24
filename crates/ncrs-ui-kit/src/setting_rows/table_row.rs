//! Rows of a table with fixed columns: the name at the left, then a count, a tick and an area
//! for buttons, each of the same width in every row, so that they stand in line over all groups.
//! The columns follow the order of the keyboard: the tick first, then the buttons.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Element, Length};

use super::{
    button_row_after, on_cursor, pressable, row_tone, status_text, switch_on_row, RowButton,
    RowKey, RowLayout, SettingRow,
};
use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use ncrs_i18n::Language;

const COUNT_WIDTH: f32 = 110.0;
const CHECK_WIDTH: f32 = 160.0;
const CHANGE_WIDTH: f32 = 240.0;
const GROUP_INDENT: f32 = 20.0;
const BOX_PADDING: f32 = 10.0;

/// What a row of the table shows after its name.
#[derive(Debug)]
pub struct TableCells<M> {
    pub count: Option<String>,
    pub check: Option<RowButton<M>>,
    pub change: Vec<RowButton<M>>,
    /// Stands in the area of the buttons, dimmed, where the row has none.
    pub change_note: Option<String>,
}

/// One link of the box under a row: the name opens the thing it names, the plain words follow it.
#[derive(Debug)]
pub struct BoxLink<M> {
    pub name: String,
    pub plain: String,
    pub on_press: M,
}

/// The three columns after the name: the count at the right of its column, the tick in the
/// middle of its, the buttons at the left of theirs.
pub fn table_columns<'a, M: Clone + 'a>(
    count: Element<'a, M>,
    check: Element<'a, M>,
    change: Element<'a, M>,
) -> Element<'a, M> {
    row![
        container(count)
            .width(COUNT_WIDTH)
            .align_x(alignment::Horizontal::Right),
        container(check)
            .width(CHECK_WIDTH)
            .align_x(alignment::Horizontal::Center),
        container(change).width(CHANGE_WIDTH),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// `before` is how many keys of the row stand in front of the cells.
fn cells_element<'a, M: Clone + 'a>(
    before: usize,
    cells: &TableCells<M>,
    marked: Option<usize>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = on_cursor(palette, marked.is_some());
    let tick_is_on = cells.check.as_ref().is_some_and(RowButton::reachable);
    let before_change = before + usize::from(tick_is_on);
    let count = cells.count.clone().map_or_else(
        || Space::new().into(),
        |shown| status_text(shown, colors.dim_text),
    );
    let check = match &cells.check {
        Some(tick) => button_row_after(before, None, std::slice::from_ref(tick), marked, palette),
        None => Space::new().into(),
    };
    let change = match (&cells.change_note, cells.change.is_empty()) {
        (Some(note), true) => status_text(note.clone(), colors.dim_text),
        _ => button_row_after(before_change, None, &cells.change, marked, palette),
    };
    table_columns(count, check, change)
}

fn cell_presses<M: Clone>(cells: &TableCells<M>) -> Vec<M> {
    cells
        .check
        .iter()
        .chain(cells.change.iter())
        .filter(|button| button.reachable())
        .filter_map(|button| button.message.clone())
        .collect()
}

impl<'a, M: Clone + 'a> SettingRow<'a, M> {
    /// The titles of the columns, above the first row.
    pub fn table_head(names: [String; 4], palette: &Palette) -> Self {
        let [name, count, check, change] = names;
        let shown = |content: String| kit::dim_line(content, palette);
        Self {
            list_indent: Some(0.0),
            ..Self::text(
                String::new(),
                None,
                table_columns(shown(count), shown(check), shown(change)),
            )
        }
        .with_leading(shown(name))
    }

    /// A row of the table: the name set in under its group, the cells after it.
    pub fn table_row(label: String, cells: TableCells<M>, palette: &Palette) -> Self {
        let build = |marked| cells_element(0, &cells, marked, palette);
        Self {
            list_indent: Some(GROUP_INDENT),
            ..Self::text(label, None, build(None))
        }
        .with_buttons(cell_presses(&cells), build)
    }

    /// The head of a group that folds: the arrow, the name as a link, what the group holds in
    /// plain words and how many it has, all on one line; the cells after it.
    pub fn table_group_head(
        open: bool,
        title: (String, Option<String>, String),
        on_toggle: M,
        cells: TableCells<M>,
        palette: &Palette,
    ) -> Self {
        let (name, example, count) = title;
        let arrow = if open { "\u{25be}" } else { "\u{25b8}" };
        let build = |marked: Option<usize>| {
            let colors = on_cursor(palette, marked.is_some());
            let mut lead = iced::widget::Row::new()
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
                .push(status_text(arrow.to_owned(), colors.text))
                .push(kit::text_link(name.clone(), on_toggle.clone(), &colors));
            if let Some(words) = &example {
                lead = lead.push(kit::dim_line(words.clone(), &colors));
            }
            lead = lead.push(kit::dim_line(format!("\u{b7} {count}"), &colors));
            row![
                container(lead).width(Length::Fill),
                cells_element(1, &cells, marked, palette),
            ]
            .align_y(alignment::Vertical::Center)
            .into()
        };
        let mut presses = vec![on_toggle.clone()];
        presses.extend(cell_presses(&cells));
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(0.0),
            ..Self::text(String::new(), None, build(None))
        }
        .with_buttons(presses, build)
    }

    /// "… and 10 more" with the button that shows them, at the left, under the tags of a group.
    pub fn table_more(words: String, button_label: String, on_press: M, palette: &Palette) -> Self {
        let build = |has_cursor: bool| {
            let colors = on_cursor(palette, has_cursor);
            row![
                kit::dim_line(words.clone(), &colors),
                kit::button(
                    &button_label,
                    Some(on_press.clone()),
                    row_tone(kit::Tone::Secondary, has_cursor, true),
                    palette,
                ),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center)
            .into()
        };
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(GROUP_INDENT),
            marked_controls: vec![build(true)],
            ..Self::text(String::new(), None, build(false))
        }
        .keyed(RowKey::Press(on_press.clone()))
    }

    /// A row whose switch stands in the tick column of the table; Enter and Space press it.
    pub fn table_switch(
        label: String,
        description: Option<String>,
        on: bool,
        on_press: M,
        lang: Language,
        palette: &Palette,
    ) -> Self {
        Self::text(label, description, Space::new().into()).pressed_as(
            on_press.clone(),
            |on_cursor_row| {
                let switch = switch_on_row(on, on_press.clone(), lang, on_cursor_row, palette);
                table_columns(Space::new().into(), switch, Space::new().into())
            },
        )
    }

    /// The box under a row that says why something does not work: the sentence, the things that
    /// stand in the way as links with their plain words, a hint and the buttons. The keyboard
    /// goes through the links, then the buttons.
    pub fn problem_box(
        sentence: String,
        links: Vec<BoxLink<M>>,
        hint: Option<String>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let linked = links.len();
        let build = |marked: Option<usize>| {
            let colors = on_cursor(palette, marked.is_some());
            let mut lines = column![kit::paragraph(sentence.clone(), &colors)].spacing(spacing::XS);
            for (at, link) in links.iter().enumerate() {
                let plain_name =
                    kit::underlined_link(link.name.clone(), link.on_press.clone(), &colors);
                let name = if marked == Some(at) {
                    container(plain_name)
                        .padding(spacing::XS)
                        .style(theme::cursor_row_marked_box(palette))
                        .into()
                } else {
                    plain_name
                };
                lines = lines.push(
                    row![
                        status_text("\u{2022}".to_owned(), colors.text),
                        name,
                        kit::dim(format!("\u{2013} {}", link.plain), &colors),
                    ]
                    .spacing(spacing::M),
                );
            }
            if let Some(note) = &hint {
                lines = lines.push(
                    iced::widget::text(note.clone())
                        .size(font_size::SMALL)
                        .color(colors.dim_text),
                );
            }
            lines = lines.push(button_row_after(linked, None, &buttons, marked, palette));
            container(lines)
                .padding(BOX_PADDING)
                .width(Length::Fill)
                .style(theme::outlined_in(colors.border))
                .into()
        };
        let mut presses: Vec<M> = links.iter().map(|link| link.on_press.clone()).collect();
        presses.extend(pressable(&buttons));
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(GROUP_INDENT),
            ..Self::text(String::new(), None, build(None))
        }
        .with_buttons(presses, build)
    }
}
