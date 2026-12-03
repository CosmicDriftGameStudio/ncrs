//! The rows of the activity page: a run with its fold arrow, mode chip and count, a mail of
//! a run with its two lines, and the question that opens under a row instead of a dialog.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, rich_text, row, span, text, Space};
use iced::{alignment, Border, Element, Length};

use crate::file_row::state_glyph;
use crate::hermes_state::HermesFileState;
use crate::kit::{self, Icon, Tone};
use crate::palette::Palette;
use crate::setting_rows::{button_row, pressable, RowButton, RowLayout, SettingRow};
use crate::theme::{self, font_size, radius, spacing};

/// How a chip reads: the green of a run that filed by itself, or the plain outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipTone {
    Success,
    Plain,
    Locked,
}

fn line<'a, M: 'a>(content: impl Into<String>, ink: iced::Color) -> Element<'a, M> {
    text(content.into())
        .size(font_size::BODY)
        .color(ink)
        .wrapping(Wrapping::None)
        .into()
}

/// A line that breaks at the edge of its column instead of running into the next one.
fn wrapped_line<'a, M: 'a>(content: impl Into<String>, ink: iced::Color) -> Element<'a, M> {
    text(content.into())
        .size(font_size::BODY)
        .color(ink)
        .width(Length::Fill)
        .into()
}

