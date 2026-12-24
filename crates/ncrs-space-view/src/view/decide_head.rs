//! The head of the decide pane: where in the drive the pane is, the bar of the drive with its
//! legend, and the buttons to measure again and to show the folder in the panel.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Element, Length};
use ncrs_config::keymap::chord_label;
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::Group;
use ncrs_ui_kit::format::{shown_path, size_compact_gb};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::space_legend::{space_legend, LegendEntry};
use ncrs_ui_kit::stacked_bar::{stacked_bar, BarSegment};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use super::list::group_color;
use crate::ctx::ViewCtx;
use crate::decide::DecideState;
use crate::message::{Message, Ui};
use crate::shortcuts::Shortcut;
use crate::state::State;

/// The bar of the drive in the head.
const DRIVE_BAR_WIDTH: f32 = 420.0;

/// The last key of the action: the second of one that ships with a key for the pane.
fn pane_key_label(ctx: ViewCtx<'_>, shortcut: Shortcut) -> String {
    let last = ctx.keys.chords(shortcut).last();
    last.map_or_else(String::new, |(held, key)| chord_label(*held, key))
}

fn part<'a>(label: &str, value: String, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    column![
        page_line(label, font_size::SMALL, ctx.palette.dim_text),
        page_line(value, font_size::BODY, ctx.palette.text),
    ]
    .into()
}

fn breadcrumb<'a>(pane: &DecideState, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let drive = state
        .scan()
        .map(|scan| scan.volume_name.clone())
        .unwrap_or_default();
    let separator = || page_line("\u{203a}", font_size::BODY, ctx.palette.dim_text);
    row![
        part(
            ctx.lang.text(Msg::SpaceDriveLabel),
            format!("{drive} \u{25be}"),
            ctx
        ),
        separator(),
        part(
            ctx.lang.text(Msg::SpaceDecideBreadcrumbGroup),
            ctx.lang.text(Msg::SpaceGroupDecide).to_owned(),
            ctx
        ),
        separator(),
        part(
            ctx.lang.text(Msg::SpaceDecideBreadcrumbFolder),
            shown_path(pane.folder(), ctx.home),
            ctx
        ),
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The bar cut by group, its legend and how full the drive is, small enough for the head.
fn drive<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(scan) = state.scan() else {
        return Space::new().into();
    };
    let volume = state.volume_now().unwrap_or(scan.volume);
    let total = volume.total;
    let free = volume.available.min(total);
    let used = total - free;
    let groups = [Group::Safe, Group::Worktrees, Group::Decide, Group::InUse];
    let sizes: Vec<u64> = groups
        .iter()
        .map(|group| state.group_bytes(*group))
        .collect();
    let counted: u64 = sizes.iter().sum();
    let mut segments: Vec<BarSegment> = groups
        .iter()
        .zip(&sizes)
        .map(|(group, bytes)| BarSegment {
            portion: *bytes,
            color: group_color(*group, palette),
        })
        .collect();
    segments.push(BarSegment {
        portion: used.saturating_sub(counted),
        color: theme::space::rest(palette),
    });
    segments.push(BarSegment {
        portion: free,
        color: theme::space::free(palette),
    });
    let labels = [
        Msg::SpaceLegendSafe,
        Msg::SpaceLegendWorktrees,
        Msg::SpaceLegendDecide,
        Msg::SpaceLegendInUse,
    ];
    let entries: Vec<LegendEntry> = groups
        .iter()
        .zip(labels)
        .zip(&sizes)
        .filter(|((group, _), bytes)| {
            **bytes > 0 && !(ctx.store_build && **group == Group::Worktrees)
        })
        .map(|((group, label), bytes)| LegendEntry {
            label: fill_template(
                ctx.lang.text(Msg::SpaceLegendEntry),
                &[
                    ("{label}", ctx.lang.text(label)),
                    ("{size}", &size_compact_gb(*bytes, ctx.lang)),
                ],
            ),
            color: group_color(*group, palette),
            outlined: false,
        })
        .collect();
    // Only the free size is green: the template is cut where it stands.
    let marker = "\u{1}";
    let used_of = fill_template(
        ctx.lang.text(Msg::SpaceUsedOf),
        &[
            ("{used}", &size_compact_gb(used, ctx.lang)),
            ("{total}", &size_compact_gb(total, ctx.lang)),
            ("{free}", marker),
        ],
    );
    let (before, after) = used_of.split_once(marker).unwrap_or((&used_of, ""));
    let used_line = row![
        page_line(before.to_owned(), font_size::SMALL, palette.text),
        page_line(
            size_compact_gb(free, ctx.lang),
            font_size::SMALL,
            palette.success
        ),
        page_line(after.to_owned(), font_size::SMALL, palette.text),
    ];
    column![
        container(stacked_bar(&segments, palette)).width(DRIVE_BAR_WIDTH),
        row![space_legend(&entries, palette), used_line]
            .spacing(spacing::L)
            .align_y(alignment::Vertical::Center),
    ]
    .spacing(spacing::XS)
    .into()
}

pub fn view<'a>(pane: &'a DecideState, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    container(
        row![
            breadcrumb(pane, state, ctx),
            drive(state, ctx),
            Space::new().width(Length::Fill),
            kit::key_button(
                ctx.lang.text(Msg::SpaceRescan),
                &ctx.keys.label(Shortcut::Rescan),
                (state.running().is_none()).then_some(Message::Ui(Ui::Rescan)),
                Tone::Secondary,
                palette,
            ),
            kit::key_button(
                ctx.lang.text(Msg::SpaceShowInPanel),
                &pane_key_label(ctx, Shortcut::ShowInPanel),
                Some(Message::Ui(Ui::ShowInPanel(
                    pane.panel_path().to_path_buf()
                ))),
                Tone::Secondary,
                palette,
            ),
        ]
        .spacing(spacing::XL)
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::M, spacing::PAGE_INSET])
    .width(Length::Fill)
    .into()
}
