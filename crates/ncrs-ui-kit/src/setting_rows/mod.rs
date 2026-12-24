//! The rows of a settings page and the sections they sit in: a title, a
//! description and a control on the right, one under the other. Lists of
//! things (folders, rules, tags) use the same rows, with their actions in the
//! row and the "add" button in a row of its own under the list.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Column, Row};
use iced::{alignment, Color, Element, Length, Padding};

use crate::kit::{self, Check, Tone};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use ncrs_i18n::{Language, Msg};

mod bar;
mod card;
mod disclosure;
mod file_list;
mod matrix;
mod row_builders;
mod row_button;
mod row_layout;
mod step;
pub use step::{boxed_title, dim_with_code, step_number, STEP_INDENT, STEP_LEAD_WIDTH};
mod rule_row;
mod table_row;
pub use card::TITLE_SEPARATOR;
use card::{card_group, with_lines_below, Built};
pub use card::{card_title, LABEL_WIDTH};
pub use disclosure::{arrow_gutter, disclosure_row, grid_disclosure_row, strong_text};
pub use file_list::{FileGroupHead, FileLine};
pub use matrix::{matrix_control, matrix_header, matrix_mark};
pub use row_button::{
    button_row, button_row_after, pressable, row_tone, RowButton, RowFocus, RowKey,
};
pub use row_layout::RowLayout;
pub use rule_row::{RuleCells, RuleStageCell};
pub use table_row::{table_columns, BoxLink, TableCells};

/// The label column of [`RowLayout::CardDetail`].
const DETAIL_LABEL_WIDTH: f32 = 250.0;

/// The label of a row of columns gets one part of the width, the rest this many.
const COLUMNS_PORTION: u16 = 4;

/// How wide a [`RowLayout::Note`] runs before it wraps.
const NOTE_MAX_WIDTH: f32 = 600.0;

pub struct SettingRow<'a, M> {
    /// Set by the page that builds the row; see [`RowKey`].
    pub key: Option<RowKey<M>>,
    pub label: String,
    /// The Futurama name, from a `Msg`; the only name the command list takes.
    pub theme_name: Option<String>,
    /// The key in the config or theme file, shown where the theme name is but
    /// never offered to the command list.
    pub config_key: Option<String>,
    /// A name the search finds the row by, shown nowhere.
    pub search_key: Option<String>,
    pub description: Option<String>,
    /// What is wrong with the value, under the description.
    pub problem: Option<String>,
    /// A caution under the description, not an error.
    pub warning: Option<String>,
    pub control: Element<'a, M>,
    /// Stands under the description, problem and warning in the label column
    /// (a disclosure with its list, a line about what else the row needs).
    pub below: Option<Element<'a, M>>,
    /// Rows that show a state or a user's own data are not commands.
    pub in_command_list: bool,
    pub control_width: Option<f32>,
    /// Set for the rows of a list: the control takes the room its buttons
    /// need and the description the rest. The value is how far the row is
    /// set in from the left.
    pub list_indent: Option<f32>,
    /// Set with [`RowKey::Buttons`]: the control once for each button, with
    /// that button marked.
    pub marked_controls: Vec<Element<'a, M>>,
    /// Set at the left of the whole row, before its label (the number of a
    /// favourite).
    pub leading: Option<Element<'a, M>>,
    /// Set: the label is a link that sends this message (the name of a file
    /// that opens).
    pub label_action: Option<M>,
    /// The label is in the text colour although it is a link.
    pub quiet_label: bool,
    /// Stands after the label in green (how many are chosen) in a [`RowLayout::Step`].
    pub label_note: Option<String>,
    /// The row cannot be used yet: a [`RowLayout::Step`] is dim all over.
    pub locked: bool,
    pub layout: RowLayout,
}

pub struct Group<'a, M> {
    /// A sentence under the title that says what the group is for.
    pub intro: Option<String>,
    pub title: String,
    pub rows: Vec<SettingRow<'a, M>>,
}