/// A short outlined word: `automatisch`, `mit OK`, an account name.
pub fn state_chip<'a, M: 'a>(label: &str, tone: ChipTone, palette: &Palette) -> Element<'a, M> {
    let (ink, outline) = match tone {
        ChipTone::Success => (palette.success, palette.success),
        ChipTone::Plain => (palette.text, theme::control_outline(palette, palette.panel)),
        ChipTone::Locked => (
            palette.dim_text,
            theme::control_outline(palette, palette.panel),
        ),
    };
    container(
        text(label.to_owned())
            .size(font_size::SMALL)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .padding([1.0, spacing::M - 2.0])
    .style(move |_| container::Style {
        border: Border {
            color: outline,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// The head of a run of the journal.
#[derive(Debug)]
pub struct RunRow<M> {
    pub is_open: bool,
    pub on_fold: Option<M>,
    pub title: String,
    /// What a hover over the arrow says: that it shows the files.
    pub fold_tip: String,
    pub chip: Option<(String, ChipTone)>,
    /// Rule or source and the time, dim, behind the chip.
    pub detail: String,
    /// "1 Mail · 1 Datei", at the right before the buttons.
    pub count: String,
    pub buttons: Vec<RowButton<M>>,
}

const FOLD_OPEN: &str = "\u{25be}";
const FOLD_SHUT: &str = "\u{25b8}";

pub fn run_row<'a, M: Clone + 'a>(head: RunRow<M>, palette: &Palette) -> SettingRow<'a, M> {
    let fold = RowButton::new(
        if head.is_open { FOLD_OPEN } else { FOLD_SHUT },
        head.on_fold,
        Tone::Secondary,
    )
    .with_tip(head.fold_tip.clone());
    let mut presses = pressable(std::slice::from_ref(&fold));
    presses.extend(pressable(&head.buttons));
    let before_buttons = usize::from(fold.message.is_some());
    let label = head.title.clone();
    let description = head.detail.clone();
    let build = |marked: Option<usize>| {
        let marked_button = marked.and_then(|at| at.checked_sub(before_buttons));
        let mut cells = row![
            button_row(None, std::slice::from_ref(&fold), marked, palette),
            line(head.title.clone(), palette.text),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        if let Some((word, tone)) = &head.chip {
            cells = cells.push(state_chip(word, *tone, palette));
        }
        cells = cells
            .push(line(head.detail.clone(), palette.dim_text))
            .push(Space::new().width(Length::Fill))
            .push(line(head.count.clone(), palette.dim_text))
            .push(button_row(None, &head.buttons, marked_button, palette));
        cells.into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(label, Some(description), build(None))
    }
    .with_buttons(presses, build)
}

/// What the second line of a mail of a run says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailRunOutcome {
    /// "Eingeordnet" in green, then where the file and the mail went.
    Filed { word: String, detail: String },
    /// A dim line with the undo arrow, for a mail taken back.
    TakenBack { text: String },
}

/// One mail of a run: icon, sender and subject, the account as a chip, the buttons and the
/// outcome under it.
#[derive(Debug)]
pub struct MailRunRow<M> {
    pub heading: String,
    pub account: String,
    pub outcome: MailRunOutcome,
    pub buttons: Vec<RowButton<M>>,
}

pub fn mail_run_row<'a, M: Clone + 'a>(
    mail: MailRunRow<M>,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let dimmed = matches!(mail.outcome, MailRunOutcome::TakenBack { .. });
    let presses = pressable(&mail.buttons);
    let label = mail.heading.clone();
    let description = match &mail.outcome {
        MailRunOutcome::Filed { word, detail } => format!("{word} \u{2192} {detail}"),
        MailRunOutcome::TakenBack { text } => text.clone(),
    };
    let build = |marked: Option<usize>| {
        let ink = if dimmed {
            palette.dim_text
        } else {
            palette.text
        };
        let first = row![
            kit::icon(Icon::Mail, palette.dim_text),
            line(mail.heading.clone(), ink),
            state_chip(&mail.account, ChipTone::Plain, palette),
            Space::new().width(Length::Fill),
            button_row(None, &mail.buttons, marked, palette),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        let second: Element<'a, M> = match &mail.outcome {
            MailRunOutcome::Filed { word, detail } => row![
                state_glyph(HermesFileState::Filed, palette, 0.0),
                line(word.clone(), palette.success),
                wrapped_line(format!("\u{2192} {detail}"), palette.dim_text),
            ]
            .spacing(spacing::XS + 2.0)
            .align_y(alignment::Vertical::Center)
            .into(),
            MailRunOutcome::TakenBack { text } => row![
                kit::icon(Icon::Undo, palette.dim_text),
                wrapped_line(text.clone(), palette.dim_text),
            ]
            .spacing(spacing::XS + 2.0)
            .align_y(alignment::Vertical::Center)
            .into(),
        };
        column![first, container(second).padding([0.0, spacing::XL])]
            .spacing(spacing::XS)
            .into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(spacing::XXL),
        ..SettingRow::text(label, Some(description), build(None))
    }
    .with_buttons(presses, build)
}

/// What a question under a row is about, which sets the colour of its frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionTone {
    Accent,
    Warning,
}

/// A question that opens under the row it is about: a title with its detail, a few lines, a
/// note and the buttons at the right.
pub struct InlineQuestion<'a, M> {
    pub tone: QuestionTone,
    pub title: String,
    pub detail: Option<String>,
    pub lines: Vec<String>,
    /// Dim lines under `lines`, for what the body names in detail.
    pub fine_print: Vec<String>,
    pub note: Option<String>,
    pub buttons: Vec<Element<'a, M>>,
}

impl<M> std::fmt::Debug for InlineQuestion<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InlineQuestion")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

pub fn inline_question<'a, M: Clone + 'a>(
    question: InlineQuestion<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let frame = match question.tone {
        QuestionTone::Accent => palette.accent,
        QuestionTone::Warning => theme::hermes_state_color(palette, HermesFileState::Inquiry),
    };
    let title_width = if question.detail.is_some() {
        Length::Shrink
    } else {
        Length::Fill
    };
    let mut head = row![text(question.title)
        .size(font_size::BODY)
        .color(palette.text)
        .width(title_width)
        .wrapping(Wrapping::Word)]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if let Some(detail) = question.detail {
        head = head.push(wrapped_line(detail, palette.dim_text));
    }
    let mut body = column![head].spacing(spacing::XS);
    for shown in question.lines {
        body = body.push(
            text(shown)
                .size(font_size::BODY)
                .color(palette.text)
                .wrapping(Wrapping::Word),
        );
    }
    for shown in question.fine_print {
        body = body.push(
            text(shown)
                .size(font_size::BODY)
                .color(palette.dim_text)
                .wrapping(Wrapping::Word),
        );
    }
    let has_note = question.note.is_some();
    let mut foot = if has_note {
        row![]
    } else {
        row![Space::new().width(Length::Fill)]
    }
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    for button in question.buttons {
        foot = foot.push(button);
    }
    if let Some(note) = question.note {
        foot = foot.push(
            text(note)
                .size(font_size::BODY)
                .color(palette.dim_text)
                .width(Length::Fill)
                .wrapping(Wrapping::Word),
        );
    }
    container(body.push(foot).spacing(spacing::M))
        .padding(spacing::L)
        .width(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                color: frame,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The line at the top of the journal: a green tick, what was done in the text colour, then
/// the rest dim.
pub fn summary_row<'a, M: Clone + 'a>(
    main: String,
    rest: String,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let control: Element<'a, M> = row![
        state_glyph(HermesFileState::Filed, palette, 0.0),
        line(main.clone(), palette.text),
        line(rest, palette.dim_text),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into();
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(main, None, control)
    }
}

/// What the last undo came to: a yellow warning, or the green done mark when nothing is left, with
/// a dim line under it, and the buttons.
#[derive(Debug)]
pub struct NoticeRow<M> {
    pub text: String,
    /// Everything went back: the done mark instead of the warning.
    pub settled: bool,
    pub detail: Option<String>,
    pub buttons: Vec<RowButton<M>>,
}

pub fn notice_row<'a, M: Clone + 'a>(notice: NoticeRow<M>, palette: &Palette) -> SettingRow<'a, M> {
    let presses = pressable(&notice.buttons);
    let label = notice.text.clone();
    let build = |marked: Option<usize>| {
        let first = row![
            if notice.settled {
                kit::icon(Icon::CircleCheck, palette.success)
            } else {
                kit::icon(
                    Icon::TriangleAlert,
                    theme::hermes_state_color(palette, HermesFileState::Inquiry),
                )
            },
            text(notice.text.clone())
                .size(font_size::BODY)
                .color(palette.text)
                .width(Length::Fill)
                .wrapping(Wrapping::Word),
            button_row(None, &notice.buttons, marked, palette),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        let mut cells = column![first].spacing(spacing::XS);
        if let Some(detail) = &notice.detail {
            cells = cells.push(
                container(line(detail.clone(), palette.dim_text)).padding([0.0, spacing::XL]),
            );
        }
        cells.into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(label, notice.detail.clone(), build(None))
    }
    .with_buttons(presses, build)
}

/// A row that is only `content`, for a question that opens between the rows of a list.
pub fn question_row<'a, M: Clone + 'a>(content: Element<'a, M>) -> SettingRow<'a, M> {
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(String::new(), None, content)
    }
}

/// The title of a page in bold with the sentence that says what the page shows under it.
pub fn page_title_row<'a, M: Clone + 'a>(
    title: String,
    subtitle: String,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let content: Element<'a, M> = column![
        text(title.clone())
            .size(font_size::HEADER)
            .font(crate::APP_FONT_BOLD)
            .color(palette.text)
            .wrapping(Wrapping::None),
        line(subtitle, palette.dim_text),
    ]
    .spacing(spacing::XS)
    .into();
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(title, None, content)
    }
}

