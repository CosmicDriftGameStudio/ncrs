//! The list of the activity page: the group "Wartet auf dich", the day heads with their key, the
//! one-line run and the dialog before a file that stayed goes back anyway.

use iced::widget::text::Wrapping;
use iced::widget::{mouse_area, row, text, Space};
use iced::{alignment, Element, Length, Size};
use ncrs_i18n::{Language, Msg};

use crate::activity_rows::{state_chip, ChipTone};
use crate::confirm::focus_ring;
use crate::frame::{self, DialogSize, Frame, KeyHints};
use crate::kit::{self, Tone};
use crate::palette::Palette;
use crate::setting_rows::{
    button_row, on_cursor, pressable, RowButton, RowKey, RowLayout, SettingRow,
};
use crate::theme::{font_size, spacing};

/// What a line of "Wartet auf dich" is marked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitMark {
    /// A question to the user: "?".
    Question,
    /// Something that waits in the plan: a dot.
    Plan,
    /// Something that is wrong: "!".
    Trouble,
}

impl WaitMark {
    fn glyph(self) -> &'static str {
        match self {
            Self::Question => "?",
            Self::Plan => "\u{25cf}",
            Self::Trouble => "!",
        }
    }

    fn ink(self, palette: &Palette) -> iced::Color {
        match self {
            Self::Question | Self::Plan => palette.primary_button().0,
            Self::Trouble => palette.error,
        }
    }
}

/// One line of "Wartet auf dich": the mark, what waits with a dim addition, and one button.
#[derive(Debug)]
pub struct WaitRow<M> {
    pub mark: WaitMark,
    pub text: String,
    pub extra: Option<String>,
    pub button: RowButton<M>,
}

fn dim_line<'a, M: 'a>(content: impl Into<String>, palette: &Palette) -> Element<'a, M> {
    text(content.into())
        .size(font_size::BODY)
        .color(palette.dim_text)
        .wrapping(Wrapping::None)
        .into()
}

fn line<'a, M: 'a>(content: impl Into<String>, palette: &Palette) -> Element<'a, M> {
    text(content.into())
        .size(font_size::BODY)
        .color(palette.text)
        .wrapping(Wrapping::None)
        .into()
}

pub fn wait_row<'a, M: Clone + 'a>(wait: WaitRow<M>, palette: &Palette) -> SettingRow<'a, M> {
    let presses = pressable(std::slice::from_ref(&wait.button));
    let label = wait.text.clone();
    let build = |marked: Option<usize>| {
        let colors = on_cursor(palette, marked.is_some());
        let mut cells = row![
            text(wait.mark.glyph())
                .size(font_size::BODY)
                .color(if marked.is_some() {
                    colors.text
                } else {
                    wait.mark.ink(palette)
                })
                .width(spacing::XL),
            line(wait.text.clone(), &colors),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        if let Some(extra) = &wait.extra {
            cells = cells.push(dim_line(extra.clone(), &colors));
        }
        cells
            .push(Space::new().width(Length::Fill))
            .push(button_row(
                None,
                std::slice::from_ref(&wait.button),
                marked,
                palette,
            ))
            .into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(label, wait.extra.clone(), build(None))
    }
    .with_buttons(presses, build)
}

/// A run in one line: time, kind, mark, where from, how much. The detail pane has the rest.
#[derive(Debug)]
pub struct CompactRun<M> {
    pub time: String,
    pub kind: String,
    pub chip: Option<(String, ChipTone)>,
    pub origin: String,
    pub count: String,
    /// The row is the one the detail pane shows; its key selects it.
    pub on_select: M,
}

const TIME_COLUMN: f32 = 52.0;
const KIND_COLUMN: f32 = 220.0;
const CHIP_COLUMN: f32 = 100.0;

pub fn compact_run_row<'a, M: Clone + 'a>(
    run: CompactRun<M>,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let cells = |colors: &Palette| -> Element<'a, M> {
        let chip: Element<'a, M> = match &run.chip {
            Some((word, tone)) => state_chip(word, *tone, colors),
            None => Space::new().into(),
        };
        row![
            iced::widget::container(dim_line(run.time.clone(), colors)).width(TIME_COLUMN),
            iced::widget::container(line(run.kind.clone(), colors)).width(KIND_COLUMN),
            iced::widget::container(chip).width(CHIP_COLUMN),
            iced::widget::container(line(run.origin.clone(), colors)).width(Length::Fill),
            dim_line(run.count.clone(), colors),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(spacing::XL),
        ..SettingRow::text(
            format!("{} {} {}", run.time, run.kind, run.origin),
            None,
            Space::new().into(),
        )
    }
    .drawn_by(cells, palette)
    .keyed(RowKey::Press(run.on_select))
}