impl<'a, M: Clone + 'a> Group<'a, M> {
    /// A group whose heading carries a `note` and the buttons that add to its
    /// list.
    pub fn headed(
        title: &str,
        note: Option<&str>,
        buttons: Vec<RowButton<M>>,
        rows: Vec<SettingRow<'a, M>>,
        palette: &Palette,
    ) -> Self {
        let build = |marked| button_row(None, &buttons, marked, palette);
        let heading = SettingRow {
            layout: RowLayout::Heading,
            ..SettingRow::text(title.to_owned(), note.map(str::to_owned), build(None))
        }
        .with_buttons(pressable(&buttons), build);
        Self {
            intro: None,
            title: String::new(),
            rows: std::iter::once(heading).chain(rows).collect(),
        }
    }

    /// The group for the messages of the page around.
    pub fn map<N: Clone + 'a>(self, wrap: impl Fn(M) -> N + Clone + 'a) -> Group<'a, N> {
        Group {
            intro: self.intro,
            title: self.title,
            rows: self
                .rows
                .into_iter()
                .map(|row| row.map(wrap.clone()))
                .collect(),
        }
    }
}

crate::opaque_debug!(SettingRow<'a, M>, label);

crate::opaque_debug!(Group<'a, M>, title);

/// A row for the command list: `label` and `note` are `Msg`s.
pub fn simple_row<'a, M: Clone + 'a>(
    label: Msg,
    note: Option<Msg>,
    control: Element<'a, M>,
    lang: Language,
) -> SettingRow<'a, M> {
    SettingRow {
        key: None,
        label: lang.text(label).to_owned(),
        theme_name: None,
        config_key: None,
        search_key: None,
        description: note.map(|msg| lang.text(msg).to_owned()),
        problem: None,
        warning: None,
        control,
        below: None,
        control_width: None,
        in_command_list: true,
        list_indent: None,
        marked_controls: Vec::new(),
        leading: None,
        label_action: None,
        quiet_label: false,
        label_note: None,
        locked: false,
        layout: RowLayout::Form,
    }
}

/// The colours of a row. On the cursor fill the text takes the cursor's ink,
/// the hint a fainter one of it.
pub fn ink(palette: &Palette, has_focus: bool) -> Palette {
    if !has_focus {
        return *palette;
    }
    Palette {
        text: palette.cursor_text,
        dim_text: theme::faint_on_cursor(palette),
        accent: palette.cursor_text,
        border: palette.cursor_text,
        ..*palette
    }
}

/// The colours of a bare row's parts: on the cursor row they all take the selection's text
/// colour, as in the file row, since the meaning colours vanish on its fill.
pub fn on_cursor(palette: &Palette, is_cursor: bool) -> Palette {
    let colors = ink(palette, is_cursor);
    if is_cursor {
        Palette {
            success: palette.cursor_text,
            dim_text: palette.cursor_text,
            ..colors
        }
    } else {
        colors
    }
}

fn heading_row<'a, M: Clone + 'a>(
    title: String,
    note: String,
    control: Element<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let name = text(title)
        .size(font_size::HEADER)
        .color(palette.text)
        .wrapping(Wrapping::None);
    let note_text = text(note).size(font_size::SMALL).color(palette.dim_text);
    iced::widget::column![
        row![name, container(note_text).width(Length::Fill), control]
            .spacing(spacing::M)
            .height(size::BUTTON + 2.0 * spacing::XS)
            .align_y(alignment::Vertical::Center),
        kit::divider(palette),
    ]
    .into()
}

/// A word in the body size that never wraps.
pub fn status_text<'a, M: Clone + 'a>(content: String, color: Color) -> Element<'a, M> {
    text(content)
        .size(font_size::BODY)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

/// The arrow of a row that folds, in the ink of the row around it.
fn fold_arrow<'a, M: 'a>(open: bool) -> Element<'a, M> {
    text(if open { "▾" } else { "▸" })
        .size(font_size::BODY)
        .wrapping(Wrapping::None)
        .into()
}

/// A value that wraps inside the control column when it is longer than the
/// column, for paths and keys that have no spaces to break at.
pub fn wrapped_value_text<'a, M: Clone + 'a>(
    content: String,
    size: f32,
    color: Color,
) -> Element<'a, M> {
    text(content)
        .size(size)
        .font(crate::APP_FONT)
        .color(color)
        .width(Length::Fill)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// `value` with a secondary button beside it.