/// A word in the error colour, underlined, that opens what the trouble is about.
pub fn error_link<'a, M: Clone + 'a>(
    label: String,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = palette.error;
    let shown: Element<'a, M> = rich_text([span::<(), _>(label).color(ink).underline(true)])
        .size(font_size::BODY)
        .wrapping(Wrapping::None)
        .into();
    button(shown)
        .padding(0)
        .on_press(on_press)
        .style(theme::named_link_button(palette))
        .into()
}

/// "Postfächer: Abgleich 14:19 · …" with the accounts in trouble as red links and the buttons
/// at the right.
pub fn trouble_row<'a, M: Clone + 'a>(
    lead: String,
    troubles: Vec<(String, M)>,
    buttons: Vec<RowButton<M>>,
    palette: &Palette,
) -> SettingRow<'a, M> {
    let presses = pressable(&buttons);
    let label = lead.clone();
    let build = |marked: Option<usize>| {
        let mut cells = row![line(lead.clone(), palette.text)]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        for (word, on_press) in &troubles {
            cells = cells.push(error_link(word.clone(), on_press.clone(), palette));
        }
        cells
            .push(Space::new().width(Length::Fill))
            .push(button_row(None, &buttons, marked, palette))
            .into()
    };
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(label, None, build(None))
    }
    .with_buttons(presses, build)
}
