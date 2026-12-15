//! A pane with a bar between it and its neighbour that can be dragged: the
//! bounds of the pane, the drag, the keys, the bar and the layer shown while
//! dragging. A tab keeps a [`SplitState`], passes every [`SplitMessage`] to
//! it, draws [`handle`], wraps its page in [`with_split_layer`], and saves what [`Resized`] says.

mod keys;
mod pane;
mod state;
#[cfg(test)]
mod tests;

use iced::mouse::Interaction;
use iced::widget::{column, container, mouse_area, responsive, row, stack, text, Space};
use iced::{alignment, Element, Length, Padding, Point, Size};
use ncrs_i18n::{fill_template, Language, Msg};

use crate::kit::{focused, tooltip};
use crate::palette::Palette;
use crate::theme::git::{self, SplitterLook};
use crate::theme::{font_size, horizontal_rule, size, spacing, vertical_rule};

pub use keys::key_message;
pub use pane::{Axis, Direction, Pane, PaneSide, Step};
pub use state::{Resized, SplitMessage, SplitState};

/// The look of the bar of `id` now.
pub fn look_of<Id: Copy + Eq>(state: &SplitState<Id>, id: Id) -> SplitterLook {
    if state.is_dragged(id) {
        SplitterLook::Dragged
    } else if state.is_hovered(id) {
        SplitterLook::Hovered
    } else {
        SplitterLook::Idle
    }
}

/// A layer over the whole view while a bar is dragged: the pointer moves and
/// the release are seen wherever the pointer is.
pub fn drag_capture<'a, M: Clone + 'a>(
    axis: Axis,
    on_move: impl Fn(Point) -> M + 'a,
    on_release: M,
) -> Element<'a, M> {
    let interaction = match axis {
        Axis::Columns => Interaction::ResizingHorizontally,
        Axis::Rows => Interaction::ResizingVertically,
    };
    mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_move(on_move)
        .on_release(on_release)
        .interaction(interaction)
        .into()
}

/// The bar of `id`: [`size::SPLITTER`] of room along the axis, the whole
/// length across. It draws a thin line at rest, so that it is not taken for a
/// scrollbar, and a purple bar with a grip while hovered or dragged.
/// `has_focus` draws the keyboard focus around it.
pub fn handle<'a, Id: Copy + Eq + 'a, M: Clone + 'a>(
    state: &SplitState<Id>,
    id: Id,
    axis: Axis,
    has_focus: bool,
    map: impl Fn(SplitMessage<Id>) -> M,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let look = look_of(state, id);
    let dot = |lit: bool| -> Element<'a, M> {
        let dot = container(Space::new())
            .width(size::SPLITTER_BAR - 2.0)
            .height(size::SPLITTER_BAR - 2.0);
        if lit {
            dot.style(git::splitter_dot(palette)).into()
        } else {
            dot.style(git::splitter_dot_at_rest(palette)).into()
        }
    };
    let dots = |lit: bool| -> Element<'a, M> {
        match axis {
            Axis::Columns => column![dot(lit), dot(lit), dot(lit)]
                .spacing(spacing::XS)
                .align_x(alignment::Horizontal::Center)
                .into(),
            Axis::Rows => row![dot(lit), dot(lit), dot(lit)]
                .spacing(spacing::XS)
                .align_y(alignment::Vertical::Center)
                .into(),
        }
    };
    let lit = look != SplitterLook::Idle;
    let content: Element<'a, M> = if lit {
        dots(true)
    } else {
        // The line with the dots on it: a bar that can be dragged looks
        // different from a line that is only drawn.
        let rule: Element<'a, M> = match axis {
            Axis::Columns => vertical_rule(git::drag_line_at_rest(palette)),
            Axis::Rows => horizontal_rule(git::drag_line_at_rest(palette)),
        };
        let centred = |inner: Element<'a, M>| {
            container(inner)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center)
        };
        stack![centred(rule), centred(dots(false))]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };
    let drawn = container(content)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .style(git::splitter(palette, look));
    let sized_bar = match axis {
        Axis::Columns => drawn.width(size::SPLITTER_BAR).height(Length::Fill),
        Axis::Rows => drawn.width(Length::Fill).height(size::SPLITTER_BAR),
    };
    let centred = container(focused(sized_bar, has_focus, palette))
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center);
    let room = match axis {
        Axis::Columns => centred.width(size::SPLITTER).height(Length::Fill),
        Axis::Rows => centred.width(Length::Fill).height(size::SPLITTER),
    };
    let interaction = match axis {
        Axis::Columns => Interaction::ResizingHorizontally,
        Axis::Rows => Interaction::ResizingVertically,
    };
    let area = mouse_area(room)
        .on_press(map(SplitMessage::Pressed(id)))
        .on_double_click(map(SplitMessage::Reset(id)))
        .on_enter(map(SplitMessage::Hover(id)))
        .on_exit(map(SplitMessage::Leave))
        .interaction(interaction);
    // Always wrapped, also while dragged: the widget tree must not change
    // between press and release, or the last click (the double click) and the
    // scroll positions of the lists are lost.
    tooltip(
        area,
        lang.text(Msg::SplitterHint),
        iced::widget::tooltip::Position::FollowCursor,
        palette,
    )
}