/// The head of a day: arrow, the day, how many runs, and the key that folds it at the right.
#[derive(Debug)]
pub struct DayHead<M> {
    pub is_open: bool,
    pub title: String,
    pub date: String,
    pub detail: String,
    /// "zu" when open, "auf" when shut: what the arrow key does. None where nothing folds.
    pub key_word: Option<String>,
    pub on_press: M,
}

pub fn day_head_row<'a, M: Clone + 'a>(head: DayHead<M>, palette: &Palette) -> SettingRow<'a, M> {
    let arrow = if head.is_open { "\u{25be}" } else { "\u{25b8}" };
    let key = if head.is_open { "\u{2190}" } else { "\u{2192}" };
    let on_press = head.on_press;
    let cells = |colors: &Palette| -> Element<'a, M> {
        let fold_key = head.key_word.clone().map(|word| {
            row![kit::key_cap(key, colors), dim_line(word, colors)]
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
        });
        mouse_area(
            row![
                dim_line(arrow, colors),
                text(head.title.clone())
                    .size(font_size::BODY)
                    .font(crate::APP_FONT_BOLD)
                    .color(colors.text)
                    .wrapping(Wrapping::None),
                dim_line(head.date.clone(), colors),
                dim_line(head.detail.clone(), colors),
                Space::new().width(Length::Fill),
                fold_key,
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        )
        .on_press(on_press.clone())
        .into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(
            head.title.clone(),
            Some(head.date.clone()),
            Space::new().into(),
        )
    }
    .drawn_by(cells, palette)
    .keyed(RowKey::Press(on_press.clone()))
}

/// What the dialog before a file that stayed goes back anyway says and sends.
#[derive(Debug, Clone)]
pub struct PutBackDialog<M> {
    pub name: String,
    pub folder: String,
    /// Size and time of the file that would go back, already worded.
    pub restored: String,
    /// Size and time of the file that lies there, already worded.
    pub existing: String,
    pub existing_is_newer: bool,
    /// The name beside the other one: "Name (2).pdf".
    pub beside_name: String,
    pub on_cancel: M,
    pub on_beside: M,
    pub on_replace: M,
    /// The button that has the keys: 0 cancels, 1 puts it beside the other, 2 replaces it.
    pub focused: usize,
}

pub fn put_back_dialog<'a, M: Clone + 'a>(
    dialog: PutBackDialog<M>,
    lang: Language,
    palette: &Palette,
    window: Size,
) -> Element<'a, M> {
    let size = DialogSize::Large;
    let fact = |label: Msg, value: String, newer: bool| {
        let mut cells = row![
            iced::widget::container(dim_line(lang.text(label), palette))
                .width(Length::Fixed(120.0)),
            line(value, palette),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        if newer {
            cells = cells.push(state_chip(
                lang.text(Msg::ActivityPutBackNewer),
                ChipTone::Plain,
                palette,
            ));
        }
        cells
    };
    let intro = kit::paragraph(
        lang.text(Msg::ActivityPutBackIntro)
            .replace("{folder}", &dialog.folder)
            .replace("{name}", &dialog.name),
        palette,
    );
    let body = iced::widget::column![
        intro,
        fact(Msg::ActivityPutBackRestored, dialog.restored, false),
        fact(
            Msg::ActivityPutBackExisting,
            dialog.existing,
            dialog.existing_is_newer
        ),
        kit::dim(lang.text(Msg::ActivityPutBackBesideNote), palette),
        kit::paragraph(lang.text(Msg::ActivityPutBackReplaceNote), palette),
    ]
    .spacing(spacing::LINE_GAP);
    let beside = lang
        .text(Msg::ActivityPutBackBeside)
        .replace("{name}", &dialog.beside_name);
    let action = |at: usize, label: &str, on_press: M, tone: Tone| {
        let has_keys = dialog.focused == at;
        let button = if has_keys {
            kit::enter_button(label, Some(on_press), tone, palette)
        } else {
            kit::button(label, Some(on_press), tone, palette)
        };
        focus_ring(button, has_keys, palette)
    };
    Frame::new(
        lang.text(Msg::ActivityPutBackTitle),
        body,
        size,
        window,
        lang,
        palette,
    )
    .subtitle(lang.text(Msg::ActivityPutBackSubtitle))
    .buttons(vec![
        action(
            0,
            lang.text(Msg::DialogCancel),
            dialog.on_cancel.clone(),
            Tone::Primary,
        ),
        action(1, &beside, dialog.on_beside, Tone::Secondary),
        action(
            2,
            lang.text(Msg::ActivityPutBackReplace),
            dialog.on_replace,
            Tone::Secondary,
        ),
    ])
    .on_close(dialog.on_cancel)
    .hints(KeyHints { tab: true })
    .into_element()
}

/// The width of what the dialog shows, so a long name does not push the buttons out.
pub fn put_back_chars(window: Size) -> usize {
    frame::content_chars(DialogSize::Large, window, 0.0)
}
