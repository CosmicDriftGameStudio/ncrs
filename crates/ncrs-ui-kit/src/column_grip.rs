//! The edge of a column in the head of a list: a thin line that says the
//! column can be dragged. The line turns purple under the pointer and while
//! it is dragged; a double click gives the column its standard width.

use iced::mouse::Interaction;
use iced::widget::{container, mouse_area, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::{fill_template, Language, Msg};

use crate::kit::tooltip;
use crate::palette::Palette;
use crate::splitter::{look_of, SplitMessage, SplitState};
use crate::theme::git::{self, SplitterLook};
use crate::theme::{line, spacing};

/// What the strip sends.
#[derive(Debug, Clone)]
pub struct GripEvents<M> {
    pub on_press: M,
    pub on_reset: M,
    pub on_enter: M,
    pub on_exit: M,
    /// The tooltip: which column it is and how to get its standard width.
    pub hint: String,
}

/// The tooltip of the edge of the column titled `title`.
pub fn grip_hint(lang: Language, title: &str) -> String {
    fill_template(lang.text(Msg::ColumnGripHint), &[("{column}", title)])
}

/// The strip `width` wide over the edge of a column; the line lies at its
/// `line_at` side, so that it is the border of the column. The strip is
/// always built the same way, whatever `look` is: the widget tree must not
/// change while it is dragged, or the double click is lost.
pub fn column_grip<'a, M: Clone + 'a>(
    look: SplitterLook,
    width: f32,
    line_at: alignment::Horizontal,
    events: GripEvents<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = match look {
        SplitterLook::Idle => git::column_line_at_rest(palette),
        SplitterLook::Hovered | SplitterLook::Dragged => git::purple(palette),
    };
    let rule = container(Space::new())
        .width(spacing::BORDER_WIDTH)
        .height(Length::Fill)
        .style(line(ink));
    let strip = container(rule)
        .width(width)
        .height(Length::Fill)
        .padding(Padding::from([spacing::XS, 0.0]))
        .align_x(line_at);
    let area = mouse_area(strip)
        .on_press(events.on_press)
        .on_double_click(events.on_reset)
        .on_enter(events.on_enter)
        .on_exit(events.on_exit)
        .interaction(Interaction::ResizingHorizontally);
    // Always wrapped, whatever `look` is: a tree that changes between press
    // and release loses the double click.
    tooltip(
        area,
        events.hint,
        iced::widget::tooltip::Position::Bottom,
        palette,
    )
}

/// The edges of the columns of a list that can be dragged: the drag the
/// caller keeps, and how its messages become the caller's.
pub struct ColumnGrips<'g, Id, M> {
    pub state: &'g SplitState<Id>,
    pub map: &'g dyn Fn(SplitMessage<Id>) -> M,
    pub lang: Language,
}

impl<Id, M> std::fmt::Debug for ColumnGrips<'_, Id, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColumnGrips").finish_non_exhaustive()
    }
}

/// A grip for a list whose drag a [`SplitState`] keeps: `id` is the column.
pub fn split_column_grip<'a, Id: Copy + Eq + 'a, M: Clone + 'a>(
    id: Id,
    title: &str,
    width: f32,
    line_at: alignment::Horizontal,
    grips: &ColumnGrips<'_, Id, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let map = grips.map;
    column_grip(
        look_of(grips.state, id),
        width,
        line_at,
        GripEvents {
            on_press: map(SplitMessage::Pressed(id)),
            on_reset: map(SplitMessage::Reset(id)),
            on_enter: map(SplitMessage::Hover(id)),
            on_exit: map(SplitMessage::Leave),
            hint: grip_hint(grips.lang, title),
        },
        palette,
    )
}
