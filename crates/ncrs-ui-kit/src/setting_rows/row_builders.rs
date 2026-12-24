//! The builders of a [`SettingRow`]: the rows of lists, with their buttons, leading marks and
//! the keys the keyboard answers.

use super::*;
use crate::layout::SETTINGS_WIDE_CONTROL_WIDTH;
use crate::list_kit::segmented_marked;
use iced::widget::Space;

impl<'a, M: Clone + 'a> SettingRow<'a, M> {
    /// The row for the messages of the page around.
    pub fn map<N: Clone + 'a>(self, wrap: impl Fn(M) -> N + Clone + 'a) -> SettingRow<'a, N> {
        SettingRow {
            key: self.key.map(|key| key.map(&wrap)),
            label: self.label,
            theme_name: self.theme_name,
            config_key: self.config_key,
            search_key: self.search_key,
            description: self.description,
            problem: self.problem,
            warning: self.warning,
            control: self.control.map(wrap.clone()),
            below: self.below.map(|element| element.map(wrap.clone())),
            in_command_list: self.in_command_list,
            control_width: self.control_width,
            list_indent: self.list_indent,
            marked_controls: self
                .marked_controls
                .into_iter()
                .map(|control| control.map(wrap.clone()))
                .collect(),
            marked_sides: self
                .marked_sides
                .map(|(lead, below)| (lead.map(wrap.clone()), below.map(wrap.clone()))),
            leading: self.leading.map(|lead| lead.map(wrap.clone())),
            label_action: self.label_action.map(&wrap),
            label_note: self.label_note,
            locked: self.locked,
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
            search_key: None,
            description,
            problem: None,
            warning: None,
            control,
            below: None,
            control_width: Some(SETTINGS_WIDE_CONTROL_WIDTH),
            in_command_list: false,
            list_indent: None,
            marked_controls: Vec::new(),
            marked_sides: None,
            leading: None,
            label_action: None,
            label_note: None,
            locked: false,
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

    /// A row of a list whose actions the keyboard reaches one by one. A row
    /// with no button on gets no key.
    pub fn listed_buttons(
        label: String,
        description: Option<String>,
        status: Option<String>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let lead = |colors: &Palette| {
            let shown = status.clone()?;
            Some(status_text(shown, colors.dim_text))
        };
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, Space::new().into())
        }
        .buttoned(lead, buttons, palette)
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
            let colors = on_cursor(palette, marked.is_some());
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
        let arrow_and_lead = Row::new()
            .push(fold_arrow(open))
            .push(lead)
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        let build = |marked| button_row_after(1, None, &buttons, marked, palette);
        let mut presses = vec![on_toggle.clone()];
        presses.extend(pressable(&buttons));
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, build(None))
        }
        .with_buttons(presses, build)
        .with_leading(arrow_and_lead.into())
        .with_label_action(on_toggle)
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
        Self {
            list_indent: Some(0.0),
            ..Self::text(label, description, Space::new().into())
        }
        .buttoned(
            |_| Some(container(field()).width(size::FIELD_WIDE).into()),
            buttons,
            palette,
        )
    }

    /// The row under a list, with its buttons reachable by keyboard.
    pub fn adding_buttons(
        empty: Option<String>,
        problem: Option<String>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let only_text = buttons.is_empty();
        let mut built = Self {
            problem,
            list_indent: Some(0.0),
            ..Self::text(String::new(), empty, Space::new().into())
        }
        .buttoned(|_| None, buttons, palette);
        if only_text {
            // No button: the line is a note under the list, not a form row with an empty title.
            built.layout = RowLayout::Note;
        }
        built
    }

    /// The control of the row is `buttons`, with what `lead` draws before them. A row with a
    /// button comes from here: `lead` gets the colours of the cursor row while the keyboard is on
    /// it, and the button Enter presses is filled. Without a button that is on the row has no key.
    pub fn buttoned(
        self,
        lead: impl Fn(&Palette) -> Option<Element<'a, M>>,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let build = |marked: Option<usize>| {
            let colors = on_cursor(palette, marked.is_some());
            button_row(lead(&colors), &buttons, marked, palette)
        };
        Self {
            control: build(None),
            ..self
        }
        .with_buttons(pressable(&buttons), build)
    }

    /// The control of the row is a tick box that Enter and Space press, with the words `after`
    /// draws behind it in the colours it gets.
    pub fn ticked(
        self,
        on: bool,
        on_press: M,
        after: impl Fn(&Palette) -> Option<Element<'a, M>>,
        palette: &Palette,
    ) -> Self {
        self.pressed_as(on_press.clone(), |on_cursor_row| {
            let colors = on_cursor(palette, on_cursor_row);
            tick(on, on_press.clone(), after(&colors), on_cursor_row, palette)
        })
    }

    /// [`Self::ticked`] with the word "on" or "off" behind the box.
    pub fn switched(self, on: bool, on_press: M, lang: Language, palette: &Palette) -> Self {
        self.pressed_as(on_press.clone(), |on_cursor_row| {
            switch_on_row(on, on_press.clone(), lang, on_cursor_row, palette)
        })
    }

    /// One segment for each of `options`; Left and Right send what the segment beside the
    /// `selected` one sends.
    pub fn segments(self, options: &[(&str, M)], selected: usize, palette: &Palette) -> Self {
        let messages: Vec<M> = options.iter().map(|(_, press)| press.clone()).collect();
        let on_row: Vec<(&str, Option<M>)> = options
            .iter()
            .map(|(name, press)| (*name, Some(press.clone())))
            .collect();
        Self {
            control: kit::segmented(options, selected, true, palette),
            marked_controls: vec![segmented_marked(&on_row, selected, None, true, palette)],
            key: RowKey::choice(&messages, selected),
            ..self
        }
    }

    /// Enter and Space send `on_press`; `build` draws the control, told whether the row has the
    /// cursor.
    pub fn pressed_as(self, on_press: M, build: impl Fn(bool) -> Element<'a, M>) -> Self {
        Self {
            control: build(false),
            marked_controls: vec![build(true)],
            key: Some(RowKey::Press(on_press)),
            ..self
        }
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

    /// A bare row without buttons: `build` draws it in the colours it gets, once as it is and
    /// once in the selection's colours for the cursor row.
    pub fn drawn_by(self, build: impl Fn(&Palette) -> Element<'a, M>, palette: &Palette) -> Self {
        Self {
            control: build(palette),
            marked_controls: vec![build(&on_cursor(palette, true))],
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
