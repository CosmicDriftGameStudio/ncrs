//! The rows of a settings page and the sections they sit in: a title, a
//! description and a control on the right, one under the other. Lists of
//! things (folders, rules, tags) use the same rows, with their actions in the
//! row and the "add" button in a row of its own under the list.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Column, Row};
use iced::{alignment, Color, Element, Length, Padding};

use crate::kit::{self, Check, Tone};
use crate::layout::SETTINGS_WIDE_CONTROL_WIDTH;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use ncrs_i18n::{Language, Msg};

mod card;
mod row_button;
mod rule_row;
pub use card::TITLE_SEPARATOR;
use card::{card_group, with_lines_below, Built};
pub use card::{card_title, LABEL_WIDTH};
pub use row_button::{button_row, pressable, RowButton, RowFocus, RowKey};
pub use rule_row::{RuleCells, RuleStageCell};

/// How much of the cursor ink a hint keeps on the cursor fill.
const HINT_ON_CURSOR_ALPHA: f32 = 0.7;

/// The label of a row of columns gets one part of the width, the rest this many.
const COLUMNS_PORTION: u16 = 4;

/// How wide a [`RowLayout::Note`] runs before it wraps.
const NOTE_MAX_WIDTH: f32 = 600.0;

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
    /// The buttons under the list of a card.
    CardAdd,
    /// A form row inside a card: label and description at the left, the control at the
    /// right, both starting at the top so a tall control does not push the label down.
    CardForm,
}

impl RowLayout {
    fn is_card(self) -> bool {
        matches!(
            self,
            Self::Card
                | Self::CardHead
                | Self::CardItem
                | Self::CardItemJoined
                | Self::CardListed
                | Self::CardAdd
                | Self::CardForm
        )
    }
}

pub struct SettingRow<'a, M> {
    /// Set by the page that builds the row; see [`RowKey`].
    pub key: Option<RowKey<M>>,
    pub label: String,
    /// The Futurama name, from a `Msg`; the only name the command list takes.
    pub theme_name: Option<String>,
    /// The key in the config or theme file, shown where the theme name is but
    /// never offered to the command list.
    pub config_key: Option<String>,
    pub description: Option<String>,
    /// What is wrong with the value, under the description.
    pub problem: Option<String>,
    /// A caution under the description, not an error.
    pub warning: Option<String>,
    pub control: Element<'a, M>,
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

