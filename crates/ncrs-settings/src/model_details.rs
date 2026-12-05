//! The fold "Details" under the cards of the models: the technical lines, the
//! buttons that copy them, and the button that deletes the model.

use iced::widget::{column, container, row, Column};
use iced::{alignment, Element, Length};

use ncrs_i18n::Msg;
use ncrs_ui_kit::frame::PageHint;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::setting_rows::status_text;
use ncrs_ui_kit::theme::spacing;

const OPEN_DETAILS_HINT: &[PageHint] = &[PageHint {
    key: "\u{2192}",
    verb: Msg::ModelDetailsKeyOpen,
}];

const CLOSE_DETAILS_HINT: &[PageHint] = &[PageHint {
    key: "\u{2190}",
    verb: Msg::ModelDetailsKeyClose,
}];

/// The footer key that unfolds the details, or folds them once open.
pub fn details_key_hint(open: bool) -> &'static [PageHint] {
    if open {
        CLOSE_DETAILS_HINT
    } else {
        OPEN_DETAILS_HINT
    }
}

/// The overview line of an installed model: the state in the success color,
/// what follows its first dot in the text color.
pub fn overview_line<'a, M: Clone + 'a>(state: &str, palette: &Palette) -> Element<'a, M> {
    let (head, rest) = state
        .split_once(" \u{b7} ")
        .map_or((state, String::new()), |(head, rest)| {
            (head, format!(" \u{b7} {rest}"))
        });
    row![
        status_text(head.to_owned(), palette.success),
        status_text(rest, palette.text),
    ]
    .into()
}

/// The button that deletes the installed model, with the sentence about what
/// follows.
#[derive(Debug)]
pub struct DeleteAction<M> {
    pub label: String,
    pub on_press: M,
    pub note: String,
}

pub struct ModelDetails<'a, M> {
    pub label: String,
    pub open: bool,
    pub on_toggle: M,
    pub lines: Vec<Element<'a, M>>,
    pub copy_buttons: Vec<(String, M)>,
    pub delete: Option<DeleteAction<M>>,
}

impl<M> std::fmt::Debug for ModelDetails<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelDetails")
            .field("label", &self.label)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

pub fn details_fold<'a, M: Clone + 'a>(
    details: ModelDetails<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let toggle = kit::disclosure(&details.label, details.open, details.on_toggle, palette);
    if !details.open {
        return toggle;
    }
    let copies = details.copy_buttons.into_iter().fold(
        row![].spacing(spacing::M),
        |buttons, (label, message)| {
            buttons.push(kit::button(&label, Some(message), Tone::Secondary, palette))
        },
    );
    let mut actions =
        row![copies, container("").width(Length::Fill)].align_y(alignment::Vertical::Center);
    let mut body = Column::with_children(details.lines).spacing(spacing::LINE_GAP);
    let Some(delete) = details.delete else {
        body = body.push(actions);
        return column![toggle, body].spacing(spacing::XS).into();
    };
    actions = actions.push(kit::button(
        &delete.label,
        Some(delete.on_press),
        Tone::DangerOutline,
        palette,
    ));
    body = body.push(actions).push(kit::dim(delete.note, palette));
    column![toggle, body].spacing(spacing::XS).into()
}
