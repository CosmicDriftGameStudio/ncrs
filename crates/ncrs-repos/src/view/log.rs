//! The log under a run (G21): one line at its least height, the newest lines
//! as far as the height holds them once the bar above it is dragged up.

use iced::widget::{column, container, row, scrollable, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::Msg;
use ncrs_ui_kit::frame::{SCROLLBAR_MARGIN, SCROLLBAR_WIDTH};
use ncrs_ui_kit::git_state::outcome_mark;
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::theme::{font_size, size, spacing};

use crate::ctx::ViewCtx;
use crate::log::LogLine;
use crate::message::Message;
use crate::panes::LOG_MIN;
use crate::state::Run;

fn entry_line<'a>(entry: &LogLine, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    row![
        page_line(entry.time.clone(), font_size::SMALL, palette.dim_text),
        outcome_mark(entry.outcome, ctx.lang, palette),
        page_line(entry.repo.clone(), font_size::SMALL, palette.text),
        page_line(entry.command.clone(), font_size::SMALL, palette.dim_text),
        page_line(entry.result.clone(), font_size::SMALL, palette.text),
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center)
    .into()
}

pub fn view<'a>(run: &'a Run, height: f32, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let details = run.details().map(std::path::Path::to_path_buf);
    let title = page_line(
        ctx.lang.text(Msg::ReposLogTitle),
        font_size::SMALL,
        palette.dim_text,
    );
    let empty = || {
        page_line(
            ctx.lang.text(Msg::ReposLogNothing),
            font_size::SMALL,
            palette.dim_text,
        )
    };
    let inset = Padding::from([0.0, spacing::PAGE_INSET]);
    if height <= LOG_MIN {
        let line: Element<'a, Message> = match run.log().lines(details.as_ref()).last() {
            Some(entry) => entry_line(entry, ctx),
            None => empty(),
        };
        return container(
            row![title, line, Space::new().width(Length::Fill)]
                .spacing(spacing::XL)
                .align_y(alignment::Vertical::Center),
        )
        .padding(inset)
        .height(height)
        .center_y(height)
        .into();
    }
    let mut stacked = column![].spacing(spacing::XS);
    for entry in run.log().lines(details.as_ref()) {
        stacked = stacked.push(entry_line(entry, ctx));
    }
    let lines: Element<'a, Message> = if run.log().lines(details.as_ref()).next().is_none() {
        empty()
    } else {
        stacked.into()
    };
    let head = container(title).height(size::ROW).center_y(size::ROW);
    column![
        head,
        scrollable(container(lines).padding(Padding {
            right: SCROLLBAR_WIDTH + SCROLLBAR_MARGIN,
            ..Padding::ZERO
        }))
        .anchor_bottom()
        .width(Length::Fill)
        .height(Length::Fill),
    ]
    .padding(Padding {
        bottom: spacing::M,
        ..inset
    })
    .height(height)
    .into()
}
