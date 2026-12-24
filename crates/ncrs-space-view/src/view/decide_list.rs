//! The middle of the decide pane: what Hermes says, how much is chosen, the column titles and
//! the groups with their rows.

use iced::widget::{column, container, mouse_area, row};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::decide_row::{
    file_columns_header, file_row, group_head, more_row, FileRow, GroupHead,
};
use ncrs_ui_kit::format::{shown_path, size_compact_gb};
use ncrs_ui_kit::kit::{self, Check};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, scrolling_list};
use ncrs_ui_kit::page_text::{bold_line, caps_label, page_line};
use ncrs_ui_kit::space_legend::{space_legend, LegendEntry};
use ncrs_ui_kit::stacked_bar::{stacked_bar, BarSegment};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use super::decide_text::{day, group_msg, hint_msg, reason_text};
use crate::ctx::ViewCtx;
use crate::decide::{DecideArea, DecideGroup, DecideGroupKind, DecideItem, DecideKey, DecideState};
use crate::message::Message;
use crate::panes::tab_stops;
use crate::rows::folder_name;
use crate::state::State;

/// The list that is drawn, with the line that has the cursor and whether the keys are here.
struct List<'a> {
    pane: &'a DecideState,
    ctx: ViewCtx<'a>,
    cursor: Option<DecideKey>,
    has_keys: bool,
}

/// What Hermes says about the folder, and the bar of what is chosen and what is not.
pub fn hermes<'a>(pane: &'a DecideState, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let chosen = pane.chosen_bytes();
    let rest = pane.total_bytes().saturating_sub(chosen);
    // One part per group, orange when the group is taken, with a small gap between them.
    let gap = pane.total_bytes().div_euclid(250);
    let mut parts: Vec<BarSegment> = Vec::new();
    for group in pane.groups() {
        let bytes: u64 = group.items.iter().map(|entry| entry.item.size).sum();
        if !parts.is_empty() {
            parts.push(BarSegment {
                portion: gap,
                color: iced::Color::TRANSPARENT,
            });
        }
        parts.push(BarSegment {
            portion: bytes,
            color: if pane.group_check(group) == ncrs_ui_kit::kit::Check::Off {
                theme::space::rest(palette)
            } else {
                theme::space::decide()
            },
        });
    }
    let bar = stacked_bar(&parts, palette);
    let legend_entry = |msg: Msg, bytes: u64, color| LegendEntry {
        label: fill_template(
            ctx.lang.text(msg),
            &[("{size}", &size_compact_gb(bytes, ctx.lang))],
        ),
        color,
        outlined: false,
    };
    let mut block = column![].spacing(spacing::M);
    if pane.is_downloads() {
        block = block
            .push(caps_label(
                ctx.lang.text(Msg::SpaceDecideHermesLabel),
                theme::git::purple(palette),
            ))
            .push(kit::paragraph(
                ctx.lang.text(Msg::SpaceDecideHermesDownloads),
                palette,
            ));
    }
    block = block.push(bar).push(space_legend(
        &[
            legend_entry(Msg::SpaceDecideChosen, chosen, theme::space::decide()),
            legend_entry(Msg::SpaceDecideNotChosen, rest, theme::space::rest(palette)),
        ],
        palette,
    ));
    container(block)
        .padding([spacing::M, spacing::PAGE_INSET])
        .width(Length::Fill)
        .into()
}

fn item_row<'a>(
    kind: DecideGroupKind,
    entry: &'a DecideItem,
    biggest: u64,
    list: &List<'a>,
) -> Element<'a, Message> {
    let ctx = list.ctx;
    let path = &entry.item.path;
    let line = DecideKey::Item(path.clone());
    let is_cursor = list.cursor.as_ref() == Some(&line);
    let is_chosen = list.pane.is_chosen(kind, entry);
    let built = file_row(
        FileRow {
            check: Some(if is_chosen { Check::On } else { Check::Off }),
            name: folder_name(path),
            reason: reason_text(&entry.reason, ctx),
            date: day(entry.item.modified),
            size_text: size_compact_gb(entry.item.size, ctx.lang),
            fraction: entry.item.size as f32 / biggest.max(1) as f32,
            color: theme::space::decide(),
            dimmed: !is_chosen,
            cursor: is_cursor,
            focused: list.has_keys,
            // On the area below: a press taken in here would hide the double click from it.
            on_press: None,
            on_toggle: Some(Message::Pane(PageMessage::Ticked(line.clone()))),
        },
        ctx.palette,
    );
    mouse_area(list_row(built, is_cursor && list.has_keys))
        .on_press(Message::Pane(PageMessage::Pressed(line.clone())))
        .on_right_press(Message::Pane(PageMessage::MenuAt(line.clone())))
        .on_double_click(Message::Pane(PageMessage::Opened(line)))
        .into()
}

