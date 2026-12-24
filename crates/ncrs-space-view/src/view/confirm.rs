//! The question before anything is deleted for good.

use std::path::Path;

use iced::widget::column;
use iced::Element;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog_banded, Confirm, ConfirmButton};
use ncrs_ui_kit::confirm_list::{confirm_list, ConfirmLine, ConfirmSum, LINE_HEIGHT};
use ncrs_ui_kit::format::{shown_path, size_compact_gb};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::size_row::CheckTone;
use ncrs_ui_kit::theme::{self, spacing};

use super::list::group_color;
use crate::confirm::{ConfirmKind, ConfirmState};
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::rows::{DisplayRow, RowKind};
use crate::shortcuts::Shortcut;
use crate::state::State;
use crate::texts::{confirm_name, fill_count, fill_count_size, fill_plural, fill_size, row_check};
use ncrs_i18n::Language;
use ncrs_space::{CatalogId, Group};

/// The lines of the list that show before it scrolls.
const CONFIRM_ROWS_SHOWN: usize = 8;

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The check of a line: the list's short words, but a simulator row says no simulator runs.
fn short_check(row: &DisplayRow, ctx: ViewCtx<'_>) -> Option<String> {
    let (tone, words) = row_check(row, ctx.processes_known, ctx.lang)?;
    if tone != CheckTone::Ok {
        return None;
    }
    if row.kind == RowKind::Catalog(CatalogId::UnavailableSimulators) {
        return Some(ctx.lang.text(Msg::SpaceCheckNoSimulator).to_owned());
    }
    Some(words)
}

/// One line per row of the list that goes, as the list of the tab names it, then one for the
/// merged worktrees: the folders inside a row are not listed one by one.
fn lines(ask: &ConfirmState, state: &State, ctx: ViewCtx<'_>) -> Vec<ConfirmLine> {
    let mut grouped: Vec<(Option<&DisplayRow>, &Path, u64)> = Vec::new();
    for entry in ask.safe.iter().chain(ask.in_use_taken()).chain(&ask.own) {
        let row = state
            .rows()
            .iter()
            .find(|row| row.members.iter().any(|member| member == &entry.path));
        let place = grouped
            .iter()
            .position(|(listed, path, _)| match (listed, row) {
                (Some(known), Some(found)) => known.path == found.path,
                (None, None) => *path == entry.path.as_path(),
                _ => false,
            });
        match place.and_then(|at| grouped.get_mut(at)) {
            Some(found) => found.2 = found.2.saturating_add(entry.size.bytes),
            None => grouped.push((row, entry.path.as_path(), entry.size.bytes)),
        }
    }
    grouped.sort_by_key(|group| std::cmp::Reverse(group.2));
    let worktrees = ask.worktrees_taken();
    let worktree_bytes: u64 = worktrees
        .iter()
        .fold(0, |sum, worktree| sum.saturating_add(worktree.size.bytes));
    let biggest = grouped
        .iter()
        .map(|(_, _, bytes)| *bytes)
        .chain([worktree_bytes])
        .max()
        .unwrap_or(0);
    let mut lines: Vec<ConfirmLine> = grouped
        .into_iter()
        .map(|(row, path, bytes)| {
            let (name, shown, check, color) = match row {
                Some(listed) => (
                    confirm_name(listed, ctx.lang),
                    shown_path(&listed.path, ctx.home),
                    short_check(listed, ctx),
                    group_color(listed.group, ctx.palette),
                ),
                None => (
                    file_name(path),
                    shown_path(path, ctx.home),
                    None,
                    theme::space::safe(ctx.palette),
                ),
            };
            ConfirmLine {
                name,
                path: shown,
                check,
                size_text: size_compact_gb(bytes, ctx.lang),
                fraction: bytes as f32 / biggest.max(1) as f32,
                color,
            }
        })
        .collect();
    if !worktrees.is_empty() {
        lines.push(ConfirmLine {
            name: fill_count(Msg::SpaceResultWorktreesClean, worktrees.len(), ctx.lang),
            path: String::new(),
            check: None,
            size_text: size_compact_gb(worktree_bytes, ctx.lang),
            fraction: worktree_bytes as f32 / biggest.max(1) as f32,
            color: group_color(Group::Worktrees, ctx.palette),
        });
    }
    lines
}