impl<M> std::fmt::Debug for SettingRow<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingRow")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for Group<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Group")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl<'a, M: Clone + 'a> SettingRow<'a, M> {
    /// The row for the messages of the page around.
    pub fn map<N: Clone + 'a>(self, wrap: impl Fn(M) -> N + Clone + 'a) -> SettingRow<'a, N> {
        SettingRow {
            key: self.key.map(|key| key.map(&wrap)),
            label: self.label,
            theme_name: self.theme_name,
            config_key: self.config_key,
            description: self.description,
            problem: self.problem,
            warning: self.warning,
            control: self.control.map(wrap.clone()),
            in_command_list: self.in_command_list,
            control_width: self.control_width,
            list_indent: self.list_indent,
            marked_controls: self
                .marked_controls
                .into_iter()
                .map(|control| control.map(wrap.clone()))
                .collect(),
            leading: self.leading.map(|lead| lead.map(wrap.clone())),
            label_action: self.label_action.map(&wrap),
            quiet_label: self.quiet_label,
            layout: self.layout,
        }
    }

    /// A row whose texts are worded already. It shows state or the user's own
    /// data, so the command list does not take it.
    pub fn text(label: String, description: Option<String>, control: Element<'a, M>) -> Self {
        Self {
            key: None,
            label,
            theme_name: None,
            config_key: None,
            description,
            problem: None,
            warning: None,
            control,
            control_width: Some(SETTINGS_WIDE_CONTROL_WIDTH),
            in_command_list: false,
            list_indent: None,
            marked_controls: Vec::new(),
            leading: None,
            label_action: None,
            quiet_label: false,
            layout: RowLayout::Form,
        }
    }

    /// The label becomes a link that sends `message`.
    pub fn with_label_action(self, message: M) -> Self {
        Self {
            label_action: Some(message),
            ..self
        }
    }

    fn with_quiet_label(self) -> Self {
        Self {
            quiet_label: true,
            ..self
        }
    }

    /// A row of a list whose actions the keyboard reaches one by one. A row
    /// with no button on gets no key.
    pub fn listed_buttons(
        label: String,
        description: Option<String>,
        status: Option<String>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let build = |marked| {
            let leading = status
                .clone()
                .map(|shown| status_text(shown, palette.dim_text));
            button_row(leading, &buttons, marked, palette)
        };
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, build(None))
        }
        .with_buttons(pressable(&buttons), build)
    }

    /// A listed row with a column of its own between the label and the
    /// actions; `middle` draws it, in the colours it gets, each time the row
    /// is built.
    pub fn listed_columns(
        label: String,
        description: Option<String>,
        middle: impl Fn(&Palette) -> Element<'a, M>,
        status: Option<String>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let build = |marked: Option<usize>| {
            let colors = ink(palette, marked.is_some());
            let leading = status
                .clone()
                .map(|shown| status_text(shown, colors.dim_text));
            row![
                container(middle(&colors)).width(Length::Fill),
                button_row(leading, &buttons, marked, palette),
            ]
            .spacing(spacing::L)
            .align_y(alignment::Vertical::Center)
            .into()
        };
        Self {
            list_indent: Some(0.0),
            layout: RowLayout::Columns,
            ..Self::text(label, description, build(None))
        }
        .with_buttons(pressable(&buttons), build)
    }

    /// The head of a group of rows that folds (a target and its rules): the
    /// arrow, `lead` (its chip), the name as a link, `description` under it and
    /// the buttons. Folding is the first thing Enter does on the row and what a
    /// click on the name does; the arrow itself only shows the state.
    pub fn folding_head(
        open: bool,
        lead: Element<'a, M>,
        label: String,
        description: Option<String>,
        on_toggle: M,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let arrow = if open { "▾" } else { "▸" };
        let arrow_and_lead = Row::new()
            .push(status_text(arrow.to_owned(), palette.text))
            .push(lead)
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        let build = |marked: Option<usize>| {
            let marked_button = marked.and_then(|at| at.checked_sub(1));
            button_row(None, &buttons, marked_button, palette)
        };
        let mut presses = vec![on_toggle.clone()];
        presses.extend(pressable(&buttons));
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, build(None))
        }
        .with_buttons(presses, build)
        .with_leading(arrow_and_lead.into())
        .with_label_action(on_toggle)
        .with_quiet_label()
    }

    /// A listed row with an input field before its buttons; `field` draws the
    /// field each time the row is built.
    pub fn listed_field_buttons(
        label: String,
        description: Option<String>,
        field: impl Fn() -> Element<'a, M>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let build = |marked| {
            let boxed = container(field()).width(size::FIELD_WIDE).into();
            button_row(Some(boxed), &buttons, marked, palette)
        };
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, build(None))
        }
        .with_buttons(pressable(&buttons), build)
    }

    /// The row under a list, with its buttons reachable by keyboard.
    pub fn adding_buttons(
        empty: Option<String>,
        problem: Option<String>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let build = |marked| button_row(None, &buttons, marked, palette);
        let only_text = buttons.is_empty();
        let mut built = Self {
            problem,
            list_indent: Some(0.0),
            ..Self::text(String::new(), empty, build(None))
        }
        .with_buttons(pressable(&buttons), build);
        if only_text {
            // No button: the line is a note under the list, not a form row with an empty title.
            built.layout = RowLayout::Note;
        }
        built
    }

    /// The keys of `messages` go with the control `build` draws; `build`
    /// marks the button the keyboard is on.
    pub fn with_buttons(
        self,
        messages: Vec<M>,
        build: impl Fn(Option<usize>) -> Element<'a, M>,
    ) -> Self {
        if messages.is_empty() {
            return self;
        }
        Self {
            control: build(None),
            marked_controls: (0..messages.len()).map(|at| build(Some(at))).collect(),
            key: Some(RowKey::Buttons(messages)),
            ..self
        }
    }

    /// `lead` stands at the left of the row, before its label.
    pub fn with_leading(self, lead: Element<'a, M>) -> Self {
        Self {
            leading: Some(lead),
            ..self
        }
    }

    /// The row answers the keyboard as `key` says.
    pub fn keyed(self, key: RowKey<M>) -> Self {
        Self {
            key: Some(key),
            ..self
        }
    }

    /// Like [`Self::keyed`], for a key that may not exist.
    pub fn keyed_maybe(self, key: Option<RowKey<M>>) -> Self {
        match key {
            Some(row_key) => self.keyed(row_key),
            None => self,
        }
    }

    /// A row of a list set in under the row above it, for the members of a
    /// group.
    pub fn indented(self) -> Self {
        Self {
            list_indent: Some(spacing::L),
            ..self
        }
    }

    /// A row of a list: its name, where it is or what it says, and the
    /// actions on it at the right. `status` is dimmed beside the actions.
    pub fn listed(
        label: String,
        description: Option<String>,
        status: Option<String>,
        actions: Vec<Element<'a, M>>,
        palette: &Palette,
    ) -> Self {
        let mut control = Row::new()
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        if let Some(shown) = status {
            control = control.push(status_text(shown, palette.dim_text));
        }
        let with_actions = actions
            .into_iter()
            .fold(control, |controls, action| controls.push(action));
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, with_actions.into())
        }
    }

    /// The row under a list: the buttons that add to it, and `empty` when
    /// the list has nothing yet.
    pub fn adding(
        empty: Option<String>,
        problem: Option<String>,
        buttons: Vec<Element<'a, M>>,
    ) -> Self {
        Self {
            problem,
            list_indent: Some(0.0),
            ..Self::text(
                String::new(),
                empty,
                Row::with_children(buttons)
                    .spacing(spacing::M)
                    .align_y(alignment::Vertical::Center)
                    .into(),
            )
        }
    }
}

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
        description: note.map(|msg| lang.text(msg).to_owned()),
        problem: None,
        warning: None,
        control,
        control_width: None,
        in_command_list: true,
        list_indent: None,
        marked_controls: Vec::new(),
        leading: None,
        label_action: None,
        quiet_label: false,
        layout: RowLayout::Form,
    }
}

