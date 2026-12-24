//! A list of files on a settings page, in groups that fold: the head of a group, the sentence
//! under it and one line per file whose columns stand in line over all groups. Space marks a
//! file (tinted like a tagged file of the file list), Enter presses it.

use iced::widget::{container, row, Space};
use iced::{alignment, Element, Length};

use super::{button_row, on_cursor, status_text, RowButton, RowKey, RowLayout, SettingRow};
use crate::kit::{self, Tone};
use crate::palette::Palette;
use crate::theme::spacing;

const SINCE_WIDTH: f32 = 110.0;
const TRIES_WIDTH: f32 = 90.0;
/// The room of the arrow or the star before a name.
const MARK_WIDTH: f32 = 16.0;
/// The name and the folder share the width that is left in this proportion.
const NAME_PORTION: u16 = 5;
const FOLDER_PORTION: u16 = 5;
const MARK: &str = "\u{2605}";
const SUMMARY_MARK: &str = "!";

/// What one line of the list shows.
#[derive(Debug, Clone)]
pub struct FileLine {
    pub name: String,
    pub folder: String,
    pub since: String,
    pub tries: String,
    /// The user marked the file with Space.
    pub marked: bool,
}

/// The head of a group: its title, how many files it holds and an optional button for the whole
/// group; `toggle`, `open` and `close` are what the keyboard and a click on the title send.
#[derive(Debug)]
pub struct FileGroupHead<M> {
    pub is_open: bool,
    pub title: String,
    pub count: String,
    pub button: Option<(String, M)>,
    pub toggle: M,
    pub open: M,
    pub close: M,
}

fn columns<'a, M: Clone + 'a>(
    lead: Element<'a, M>,
    name: Element<'a, M>,
    folder: Element<'a, M>,
    since: Element<'a, M>,
    tries: Element<'a, M>,
) -> Element<'a, M> {
    row![
        container(lead).width(MARK_WIDTH),
        container(name).width(Length::FillPortion(NAME_PORTION)),
        container(folder).width(Length::FillPortion(FOLDER_PORTION)),
        container(since)
            .width(SINCE_WIDTH)
            .align_x(alignment::Horizontal::Right),
        container(tries)
            .width(TRIES_WIDTH)
            .align_x(alignment::Horizontal::Right),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn line_element<'a, M: Clone + 'a>(
    line: &FileLine,
    palette: &Palette,
    on_cursor_row: bool,
) -> Element<'a, M> {
    let (name_color, mark_color) = if on_cursor_row {
        (palette.cursor_text, palette.cursor_text)
    } else if line.marked {
        (palette.tagged_text, palette.tagged_mark)
    } else {
        (palette.text, palette.text)
    };
    let lead = if line.marked {
        status_text(MARK.to_owned(), mark_color)
    } else {
        Space::new().into()
    };
    columns(
        lead,
        status_text(line.name.clone(), name_color),
        status_text(line.folder.clone(), palette.dim_text),
        status_text(line.since.clone(), palette.dim_text),
        status_text(line.tries.clone(), palette.dim_text),
    )
}

impl<'a, M: Clone + 'a> SettingRow<'a, M> {
    /// The line above the list: a red mark, what it holds (`counted`) and in dim what more there
    /// is to say (`rest`), and one button for all of it at the right.
    pub fn file_summary(
        counted: String,
        rest: String,
        button: Option<(String, M)>,
        palette: &Palette,
    ) -> Self {
        let line = |on_cursor_row: bool| -> Element<'a, M> {
            let colors = on_cursor(palette, on_cursor_row);
            let words = iced::widget::rich_text::<(), M, iced::Theme, iced::Renderer>([
                iced::widget::span(counted.clone()).color(colors.text),
                iced::widget::span(rest.clone()).color(colors.dim_text),
            ])
            .size(crate::theme::font_size::BODY)
            .wrapping(iced::widget::text::Wrapping::Word);
            let read_all = button.as_ref().map(|(label, message)| {
                RowButton::new(label.clone(), Some(message.clone()), Tone::Secondary)
            });
            iced::widget::Row::new()
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
                .push(status_text(SUMMARY_MARK.to_owned(), colors.error))
                .push(container(words).width(Length::Fill))
                .extend(
                    read_all
                        .map(|all| button_row(None, &[all], on_cursor_row.then_some(0), palette)),
                )
                .into()
        };
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(0.0),
            key: button
                .as_ref()
                .map(|(_, message)| RowKey::Press(message.clone())),
            marked_controls: vec![line(true)],
            ..Self::text(String::new(), None, line(false))
        }
    }

    /// The titles of the columns of [`Self::file_line`], above the first group.
    pub fn file_list_head(names: [String; 4], palette: &Palette) -> Self {
        let [name, folder, since, tries] = names;
        let shown = |content: String| kit::dim_line(content, palette);
        Self {
            list_indent: Some(0.0),
            layout: RowLayout::Bare,
            ..Self::text(
                String::new(),
                None,
                columns(
                    Space::new().into(),
                    shown(name),
                    shown(folder),
                    shown(since),
                    shown(tries),
                ),
            )
        }
    }

    /// The head of a group of files: the arrow, the title as a link, the count and the button of
    /// the group. Left closes the group, Right opens it, Enter and Space fold it.
    pub fn file_group_head(head: FileGroupHead<M>, palette: &Palette) -> Self {
        let FileGroupHead {
            is_open,
            title,
            count,
            button,
            toggle,
            open,
            close,
        } = head;
        let arrow = if is_open { "\u{25be}" } else { "\u{25b8}" };
        let build = |colors: &Palette| -> Element<'a, M> {
            let quiet = Palette {
                border: colors.text,
                ..*colors
            };
            let mut line = iced::widget::Row::new()
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
                .push(status_text(arrow.to_owned(), colors.text))
                .push(kit::text_link(title.clone(), toggle.clone(), &quiet))
                .push(kit::dim_line(count.clone(), colors))
                .push(container(Space::new()).width(Length::Fill));
            if let Some((label, message)) = &button {
                line = line.push(kit::button(
                    label,
                    Some(message.clone()),
                    Tone::Secondary,
                    colors,
                ));
            }
            line.into()
        };
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(0.0),
            key: Some(RowKey::Fold {
                is_open,
                press: toggle.clone(),
                open,
                close,
            }),
            ..Self::text(String::new(), None, build(palette))
        }
        .drawn_by(build, palette)
    }

    /// The sentences under the head of a group: what happened, and in grey what to do about it.
    pub fn file_group_note(sentence: String, next_step: Option<String>, palette: &Palette) -> Self {
        let mut lines =
            iced::widget::column![kit::paragraph(sentence, palette)].spacing(spacing::XS);
        if let Some(step) = next_step {
            lines = lines.push(kit::dim(step, palette));
        }
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(0.0),
            ..Self::text(String::new(), None, lines.into())
        }
    }

    /// A file of the list: Enter presses it, Space marks it.
    pub fn file_line(line: FileLine, press: M, mark: M, palette: &Palette) -> Self {
        let build =
            |colors: &Palette, on_cursor_row: bool| line_element(&line, colors, on_cursor_row);
        Self {
            layout: RowLayout::Bare,
            list_indent: Some(0.0),
            key: Some(RowKey::Marking { press, mark }),
            control: build(palette, false),
            marked_controls: vec![build(&on_cursor(palette, true), true)],
            ..Self::text(String::new(), None, Space::new().into())
        }
    }
}
