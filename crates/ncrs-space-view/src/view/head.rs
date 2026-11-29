//! The head of the tab, one line: the drive with its bar cut by group, how full it is, the
//! chips of the groups, and at the right the filter and the buttons. After a run only the
//! measure button and the filter stay.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Color, Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::Group;
use ncrs_ui_kit::color_chip::color_chip;
use ncrs_ui_kit::format::size_compact_gb;
use ncrs_ui_kit::kit::{self, text_field, Tone};
use ncrs_ui_kit::page_text::page_heading;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::space_legend::{space_legend, LegendEntry};
use ncrs_ui_kit::stacked_bar::{stacked_bar, stacked_bar_striped, BarSegment};
use ncrs_ui_kit::theme::{size, spacing};

use super::list::group_color;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::state::{ResultState, State};
use crate::texts::{fill_size, percent_of};
use crate::update::FILTER_ID;

/// The bar of the drive in the head.
const DRIVE_BAR_WIDTH: f32 = 760.0;

/// The filter stays narrow so the buttons keep their room on the first line.
const FILTER_WIDTH: f32 = 220.0;

/// After a run the newer measure says when the numbers are from; else the measure of the list.
fn measured_text(state: &State, ctx: ViewCtx<'_>) -> String {
    match (state.result(), state.pending_scan()) {
        (Some(_), Some(scan)) => {
            let volume = scan.volume;
            let free = volume.available.min(volume.total);
            let percent = percent_of(volume.total - free, volume.total);
            fill_template(
                ctx.lang.text(Msg::SpaceResultStatus),
                &[
                    ("{free}", &size_compact_gb(free, ctx.lang)),
                    ("{percent}", &percent.to_string()),
                ],
            )
        }
        _ => super::measured_line(state, ctx),
    }
}

/// When the numbers are from, or how far the measure is: the right end of the status bar.
pub fn status_info(state: &State, ctx: ViewCtx<'_>) -> String {
    let info = state.measuring().map_or_else(
        || measured_text(state, ctx),
        |measuring| fill_size(Msg::SpaceMeasuring, measuring.bytes, ctx.lang),
    );
    let partial = state.scan().is_some_and(|scan| scan.partial) && !state.is_measuring();
    if partial {
        format!("{info} \u{b7} {}", ctx.lang.text(Msg::SpaceMeasuredPartly))
    } else {
        info
    }
}

/// The bar of the drive cut by group with the legend under it, and the chips of what is free now
/// and what would be free after the cleanup.
fn drive_parts<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let palette = ctx.palette;
    let Some(scan) = state.scan() else {
        return Vec::new();
    };
    let volume = state.volume_now().unwrap_or(scan.volume);
    let total = volume.total;
    let free = volume.available.min(total);
    let used = total - free;
    let groups = [Group::Safe, Group::Worktrees, Group::Decide, Group::InUse];
    let group_sizes: Vec<u64> = groups
        .iter()
        .map(|group| state.group_bytes(*group))
        .collect();
    let counted: u64 = group_sizes.iter().sum();
    let rest = ncrs_ui_kit::theme::space::rest(palette);
    let free_color = ncrs_ui_kit::theme::space::free(palette);
    let mut segments: Vec<BarSegment> = groups
        .iter()
        .zip(&group_sizes)
        .map(|(group, bytes)| BarSegment {
            portion: *bytes,
            color: group_color(*group, palette),
        })
        .collect();
    segments.push(BarSegment {
        portion: used.saturating_sub(counted),
        color: rest,
    });
    segments.push(BarSegment {
        portion: free,
        color: free_color,
    });
    let entry = |label: Msg, bytes: u64, color: Color, outlined: bool| LegendEntry {
        label: fill_template(
            ctx.lang.text(Msg::SpaceLegendEntry),
            &[
                ("{label}", ctx.lang.text(label)),
                ("{size}", &size_compact_gb(bytes, ctx.lang)),
            ],
        ),
        color,
        outlined,
    };
    let labels = [
        Msg::SpaceLegendSafe,
        Msg::SpaceLegendWorktrees,
        Msg::SpaceLegendDecide,
        Msg::SpaceLegendInUse,
    ];
    let mut legend: Vec<LegendEntry> = groups
        .iter()
        .zip(labels)
        .zip(&group_sizes)
        .filter(|((group, _), bytes)| {
            **bytes > 0 && !(ctx.store_build && **group == Group::Worktrees)
        })
        .map(|((group, label), bytes)| entry(label, *bytes, group_color(*group, palette), false))
        .collect();
    legend.push(entry(
        Msg::SpaceLegendRest,
        used.saturating_sub(counted),
        rest,
        false,
    ));
    legend.push(entry(Msg::SpaceLegendFree, free, free_color, true));
    let bar = match state.result() {
        Some(done) => {
            let parts = result_parts(state, done, total, palette);
            legend = parts
                .iter()
                .filter(|(_, bytes, _)| *bytes > 0)
                .map(|(label, bytes, color)| {
                    entry(*label, *bytes, *color, *label == Msg::SpaceLegendWasFree)
                })
                .collect();
            result_bar(&parts, palette)
        }
        None => stacked_bar(&segments, palette),
    };
    let mut parts: Vec<Element<'a, Message>> = vec![column![bar, space_legend(&legend, palette)]
        .spacing(spacing::XS)
        .width(DRIVE_BAR_WIDTH)
        .into()];
    if let Some(done) = state.result() {
        let percent = percent_of(used, total);
        parts.push(color_chip(
            &fill_size(Msg::SpaceResultFreeNow, free, ctx.lang),
            palette.success,
            None::<Message>,
        ));
        parts.push(color_chip(
            &fill_size(Msg::SpaceResultBefore, done.free_before, ctx.lang),
            palette.text,
            None::<Message>,
        ));
        parts.push(color_chip(
            &fill_template(
                ctx.lang.text(Msg::SpaceResultPercentUsed),
                &[("{percent}", &percent.to_string())],
            ),
            palette.text,
            None::<Message>,
        ));
        return parts;
    }
    parts.push(color_chip(
        &fill_size(Msg::SpaceResultFreeNow, free, ctx.lang),
        palette.text,
        None::<Message>,
    ));
    let after_cleanup = state.free_after_safe().unwrap_or(free);
    if after_cleanup > free && state.result().is_none() {
        parts.push(color_chip(
            &fill_size(Msg::SpaceFreeAfter, after_cleanup, ctx.lang),
            palette.success,
            None::<Message>,
        ));
    }
    parts
}