/// The colours of a row. On the cursor fill the text takes the cursor's ink,
/// the hint a fainter one of it.
fn ink(palette: &Palette, has_focus: bool) -> Palette {
    if !has_focus {
        return *palette;
    }
    Palette {
        text: palette.cursor_text,
        dim_text: palette.cursor_text.scale_alpha(HINT_ON_CURSOR_ALPHA),
        accent: palette.cursor_text,
        ..*palette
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
    let focused = focus.map(|at| at.row);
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
                let lines_below: Vec<Element<'a, M>> = setting
                    .problem
                    .iter()
                    .map(|wrong| kit::error_line(wrong.clone(), palette))
                    .chain(
                        setting
                            .warning
                            .iter()
                            .map(|caution| kit::warning_line(caution.clone(), palette)),
                    )
                    .collect();
                let row_palette = ink(palette, has_focus);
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
                    RowLayout::Heading => heading_row(
                        setting.label,
                        setting.description.unwrap_or_default(),
                        row_control,
                        &row_palette,
                    ),
                    RowLayout::Note => row![
                        container(kit::dim(
                            setting.description.unwrap_or_default(),
                            &row_palette
                        ))
                        .max_width(NOTE_MAX_WIDTH),
                        container(iced::widget::Space::new()).width(Length::Fill),
                        row_control,
                    ]
                    .spacing(spacing::XL)
                    .align_y(alignment::Vertical::Center)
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
                let led_row = match setting.leading {
                    Some(lead) => {
                        iced::widget::row![lead, container(plain_row).width(Length::Fill)]
                            .spacing(spacing::M)
                            .align_y(alignment::Vertical::Center)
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
                let row: Element<'a, M> = if has_focus {
                    // Like the mark: drawn over the content, which keeps clear.
                    container(form_row)
                        .id(crate::row_scroll::FOCUSED_ROW_ID)
                        .padding([0.0, spacing::XS])
                        .style(theme::focused_setting(palette))
                        .into()
                } else if is_marked {
                    // The outline is drawn over the content, so the row keeps
                    // its text and controls clear of it.
                    container(form_row)
                        .padding([0.0, spacing::XS])
                        .style(theme::marked_setting(palette))
                        .into()
                } else {
                    form_row
                };
                let element = match number.and_then(|at| on_focus(at, None)) {
                    Some(message) => iced::widget::mouse_area(row).on_press(message).into(),
                    None => row,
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
