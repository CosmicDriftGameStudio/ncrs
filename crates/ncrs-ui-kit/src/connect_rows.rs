//! The rows of connecting a mailbox: the wait for the browser, the reasons a sign-in fails, a field
//! marked as wrong and the label above a field.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Border, Element, Length};

use crate::kit::{self, Icon, Tone};
use crate::palette::Palette;
use crate::theme::{self, font_size, radius, spacing};

fn boxed<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    colors: Palette,
) -> container::Container<'a, M> {
    container(content)
        .padding(spacing::L)
        .width(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                color: theme::control_outline(&colors, colors.panel),
                width: 1.0,
                radius: radius::CORNER.into(),
            },
            ..container::Style::default()
        })
}

/// "Browser geöffnet – warte auf Anmeldung …" with the way to copy the link or to stop, and what
/// happens afterwards in a dim line.
#[derive(Debug, Clone)]
pub struct WaitRow<M> {
    pub title: String,
    pub note: String,
    pub copy_label: String,
    pub cancel_label: String,
    pub on_copy: M,
    pub on_cancel: M,
}

pub fn wait_row<'a, M: Clone + 'a>(wait: WaitRow<M>, palette: &Palette) -> Element<'a, M> {
    let colors = *palette;
    let head = row![
        kit::icon(Icon::Loader, colors.accent),
        text(wait.title)
            .size(font_size::BODY)
            .color(colors.text)
            .wrapping(Wrapping::None),
        Space::new().width(Length::Fill),
        kit::button(
            &wait.copy_label,
            Some(wait.on_copy),
            Tone::Secondary,
            palette
        ),
        kit::key_button(
            &wait.cancel_label,
            "Esc",
            Some(wait.on_cancel),
            Tone::Secondary,
            palette
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    boxed(
        column![head, kit::dim(wait.note, palette)]
            .spacing(spacing::M)
            .into(),
        colors,
    )
    .into()
}

/// "Verbunden · address · erster Abgleich startet" with the way on to the settings of the account.
/// With `warning` the row is no confirmation but a block: its text in the text color behind a
/// warning sign, and `note` says what is blocked.
#[derive(Debug, Clone)]
pub struct ConnectedRow<M> {
    pub text: String,
    pub warning: bool,
    pub note: Option<String>,
    pub open_label: String,
    pub on_open: Option<M>,
}

pub fn connected_row<'a, M: Clone + 'a>(
    connected: ConnectedRow<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let mut line = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if connected.warning {
        line = line.push(kit::icon(Icon::TriangleAlert, colors.accent));
    }
    line = line
        .push(
            text(connected.text)
                .size(font_size::BODY)
                .color(if connected.warning {
                    colors.text
                } else {
                    colors.success
                })
                .wrapping(Wrapping::None),
        )
        .push(Space::new().width(Length::Fill));
    if let Some(on_open) = connected.on_open {
        line = line.push(if connected.warning {
            kit::enter_button(&connected.open_label, Some(on_open), Tone::Primary, palette)
        } else {
            kit::text_link(
                format!("{} {}", kit::ENTER_KEY, connected.open_label),
                on_open,
                palette,
            )
        });
    }
    let mut block = column![line].spacing(spacing::M);
    if let Some(note) = connected.note {
        block = block.push(kit::dim(note, palette));
    }
    boxed(block.into(), colors).into()
}

/// One way a sign-in fails: the word in red, why (one dim line per reason), and the button to try again, if there is one.
#[derive(Debug, Clone)]
pub struct FailureRow<M> {
    pub word: String,
    pub reasons: Vec<String>,
    pub retry: Option<(String, M)>,
}

/// Word and reason use the full width and the button stands on its own line below, so a long
/// reason wraps at the width of the dialog instead of in a narrow column.
pub fn failure_rows<'a, M: Clone + 'a>(
    rows: Vec<FailureRow<M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let shown = rows.into_iter().map(|failure| {
        let mut lines = column![row![
            kit::icon(Icon::TriangleAlert, colors.error),
            text(failure.word)
                .size(font_size::BODY)
                .color(colors.error)
                .wrapping(Wrapping::None),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),]
        .spacing(spacing::XS);
        for reason in failure.reasons {
            lines = lines.push(kit::dim(reason, palette));
        }
        if let Some((label, on_retry)) = failure.retry {
            lines = lines.push(kit::button(
                &label,
                Some(on_retry),
                Tone::Secondary,
                palette,
            ));
        }
        lines.into()
    });
    boxed(
        column(shown.collect::<Vec<Element<'a, M>>>())
            .spacing(spacing::L)
            .into(),
        colors,
    )
    .into()
}

/// A field with the red outline of a value the server refused.
pub fn error_outlined<'a, M: Clone + 'a>(
    field: Element<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let error = palette.error;
    container(field)
        .padding(1)
        .style(move |_| container::Style {
            border: Border {
                color: error,
                width: 1.0,
                radius: radius::CORNER.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A dim label above its control, for fields that stand side by side.
pub fn labelled_above<'a, M: Clone + 'a>(
    label: &str,
    control: Element<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    column![kit::dim(label.to_owned(), palette), control]
        .spacing(spacing::XS)
        .width(Length::Fill)
        .into()
}