pub fn with_button<'a, M: Clone + 'a>(
    value: Element<'a, M>,
    label: &str,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    row![
        value,
        kit::button(label, Some(on_press), Tone::Secondary, palette)
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// A tick box with the word "on" or "off" beside it.
pub fn switch<'a, M: Clone + 'a>(
    on: bool,
    on_press: M,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let state = if on { Check::On } else { Check::Off };
    let word = lang.text(if on {
        Msg::SettingsOn
    } else {
        Msg::SettingsOff
    });
    row![
        kit::checkbox(state, Some(on_press), palette),
        status_text(word.to_owned(), palette.dim_text),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The sections of a page: each titled group as a heading over its rows, an
/// untitled group as plain rows. `shown` leaves out the rows a search does
/// not find; `marked` is the label of the row the command list asked for.
pub fn sections<'a, M: Clone + 'a>(
    groups: Vec<Group<'a, M>>,
    shown: impl Fn(&SettingRow<'a, M>) -> bool,
    marked: Option<&str>,
    palette: &Palette,
) -> Vec<Element<'a, M>> {
    sections_with_focus(groups, shown, marked, None, |_, _| None, palette)
}

/// The keys of the rows [`sections_with_focus`] shows, in order: the numbers
/// `focused` and `on_focus` count in.
pub fn keyed_rows<'a, M: Clone + 'a>(
    groups: Vec<Group<'a, M>>,
    shown: impl Fn(&SettingRow<'a, M>) -> bool,
) -> Vec<RowKey<M>> {
    groups
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|setting| shown(setting))
        .filter_map(|setting| setting.key)
        .collect()
}

/// Like [`sections`], with the keyboard focus on the row `focus` names. A
/// click on a row, or on its control, sends what `on_focus` makes of the
/// row's number: the control's own message goes along as `Some`, a click on
/// the row beside it as `None`; `None` back sends nothing.
pub fn sections_with_focus<'a, M: Clone + 'a>(
    groups: Vec<Group<'a, M>>,
    shown: impl Fn(&SettingRow<'a, M>) -> bool,
    marked: Option<&str>,
    focus: Option<RowFocus>,
    on_focus: impl Fn(usize, Option<M>) -> Option<M> + Copy + 'a,
    palette: &Palette,
) -> Vec<Element<'a, M>> {
    sections_with_menu(groups, shown, marked, focus, on_focus, |_| None, palette)
}

/// [`sections_with_focus`] with a right click on a keyed row; `on_menu` counts like `on_focus`.
pub fn sections_with_menu<'a, M: Clone + 'a>(
    groups: Vec<Group<'a, M>>,
    shown: impl Fn(&SettingRow<'a, M>) -> bool,
    marked: Option<&str>,
    focus: Option<RowFocus>,
    on_focus: impl Fn(usize, Option<M>) -> Option<M> + Copy + 'a,
    on_menu: impl Fn(usize) -> Option<M> + Copy + 'a,
    palette: &Palette,
) -> Vec<Element<'a, M>> {
    let focused = focus.map(|at| at.row);
    // The row above an open picker that has the keyboard: it keeps the cursor fill.
    let picker_owner = focused.and_then(|at| {
        let keys: Vec<bool> = groups
            .iter()
            .flat_map(|group| &group.rows)
            .filter(|setting| shown(setting))
            .filter_map(|setting| setting.key.as_ref())
            .map(|key| matches!(key, RowKey::Tones { .. }))
            .collect();
        keys.get(at)
            .copied()
            .unwrap_or(false)
            .then(|| at.checked_sub(1))
            .flatten()
    });
    let mut sections = Vec::new();
    let mut first = true;
    let mut keyed_so_far = 0;
    for group in groups {
        let has_heading_row = group
            .rows
            .first()
            .is_some_and(|setting| setting.layout == RowLayout::Heading);
        let built: Vec<Built<'a, M>> = group
            .rows
            .into_iter()
            .filter(|setting| shown(setting))
            .map(|setting| {
                let layout = setting.layout;
                let continues = layout == RowLayout::Card && setting.label.is_empty();
                let mut head_label = None;
                let mut head_has_lead = true;
                let number = setting.key.as_ref().map(|_| {
                    keyed_so_far += 1;
                    keyed_so_far - 1
                });
                let is_marked = marked == Some(setting.label.as_str());
                let has_focus = number.is_some() && number == focused;
                // An open color picker has its own look: the focus only outlines it.
                let on_picker = matches!(setting.key, Some(RowKey::Tones { .. }));
                let owns_picker = number.is_some() && number == picker_owner;
                let mut marked_controls = setting.marked_controls;
                let marked_control = match focus {
                    Some(at) if has_focus && !marked_controls.is_empty() => {
                        let last = marked_controls.len() - 1;
                        marked_controls.swap_remove(at.button.min(last))
                    }
                    _ => setting.control,
                };
                let opened_control = match (&setting.key, focus) {
                    (
                        Some(RowKey::Dropdown {
                            labels,
                            choices,
                            selected,
                        }),
                        Some(RowFocus {
                            open: Some(highlighted),
                            ..
                        }),
                    ) if has_focus => crate::list_below::list_below(
                        marked_control,
                        crate::open_list::open_list(
                            labels,
                            choices,
                            highlighted,
                            *selected,
                            setting.control_width.unwrap_or(size::CONTROL_WIDTH),
                            palette,
                        ),
                    ),
                    _ => marked_control,
                };
                let row_control = match number {
                    Some(at) => opened_control
                        .map(move |message| on_focus(at, Some(message.clone())).unwrap_or(message)),
                    None => opened_control,
                };
                let row_palette = ink(palette, (has_focus || owns_picker) && !on_picker);
                let on_cursor_fill = has_focus && !on_picker;
                let error_palette = Palette {
                    error: if on_cursor_fill {
                        palette.cursor_text
                    } else {
                        palette.error
                    },
                    ..*palette
                };
                let lines_below: Vec<Element<'a, M>> = setting
                    .problem
                    .iter()
                    .map(|wrong| kit::error_line(wrong.clone(), &error_palette))
                    .chain(
                        setting
                            .warning
                            .iter()
                            .map(|caution| kit::warning_line(caution.clone(), palette)),
                    )
                    .chain(setting.below)
                    .collect();
                let toggle = setting.label_action.clone();
                let title = match setting.label_action {
                    Some(message) if setting.quiet_label => {
                        let quiet = Palette {
                            accent: row_palette.text,
                            ..row_palette
                        };
                        kit::text_link(setting.label.clone(), message, &quiet)
                    }
                    Some(message) => kit::text_link(setting.label.clone(), message, &row_palette),
                    None => kit::paragraph(setting.label.clone(), &row_palette),
                };
                let control_width = match (setting.layout, setting.list_indent) {
                    (RowLayout::Columns, _) => Length::FillPortion(COLUMNS_PORTION),
                    (_, Some(_)) => Length::Shrink,
                    (_, None) => {
                        Length::Fixed(setting.control_width.unwrap_or(size::CONTROL_WIDTH))
                    }
                };
                // A lead without a colour of its own (the arrow of a row that folds) follows the row.
                let lead_ink = row_palette.text;
                let inked_lead = setting.leading.map(|lead| {
                    let inked = container(lead).style(move |_| container::Style {
                        text_color: Some(lead_ink),
                        ..container::Style::default()
                    });
                    Element::from(inked)
                });
                let (matrix_lead, leading) = if matches!(
                    layout,
                    RowLayout::Matrix | RowLayout::SectionBar | RowLayout::FoldBar
                ) {
                    (inked_lead, None)
                } else {
                    (None, inked_lead)
                };
                let plain_row = match layout {
                    RowLayout::Card | RowLayout::CardHead => {
                        head_has_lead = setting.description.is_some();
                        let mut content = Row::new()
                            .spacing(spacing::M)
                            .align_y(alignment::Vertical::Center)
                            .push(row_control);
                        if let Some(hint) = setting.description {
                            content = content.push(kit::dim_line(hint, &row_palette));
                        }
                        let content_with_lines = with_lines_below(content.into(), lines_below);
                        if layout == RowLayout::Card {
                            row![
                                container(title).width(card::LABEL_WIDTH),
                                content_with_lines
                            ]
                            .spacing(spacing::M)
                            .align_y(alignment::Vertical::Center)
                            .into()
                        } else {
                            head_label = Some(title);
                            content_with_lines
                        }
                    }
                    RowLayout::CardItem | RowLayout::CardItemJoined => {
                        let mut item = Row::new()
                            .spacing(spacing::M)
                            .align_y(alignment::Vertical::Center)
                            .push(row_control)
                            .push(title);
                        if let Some(hint) = setting.description {
                            item = item.push(kit::dim_line(hint, &row_palette));
                        }
                        with_lines_below(item.into(), lines_below)
                    }
                    RowLayout::CardListed => with_lines_below(
                        row![container(title).width(Length::Fill), row_control]
                            .spacing(spacing::M)
                            .align_y(alignment::Vertical::Center)
                            .into(),
                        lines_below,
                    ),
                    RowLayout::CardAdd => {
                        let mut content = Row::new()
                            .spacing(spacing::M)
                            .align_y(alignment::Vertical::Center)
                            .push(row_control);
                        if let Some(hint) = setting.description {
                            content = content.push(kit::dim_line(hint, &row_palette));
                        }
                        with_lines_below(content.into(), lines_below)
                    }
                    RowLayout::CardForm => {
                        let mut left = iced::widget::column![title].spacing(spacing::XS / 2.0);
                        if let Some(help) = setting.description {
                            left = left.push(kit::dim(help, &row_palette));
                        }
                        let left_with_lines = lines_below
                            .into_iter()
                            .fold(left, |all, line| all.push(line));
                        row![
                            container(left_with_lines).width(Length::Fill),
                            container(row_control)
                                .width(control_width)
                                .align_x(alignment::Horizontal::Right),
                        ]
                        .spacing(spacing::XL)
                        .align_y(alignment::Vertical::Top)
                        .into()
                    }
                    RowLayout::Matrix => {
                        let purpose = setting
                            .description
                            .map(|text| kit::paragraph(text, &row_palette));
                        let middle = purpose.into_iter().chain(lines_below).collect();
                        matrix::matrix_row(matrix_lead, title, middle, row_control, palette)
                    }
                    RowLayout::CardDetail => {
                        let mut left = iced::widget::column![title].spacing(spacing::XS / 2.0);
                        if let Some(help) = setting.description {
                            left = left.push(kit::dim(help, &row_palette));
                        }
                        let left_with_lines = lines_below
                            .into_iter()
                            .fold(left, |all, line| all.push(line));
                        row![
                            container(left_with_lines).width(DETAIL_LABEL_WIDTH),
                            container(row_control).width(Length::Fill),
                        ]
                        .spacing(spacing::XL)
                        .align_y(alignment::Vertical::Top)
                        .into()
                    }
                    RowLayout::SectionBar | RowLayout::FoldBar => bar::section_bar_row(
                        matrix_lead,
                        setting.label,
                        bar::BarCaption {
                            summary: setting.description.unwrap_or_default(),
                            alert: setting.problem.clone(),
                        },
                        row_control,
                        toggle,
                        bar::BarLook {
                            capitals: layout == RowLayout::SectionBar,
                            focused: has_focus,
                        },
                        &row_palette,
                    ),
                    RowLayout::Line => bar::line_row(
                        title,
                        setting.description.unwrap_or_default(),
                        row_control,
                        lines_below,
                        &row_palette,
                    ),
                    RowLayout::RuledLine => iced::widget::column![
                        kit::divider(palette),
                        bar::line_row(
                            title,
                            setting.description.unwrap_or_default(),
                            row_control,
                            lines_below,
                            &row_palette,
                        ),
                    ]
                    .into(),
                    RowLayout::Heading => heading_row(
                        setting.label,
                        setting.description.unwrap_or_default(),
                        row_control,
                        &row_palette,
                    ),
                    RowLayout::Step => step::step_row(
                        setting.label,
                        setting.label_note,
                        setting.description,
                        lines_below,
                        row_control,
                        setting.locked,
                        &row_palette,
                    ),
                    RowLayout::Choice => {
                        step::choice_row(setting.label, setting.description, &row_palette)
                    }
                    RowLayout::Note => row![
                        container(step::dim_with_code(
                            &setting.description.unwrap_or_default(),
                            &row_palette
                        ))
                        .max_width(NOTE_MAX_WIDTH),
                        container(iced::widget::Space::new()).width(Length::Fill),
                        row_control,
                    ]
                    .spacing(spacing::XL)
                    .align_y(alignment::Vertical::Center)
                    .into(),
                    RowLayout::Intro => container(kit::dim_line(
                        setting.description.unwrap_or_default(),
                        &row_palette,
                    ))
                    .width(Length::Fill)
                    .clip(true)
                    .into(),
                    RowLayout::Bare => iced::widget::column![
                        container(row_control)
                            .width(Length::Fill)
                            .padding([spacing::XS, 0.0]),
                        kit::divider(palette),
                    ]
                    .into(),
                    RowLayout::Form | RowLayout::Columns => kit::form_row_titled(
                        title,
                        setting
                            .theme_name
                            .as_deref()
                            .or(setting.config_key.as_deref()),
                        setting.description.as_deref(),
                        lines_below,
                        row_control,
                        control_width,
                        &row_palette,
                    ),
                };
                let led_row = match leading {
                    Some(lead) => {
                        iced::widget::row![lead, container(plain_row).width(Length::Fill)]
                            .spacing(spacing::M)
                            .align_y(if layout == RowLayout::Step {
                                alignment::Vertical::Top
                            } else {
                                alignment::Vertical::Center
                            })
                            .into()
                    }
                    None => plain_row,
                };
                let form_row = match setting.list_indent.filter(|indent| *indent > 0.0) {
                    Some(indent) => container(led_row)
                        .padding(Padding {
                            left: indent,
                            ..Padding::ZERO
                        })
                        .into(),
                    None => led_row,
                };
                let row = framed_row(
                    form_row,
                    (has_focus, owns_picker),
                    on_picker,
                    is_marked,
                    palette,
                );
                let press = number.and_then(|at| on_focus(at, None));
                let menu = number.and_then(on_menu);
                let element = if press.is_none() && menu.is_none() {
                    row
                } else {
                    let mut area = iced::widget::mouse_area(row);
                    if let Some(message) = press {
                        area = area.on_press(message);
                    }
                    if let Some(message) = menu {
                        area = area.on_right_press(message);
                    }
                    area.into()
                };
                Built::new(layout, continues, head_label, head_has_lead, element)
            })
            .collect();
        if built.iter().any(Built::is_card) {
            sections.push(card_group(&group.title, built, palette));
            first = false;
            continue;
        }
        let rows: Vec<Element<'a, M>> = built.into_iter().map(Built::into_element).collect();
        if rows.is_empty() && group.intro.is_none() {
            continue;
        }
        let mut content = Column::with_children(rows);
        if let Some(name) = step::boxed_name(&group.title) {
            sections.push(
                container(step::boxed(name, group.intro, content, palette))
                    .padding(Padding {
                        top: spacing::M,
                        ..Padding::ZERO
                    })
                    .into(),
            );
            first = false;
            continue;
        }
        if let Some(intro) = group.intro {
            content = Column::new()
                .push(kit::dim(intro, palette))
                .push(content)
                .spacing(spacing::XS);
        }
        // A group without a title would only repeat its row's label.
        if group.title.is_empty() {
            let room_above = match (has_heading_row, first) {
                (true, true) => 0.0,
                (true, false) => spacing::SECTION_LEAD,
                (false, _) => spacing::M,
            };
            sections.push(
                container(content)
                    .padding(Padding {
                        top: room_above,
                        ..Padding::ZERO
                    })
                    .into(),
            );
            first = false;
            continue;
        }
        sections.push(if first && has_heading_row {
            // The page description is above: the title keeps its distance from it.
            container(kit::first_section(&group.title, content, palette))
                .padding(Padding {
                    top: spacing::M,
                    ..Padding::ZERO
                })
                .into()
        } else if first {
            container(kit::first_section(&group.title, content, palette))
                .padding(Padding {
                    top: spacing::M,
                    ..Padding::ZERO
                })
                .into()
        } else {
            kit::section(&group.title, content, palette)
        });
        first = false;
    }
    sections
}

/// The look of a row around its content: the cursor fill, the outline of an open picker or of a
/// marked row, or nothing.
fn framed_row<'a, M: 'a>(
    form_row: Element<'a, M>,
    (has_focus, owns_picker): (bool, bool),
    on_picker: bool,
    is_marked: bool,
    palette: &Palette,
) -> Element<'a, M> {
    if has_focus && on_picker {
        container(form_row)
            .id(crate::row_scroll::FOCUSED_ROW_ID)
            .padding([0.0, spacing::XS])
            .style(theme::marked_setting(palette))
            .into()
    } else if has_focus {
        // Like the mark: drawn over the content, which keeps clear.
        container(form_row)
            .id(crate::row_scroll::FOCUSED_ROW_ID)
            .padding([0.0, spacing::XS])
            .style(theme::focused_setting(palette))
            .into()
    } else if owns_picker {
        container(form_row)
            .padding([0.0, spacing::XS])
            .style(theme::focused_setting(palette))
            .into()
    } else if is_marked {
        container(form_row)
            .padding([0.0, spacing::XS])
            .style(theme::marked_setting(palette))
            .into()
    } else {
        container(form_row).padding([0.0, spacing::XS]).into()
    }
}
