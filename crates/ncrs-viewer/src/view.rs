//! The viewer tab: header, the file, status line.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::Msg;
use ncrs_ui_kit::format;
use ncrs_ui_kit::kit::{button, key_button, segmented, Tone};
use ncrs_ui_kit::markdown_view::markdown_view;
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::page_text::{page_heading, page_line, page_source};
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::load::Doc;
use crate::message::{Message, Mode};
use crate::state::State;

/// The id of the scrollable, for the scroll tasks.
pub const PAGE_ID: &str = "viewer-page";

/// The key cap of the editor button.
const EDIT_KEY: &str = "F4";

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let Some(doc) = state.doc.as_ref() else {
        return container("").into();
    };
    let palette = ctx.palette;
    let lang = ctx.lang;
    let scrolling = format!("\u{2191}\u{2193} {}", lang.text(Msg::PageKeyNamePages));
    let mut keys = vec![(scrolling.as_str(), lang.text(Msg::SpaceKeyScroll))];
    if doc.markdown {
        keys.push((
            lang.text(Msg::SpaceKeyNameTab),
            lang.text(Msg::ViewerKeyOtherView),
        ));
    }
    keys.extend([
        (EDIT_KEY, lang.text(Msg::PageKeyEdit)),
        (
            lang.text(Msg::SpaceKeyNameEscape),
            lang.text(Msg::SplitterEscapeCloses),
        ),
    ]);
    let body: Element<'a, Message> = match state.mode {
        Mode::Rendered if doc.markdown => markdown_view(&doc.items, palette, Message::LinkClicked),
        Mode::Rendered | Mode::Source => page_source(&doc.text, palette),
    };
    let bar = PageStatusBar {
        mode: lang.text(Msg::ViewerMode),
        line: state
            .failure
            .as_deref()
            .map_or(PageStatusLine::Keys(&keys), PageStatusLine::Failure),
        right: None,
    };
    column![
        header(state, doc, ctx),
        Space::new().height(spacing::HEAD_GAP),
        page_scroll_padded(
            PAGE_ID,
            body,
            Padding {
                top: 0.0,
                bottom: spacing::XL,
                ..Padding::from([0.0, spacing::PAGE_INSET])
            },
        ),
        page_status_bar(
            bar,
            DiskWarning::of(ctx.disk_warning, ctx.lang, Message::AskWhyDiskFull)
                .map(|warning| warning.with_key(ctx.space_key)),
            palette
        ),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn header<'a>(state: &State, doc: &Doc, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let facts = [
        format::shown_path(&doc.path, ctx.home),
        format::size_shown(doc.size, ctx.lang),
        format::time_in(doc.modified, ctx.date_format, ctx.lang),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let titles = column![
        page_heading(&doc.name, palette),
        page_line(facts, font_size::SMALL, palette.dim_text),
    ]
    .spacing(spacing::XS);
    let mut line = row![titles, container("").width(Length::Fill)]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if doc.markdown {
        let selected = usize::from(state.mode == Mode::Source);
        line = line.push(segmented(
            &[
                (
                    ctx.lang.text(Msg::ViewerModeRendered),
                    Message::SetMode(Mode::Rendered),
                ),
                (
                    ctx.lang.text(Msg::ViewerModeSource),
                    Message::SetMode(Mode::Source),
                ),
            ],
            selected,
            true,
            palette,
        ));
    }
    line = line
        .push(button(
            ctx.lang.text(Msg::ViewerOpenExternal),
            Some(Message::OpenExternal),
            Tone::Secondary,
            palette,
        ))
        .push(key_button(
            ctx.lang.text(Msg::ViewerEdit),
            EDIT_KEY,
            Some(Message::Edit),
            Tone::Secondary,
            palette,
        ));
    container(line)
        .padding([spacing::L, spacing::PAGE_INSET])
        .width(Length::Fill)
        .into()
}
