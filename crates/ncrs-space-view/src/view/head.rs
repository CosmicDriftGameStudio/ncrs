//! The head of the tab, one line: the drive with its bar cut by group, how full it is, the
//! chips of the groups, and at the right the filter and the buttons. After a run only the
//! measure button and the filter stay.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Color, Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::{Group, VolumeSpace};
use ncrs_ui_kit::color_chip::color_chip;
use ncrs_ui_kit::format::size_compact_gb;
use ncrs_ui_kit::kit::{self, text_field, Tone};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::{PageMessage, FILTER_ID};
use ncrs_ui_kit::page_text::page_heading;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::space_legend::{space_legend, LegendEntry};
use ncrs_ui_kit::stacked_bar::{stacked_bar, stacked_bar_striped, BarSegment};
use ncrs_ui_kit::theme::{size, spacing};

use super::list::group_color;
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::shortcuts::Shortcut;
use crate::state::{ResultState, State};
use crate::texts::{fill_size, percent_of};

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
        |measuring| fill_size(Msg::SpaceMeasuring, measuring.progress.bytes, ctx.lang),
    );
    let partial = state.scan().is_some_and(|scan| scan.partial) && !state.is_measuring();
    if partial {
        format!("{info} \u{b7} {}", ctx.lang.text(Msg::SpaceMeasuredPartly))
    } else {
        info
    }
}

const DRIVE_GROUPS: [(Group, Msg); 4] = [
    (Group::Safe, Msg::SpaceLegendSafe),
    (Group::Worktrees, Msg::SpaceLegendWorktrees),
    (Group::Decide, Msg::SpaceLegendDecide),
    (Group::InUse, Msg::SpaceLegendInUse),
];

fn legend_entry(label: Msg, bytes: u64, color: Color, ctx: ViewCtx<'_>) -> LegendEntry {
    LegendEntry {
        label: fill_template(
            ctx.lang.text(Msg::SpaceLegendEntry),
            &[
                ("{label}", ctx.lang.text(label)),
                ("{size}", &size_compact_gb(bytes, ctx.lang)),
            ],
        ),
        color,
        outlined: false,
    }
}

/// The parts of the bar of the drive, the rest and what is free last, and the legend of the groups.
pub fn groups_of_the_drive(
    state: &State,
    volume: VolumeSpace,
    ctx: ViewCtx<'_>,
) -> (Vec<BarSegment>, Vec<LegendEntry>) {
    let palette = ctx.palette;
    let free = volume.available.min(volume.total);
    let mut rest = volume.total - free;
    let mut segments = Vec::new();
    let mut legend = Vec::new();
    for (group, label) in DRIVE_GROUPS {
        let bytes = state.group_bytes(group);
        let color = group_color(group, palette);
        rest = rest.saturating_sub(bytes);
        segments.push(BarSegment {
            portion: bytes,
            color,
        });
        if bytes > 0 && !(ctx.store_build && group == Group::Worktrees) {
            legend.push(legend_entry(label, bytes, color, ctx));
        }
    }
    segments.push(BarSegment {
        portion: rest,
        color: ncrs_ui_kit::theme::space::rest(palette),
    });
    segments.push(BarSegment {
        portion: free,
        color: ncrs_ui_kit::theme::space::free(palette),
    });
    (segments, legend)
}

/// The bar of the drive cut by group with the legend under it, and the chips of what is free now
/// and what would be free after the cleanup.
fn drive_parts<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let palette = ctx.palette;
    let Some(volume) = state.volume_now() else {
        return Vec::new();
    };
    let total = volume.total;
    if total == 0 {
        return Vec::new();
    }
    let free = volume.available.min(total);
    let used = total - free;
    let (segments, mut legend) = groups_of_the_drive(state, volume, ctx);
    let counted: u64 = DRIVE_GROUPS
        .iter()
        .map(|(group, _)| state.group_bytes(*group))
        .sum();
    legend.push(legend_entry(
        Msg::SpaceLegendRest,
        used.saturating_sub(counted),
        ncrs_ui_kit::theme::space::rest(palette),
        ctx,
    ));
    let bar = match state.result() {
        Some(done) => {
            let parts = result_parts(state, done, total, palette);
            legend = parts
                .iter()
                .filter(|(_, bytes, _)| *bytes > 0)
                .map(|(label, bytes, color)| LegendEntry {
                    outlined: *label == Msg::SpaceLegendWasFree,
                    ..legend_entry(*label, *bytes, *color, ctx)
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
    let after_cleanup = state.free_after_chosen().unwrap_or(free);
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
    if state.page.mode() == KeyMode::Field || !state.filter().is_empty() {
        line = line.push(
            container(text_field(
                ctx.lang.text(Msg::SpaceFilterPlaceholder),
                state.filter(),
                FILTER_ID,
                Some(|text| Message::Page(PageMessage::Typed(text))),
                Message::Page(PageMessage::Submitted),
                palette,
            ))
            .width(FILTER_WIDTH),
        );
    }
    line = line.push(kit::key_button(
        ctx.lang.text(Msg::SpaceRescan),
        &ctx.keys.label(Shortcut::Rescan),
        (state.running().is_none()).then_some(Message::Ui(Ui::Rescan)),
        Tone::Secondary,
        palette,
    ));
    container(line)
        .padding([spacing::XS, spacing::PAGE_INSET])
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
