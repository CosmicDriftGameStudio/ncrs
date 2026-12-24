//! The decide pane: the items of Downloads or of a big folder by reason, and what goes to the
//! trash. An overview of the tab on the left, the list in the middle, the item and the
//! selection on the right.

use iced::widget::{column, container, row};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::format::{size_compact_gb, time};

use super::{bar_between, decide_detail, decide_foot, decide_head, decide_list, decide_side};
use crate::ctx::ViewCtx;
use crate::decide::DecideState;
use crate::message::Message;
use crate::panes::{size_of, Split};
use crate::state::State;

pub fn view<'a>(pane: &'a DecideState, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let summary = fill_template(
        ctx.lang.text(Msg::SpaceDecideMeasured),
        &[
            ("{size}", &size_compact_gb(pane.total_bytes(), ctx.lang)),
            ("{time}", &time(state.scan().map(|scan| scan.measured_at))),
        ],
    );
    let middle = column![
        decide_list::folder_line(pane, summary, ctx),
        decide_list::hermes(pane, ctx),
        decide_list::list(pane, state, ctx),
        decide_foot::view(pane, state, ctx),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    column![
        decide_head::view(pane, state, ctx),
        row![
            container(decide_side::view(pane, state, ctx))
                .width(size_of(state, ctx.window, ctx.panes, Split::Side))
                .height(Length::Fill),
            bar_between(Split::Side, state, ctx),
            middle,
            bar_between(Split::Detail, state, ctx),
            container(decide_detail::view(pane, ctx))
                .width(size_of(state, ctx.window, ctx.panes, Split::Detail))
                .height(Length::Fill),
        ]
        .height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}