/// `page` with `over` on top of it, or an empty layer that takes no mouse
/// event. The widget tree has the same shape either way: a tab that returns
/// the bare page while nothing is dragged and a stack while one is would lose
/// the widget state (the last click, the scroll positions) at every press.
pub fn with_layer<'a, M: 'a>(
    page: impl Into<Element<'a, M>>,
    over: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let top = over.unwrap_or_else(|| Space::new().width(Length::Fill).height(Length::Fill).into());
    stack![page.into(), top].into()
}

/// `page` with what lies over it while a bar is dragged: the layer that
/// catches the pointer, and beside the pointer the size it has now (after the
/// first move). `instead` is a layer of the tab's own that takes the place when
/// no bar is dragged, such as the drag of a column title.
pub fn with_split_layer<'a, Id: Copy + Eq + 'a, M: Clone + 'a>(
    page: impl Into<Element<'a, M>>,
    state: &SplitState<Id>,
    map: impl Fn(SplitMessage<Id>) -> M + 'a,
    instead: Option<Element<'a, M>>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    with_layer(page, split_layer(state, map, lang, palette).or(instead))
}

fn split_layer<'a, Id: Copy + Eq + 'a, M: Clone + 'a>(
    state: &SplitState<Id>,
    map: impl Fn(SplitMessage<Id>) -> M + 'a,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, M>> {
    let (axis, dragged_to, pointer) = state.drag_in_view()?;
    let released = map(SplitMessage::Released);
    let capture = drag_capture(axis, move |point| map(SplitMessage::Moved(point)), released);
    let label: Element<'a, M> = match pointer {
        Some(at) => {
            let colors = *palette;
            responsive(move |window| {
                container(size_label(dragged_to, lang, &colors))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(label_place(axis, at, window))
                    .into()
            })
            .into()
        }
        None => Space::new().into(),
    };
    Some(stack![capture, label].into())
}

/// The size label for a column of a list header that is dragged, as a layer
/// over the list: `pointer_x` is the pointer counted from the left edge of
/// the list, which has its header at the top.
pub fn column_size_layer<'a, M: 'a>(
    width: f32,
    pointer_x: f32,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let at = Point::new(pointer_x, size::COLUMN_HEADER / 2.0);
    responsive(move |bounds| {
        container(size_label(width, lang, &colors))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(label_place(Axis::Columns, at, bounds))
            .into()
    })
    .into()
}

/// Room kept for the size label, a bit more than its longest text needs.
const LABEL_ROOM: Size = Size::new(160.0, 32.0);

/// Right of the pointer; above it for a bar that lies. Near the edges of the
/// window the label stops, so that it is never cut.
fn label_place(axis: Axis, at: Point, window: Size) -> Padding {
    let top = match axis {
        Axis::Columns => at.y + spacing::L,
        Axis::Rows => at.y - spacing::XXL - spacing::L,
    };
    Padding {
        left: (at.x + spacing::L)
            .min(window.width - LABEL_ROOM.width)
            .max(0.0),
        top: top.min(window.height - LABEL_ROOM.height).max(0.0),
        ..Padding::ZERO
    }
}

/// The small label that shows the size while a bar is dragged.
pub fn size_label<'a, M: 'a>(pixels: f32, lang: Language, palette: &Palette) -> Element<'a, M> {
    let words = fill_template(
        lang.text(Msg::SplitterWidth),
        &[("{width}", &format!("{pixels:.0}"))],
    );
    container(text(words).size(font_size::SMALL))
        .padding([spacing::XS, spacing::M])
        .style(crate::theme::dialog(palette))
        .into()
}