/// The head, one line: drive, bar with its legend, chips, and at the right the buttons. The filter
/// shows only while it is in use (the `/` key); after a run only the measure button stays.
pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let in_result = state.result().is_some();
    let idle = !state.is_measuring() && state.running().is_none();
    let heading = state
        .scan()
        .map(|scan| scan.volume_name.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| ctx.lang.text(Msg::SpaceHeading));
    let mut line = row![page_heading(heading, palette)]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center);
    for part in drive_parts(state, ctx) {
        line = line.push(part);
    }
    if let Some(running) = state.running() {
        let fraction = running.done as f32 / running.total.max(1) as f32;
        line = line.push(container(kit::progress_bar(fraction, palette)).width(size::FIELD_WIDE));
    }
    line = line.push(Space::new().width(Length::Fill));
    if state.filter_focused() || !state.filter().is_empty() {
        line = line.push(
            container(text_field(
                ctx.lang.text(Msg::SpaceFilterPlaceholder),
                state.filter(),
                FILTER_ID,
                Some(Message::FilterChanged),
                Message::FilterSubmitted,
                palette,
            ))
            .width(FILTER_WIDTH),
        );
    }
    line = line.push(kit::key_button(
        ctx.lang.text(Msg::SpaceRescan),
        &ctx.keys.label(Shortcut::Rescan),
        (state.running().is_none()).then_some(Message::Rescan),
        Tone::Secondary,
        palette,
    ));
    if !in_result {
        let safe_ticked = state.open_ticked_count(Group::Safe);
        let delete_label = if safe_ticked > 0 {
            fill_size(
                Msg::SpaceDeleteAllSafe,
                state.open_ticked_bytes(Group::Safe),
                ctx.lang,
            )
        } else {
            ctx.lang.text(Msg::SpaceDeleteAllSafePlain).to_owned()
        };
        line = line
            .push(kit::key_button(
                ctx.lang.text(Msg::SpaceAsk),
                &ctx.keys.label(Shortcut::AskHermes),
                Some(Message::AskHermes),
                Tone::Secondary,
                palette,
            ))
            .push(kit::key_button(
                &delete_label,
                &ctx.keys.label(Shortcut::DeleteSafe),
                (idle && safe_ticked > 0).then_some(Message::DeleteSafe),
                Tone::Primary,
                palette,
            ));
    }
    container(line)
        .padding([spacing::XS, spacing::XXL])
        .width(Length::Fill)
        .into()
}

/// The parts of the drive after a run, in the order of the bar: what is left of each group,
/// what the run freed, what is not in a group, and what was free before.
fn result_parts(
    state: &State,
    done: &ResultState,
    total: u64,
    palette: &Palette,
) -> Vec<(Msg, u64, Color)> {
    let left = |group: Group| {
        state
            .group_bytes(group)
            .saturating_sub(state.freed_in(group))
    };
    let in_groups: u64 = [Group::Safe, Group::Worktrees, Group::Decide, Group::InUse]
        .iter()
        .map(|group| left(*group))
        .sum();
    let freed = done.freed();
    let was_free = done.free_before;
    let other = total
        .saturating_sub(in_groups)
        .saturating_sub(freed)
        .saturating_sub(was_free);
    vec![
        (
            Msg::SpaceLegendOther,
            other,
            ncrs_ui_kit::theme::space::rest(palette),
        ),
        (
            Msg::SpaceLegendDecide,
            left(Group::Decide),
            group_color(Group::Decide, palette),
        ),
        (
            Msg::SpaceLegendWorktrees,
            left(Group::Worktrees),
            group_color(Group::Worktrees, palette),
        ),
        (
            Msg::SpaceLegendInUse,
            left(Group::InUse),
            group_color(Group::InUse, palette),
        ),
        (
            Msg::SpaceLegendSafeLeft,
            left(Group::Safe),
            group_color(Group::Safe, palette),
        ),
        (
            Msg::SpaceLegendFreed,
            freed,
            group_color(Group::Safe, palette),
        ),
        (Msg::SpaceLegendWasFree, was_free, palette.dim_text),
    ]
}

/// The bar after a run, with what the run freed in stripes.
fn result_bar<'a>(parts: &[(Msg, u64, Color)], palette: &Palette) -> Element<'a, Message> {
    let free_look = ncrs_ui_kit::theme::space::free(palette);
    let segments: Vec<BarSegment> = parts
        .iter()
        .map(|(label, bytes, color)| BarSegment {
            portion: *bytes,
            color: if *label == Msg::SpaceLegendWasFree {
                free_look
            } else {
                *color
            },
        })
        .collect();
    stacked_bar_striped(&segments, Some(5), palette)
}