pub fn dialog<'a>(
    ask: &'a ConfirmState,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let bytes = ask.total_bytes();
    let shown_lines = lines(ask, state, ctx);
    let listed_rows = shown_lines
        .len()
        .saturating_sub(usize::from(!ask.worktrees_taken().is_empty()));
    let (title, body, note) = match ask.kind {
        _ if ask.own_only() => (
            fill_size(Msg::SpaceConfirmTitleOwn, bytes, ctx.lang),
            fill_count(Msg::SpaceConfirmBodyOwn, ask.own.len(), ctx.lang),
            None,
        ),
        ConfirmKind::Worktrees => (
            fill_plural(
                Msg::SpaceConfirmWorktreesTitleOne,
                Msg::SpaceConfirmWorktreesTitle,
                ask.count(),
                0,
                ctx.lang,
            ),
            fill_size(Msg::SpaceConfirmWorktreesBody, bytes, ctx.lang),
            None,
        ),
        ConfirmKind::Safe | ConfirmKind::One => (
            fill_size(Msg::SpaceConfirmTitle, bytes, ctx.lang),
            body_with_own(
                body_with_worktrees(
                    fill_plural(
                        Msg::SpaceConfirmBodyOne,
                        Msg::SpaceConfirmBody,
                        listed_rows,
                        0,
                        ctx.lang,
                    ),
                    ask.worktrees_taken().len(),
                    ctx.lang,
                ),
                ask.own.len(),
                ctx.lang,
            ),
            Some(ctx.lang.text(Msg::SpaceConfirmUndone).to_owned()),
        ),
    };
    let sum = ConfirmSum {
        label: ctx
            .lang
            .text(Msg::SpaceConfirmTotal)
            .replace("{size}", "")
            .trim()
            .to_owned(),
        size_text: size_compact_gb(bytes, ctx.lang),
    };
    let scroll_height =
        shown_lines.len().min(CONFIRM_ROWS_SHOWN) as f32 * LINE_HEIGHT + 2.0 * spacing::XS;
    let mut list =
        column![confirm_list(shown_lines, Some(sum), scroll_height, palette,)].spacing(spacing::M);
    if !ask.own_only() {
        list = list.push(kit::dim(ctx.lang.text(Msg::SpaceConfirmRecheck), palette));
    }
    if ask.offers_worktrees(ctx.store_build) {
        let worktree_bytes = ask.worktrees.iter().fold(0, |so_far: u64, worktree| {
            so_far.saturating_add(worktree.size.bytes)
        });
        let label = format!(
            "{} {}",
            ctx.lang.text(Msg::SpaceConfirmWithWorktrees),
            fill_count_size(
                Msg::SpaceConfirmWithWorktreesCount,
                ask.worktrees.len(),
                worktree_bytes,
                ctx.lang
            )
        );
        let checked = if ask.with_worktrees {
            Check::On
        } else {
            Check::Off
        };
        list = list.push(kit::labelled_checkbox(
            checked,
            Some(Message::Ui(Ui::ConfirmWithWorktreesToggled)),
            Some(&label),
            palette,
        ));
    }
    if ask.asks_about_in_use() {
        let held_count = ask.in_use.len() + ask.in_use_worktrees.len();
        let held_bytes = ask
            .in_use
            .iter()
            .map(|entry| entry.size.bytes)
            .chain(
                ask.in_use_worktrees
                    .iter()
                    .map(|worktree| worktree.size.bytes),
            )
            .fold(0, u64::saturating_add);
        let question = if ask.holders.is_empty() {
            ctx.lang.text(Msg::SpaceConfirmInUseUnknown).to_owned()
        } else {
            fill_template(
                ctx.lang.text(Msg::SpaceConfirmInUse),
                &[("{programs}", &ask.holders.join(", "))],
            )
        };
        let label = format!(
            "{question} {}",
            fill_count_size(
                Msg::SpaceConfirmInUseCount,
                held_count,
                held_bytes,
                ctx.lang
            )
        );
        let checked = if ask.with_in_use {
            Check::On
        } else {
            Check::Off
        };
        list = list.push(kit::labelled_checkbox(
            checked,
            Some(Message::Ui(Ui::ConfirmInUseToggled)),
            Some(&label),
            palette,
        ));
    }
    if ask.unknown_use {
        list = list.push(kit::warning_line(
            ctx.lang.text(Msg::SpaceConfirmUnknownUse),
            palette,
        ));
    }
    let delete_key = match ask.kind {
        ConfirmKind::Worktrees => Shortcut::RemoveWorktrees,
        ConfirmKind::Safe | ConfirmKind::One => Shortcut::DeleteSafe,
    };
    confirm_dialog_banded(
        Confirm {
            title,
            body,
            note,
            list: Some(list.into()),
            cancel: ConfirmButton::new(
                ctx.lang.text(Msg::DialogCancel),
                Some(ctx.lang.text(Msg::SpaceKeyNameEscape)),
            ),
            confirm: ConfirmButton {
                label: ask.confirm_label(ctx.lang),
                key: Some(ctx.keys.label(delete_key)).filter(|label| !label.is_empty()),
            },
            tone: Tone::Danger,
            focus: ask.focus.focus(),
            on_cancel: Message::Ui(Ui::Answered(false)),
            on_confirm: Message::Ui(Ui::Answered(true)),
            window: ctx.window,
            lang: ctx.lang,
            size: DialogSize::ConfirmList,
            hint: Some(ctx.lang.text(Msg::SpaceConfirmHint).to_owned()),
        },
        palette,
    )
}

/// Own files go to the trash, not away for good: they get a sentence of their own.
fn body_with_own(body: String, own: usize, lang: Language) -> String {
    if own == 0 {
        return body;
    }
    format!("{body} {}", fill_count(Msg::SpaceConfirmBodyOwn, own, lang))
}

/// The worktrees are removed, not made again: they get a sentence of their own.
fn body_with_worktrees(body: String, worktrees: usize, lang: Language) -> String {
    if worktrees == 0 {
        return body;
    }
    format!(
        "{body} {}",
        fill_count(Msg::SpaceConfirmBodyWorktrees, worktrees, lang)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticked_worktrees_are_named_apart_from_the_folders_made_again() {
        let plain = body_with_worktrees("Diese 6 Ordner.".to_owned(), 0, Language::German);
        assert_eq!(plain, "Diese 6 Ordner.");
        let with = body_with_worktrees("Diese 6 Ordner.".to_owned(), 35, Language::German);
        assert!(with.starts_with("Diese 6 Ordner. 35 gemergte Worktrees (fertige Zweitordner von Git-Projekten) werden samt Branch gelöscht"));
    }
}