fn group_view<'a>(
    group: &'a DecideGroup,
    biggest_group: u64,
    biggest_item: u64,
    list: &List<'a>,
) -> Element<'a, Message> {
    let (pane, ctx) = (list.pane, list.ctx);
    let check = pane.group_check(group);
    let line = DecideKey::Head(group.kind);
    let is_open = pane.is_open(&line);
    let head_cursor = list.cursor.as_ref() == Some(&line);
    let head = group_head(
        GroupHead {
            title: ctx.lang.text(group_msg(group.kind)).to_owned(),
            hint: ctx.lang.text(hint_msg(group.kind)).to_owned(),
            count: group.items.len(),
            size_text: size_compact_gb(DecideState::group_bytes(group), ctx.lang),
            fraction: DecideState::group_bytes(group) as f32 / biggest_group.max(1) as f32,
            color: theme::space::decide(),
            open: is_open,
            check,
            dimmed: check == Check::Off,
            focused: head_cursor && list.has_keys,
            on_toggle: Message::Pane(PageMessage::Folded(line.clone())),
            on_check: Message::Pane(PageMessage::Ticked(line)),
        },
        ctx.palette,
    );
    let mut body = column![list_row(head, head_cursor && list.has_keys)];
    if is_open {
        for entry in group.items.get(..pane.shown_len(group)).unwrap_or_default() {
            body = body.push(item_row(group.kind, entry, biggest_item, list));
        }
        let (hidden, bytes) = pane.hidden_of(group);
        if hidden > 0 {
            let more_key = DecideKey::More(group.kind);
            let at_more = list.cursor.as_ref() == Some(&more_key);
            body = body.push(list_row(
                more_row(
                    fill_template(
                        ctx.lang.text(Msg::SpaceDecideMore),
                        &[("{count}", &hidden.to_string())],
                    ),
                    size_compact_gb(bytes, ctx.lang),
                    at_more,
                    at_more && list.has_keys,
                    Message::Pane(PageMessage::Folded(more_key)),
                    ctx.palette,
                ),
                at_more && list.has_keys,
            ));
        }
    }
    body.into()
}

fn groups<'a>(list: &List<'a>) -> Element<'a, Message> {
    let (pane, ctx) = (list.pane, list.ctx);
    if pane.groups().is_empty() {
        let note = ctx.lang.text(if pane.is_loaded() {
            Msg::SpaceDecideEmpty
        } else {
            Msg::SpaceDecideEmptyReading
        });
        return container(page_line(note, font_size::BODY, ctx.palette.dim_text))
            .padding(spacing::PAGE_INSET)
            .into();
    }
    let biggest_group = pane
        .groups()
        .iter()
        .map(DecideState::group_bytes)
        .max()
        .unwrap_or(0);
    let biggest_item = pane
        .groups()
        .iter()
        .flat_map(|group| group.items.iter())
        .map(|entry| entry.item.size)
        .max()
        .unwrap_or(0);
    column(
        pane.groups()
            .iter()
            .map(|group| group_view(group, biggest_group, biggest_item, list)),
    )
    .width(Length::Fill)
    .into()
}

/// The column titles above the scrolling groups.
pub fn list<'a>(pane: &'a DecideState, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let drawn = List {
        pane,
        ctx,
        cursor: pane.cursor(),
        has_keys: state.focus.has_keys(DecideArea::List, &tab_stops(state)),
    };
    column![
        file_columns_header(
            [
                ctx.lang.text(Msg::SpaceDecideColumnName),
                ctx.lang.text(Msg::SpaceColumnReason),
                ctx.lang.text(Msg::SpaceDecideColumnModified),
                ctx.lang.text(Msg::SpaceColumnSize),
            ],
            ctx.palette,
        ),
        container(scrolling_list(
            &pane.page,
            groups(&drawn),
            Padding::ZERO,
            Message::Pane,
        ))
        .height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}

/// The folder as a heading line: its name, then where it is, how big and when it was measured.
pub fn folder_line<'a>(
    pane: &'a DecideState,
    summary: String,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let name = shown_path(pane.folder(), ctx.home);
    container(
        row![
            bold_line(name, font_size::ROW, palette.text),
            page_line(summary, font_size::SMALL, palette.dim_text),
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::M, spacing::PAGE_INSET])
    .width(Length::Fill)
    .into()
}
