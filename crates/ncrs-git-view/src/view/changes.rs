//! The diff of the chosen local change, in the middle: a toolbar for the
//! file, a button per hunk, and the end of the file.

use iced::widget::{column, container, responsive, row, Column, Row, Space};
use iced::{alignment, Element, Length};
use ncrs_git::{ChangeKind, DiffHunk, DiffRow, RowKind};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::action_rows::hunk_bar;
use ncrs_ui_kit::format::fit_middle;
use ncrs_ui_kit::git_rows::{diff_note, diff_pair, diff_unified_line, DiffSide, DiffTone};
use ncrs_ui_kit::kit::{compact_button, focused_frame, Tone};
use ncrs_ui_kit::page_scroll::page_scroll;
use ncrs_ui_kit::page_text::{page_heading, page_line};
use ncrs_ui_kit::theme::{self, font_size, size, spacing};

use super::diff_toolbar::{
    bar, change_stepper, file_row, kind_letter, layout_choice, whitespace_choice, FileButtons,
    TOOLBAR_NARROW,
};
use crate::actions::{ChangeSide, LocalChanges};
use crate::ctx::ViewCtx;
use crate::diff_layout::{hunk_title, pairs};
use crate::message::Message;

pub const HUNKS_ID: &str = "git-local-diff";

/// How much of the path the first row of the toolbar shows before the middle of it is cut out.
const PATH_ROOM: f32 = 240.0;

fn tone_of(kind: RowKind) -> DiffTone {
    match kind {
        RowKind::Context => DiffTone::Context,
        RowKind::Added => DiffTone::Added,
        RowKind::Removed => DiffTone::Removed,
    }
}

/// The file with what can be done to it and how it is shown, then where it
/// comes from and the way to the editor: two rows of one line each.
fn toolbar<'a>(local: &'a LocalChanges, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    responsive(move |bounds| toolbar_rows(local, bounds.width < TOOLBAR_NARROW, ctx))
        .height(2.0 * size::COMPARE_BAR)
        .into()
}

fn toolbar_rows<'a>(
    local: &'a LocalChanges,
    narrow: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let Some((side, index)) = local.selected else {
        return Space::new().into();
    };
    let files = match side {
        ChangeSide::Unstaged => &local.unstaged,
        ChangeSide::Staged => &local.staged,
    };
    let Some(file) = files.get(index) else {
        return Space::new().into();
    };
    let (state_text, toggle_label, toggle, hunk_label) = match side {
        ChangeSide::Unstaged => (
            Msg::GitViewChangesUnstaged,
            Msg::GitViewStage,
            Message::Stage(index),
            Msg::GitViewHunkStage,
        ),
        ChangeSide::Staged => (
            Msg::GitViewChangesStaged,
            Msg::GitViewUnstage,
            Message::Unstage(index),
            Msg::GitViewHunkUnstage,
        ),
    };
    let comparison = match side {
        ChangeSide::Unstaged => Msg::GitViewDiffIndexToWorktree,
        ChangeSide::Staged => Msg::GitViewDiffHeadToIndex,
    };
    let total = local.diff.as_ref().map_or(0, |diff| diff.hunks.len());
    let current = local.hunk.min(total.saturating_sub(1));
    let hunk_message = match side {
        ChangeSide::Unstaged => Message::StageHunk(current),
        ChangeSide::Staged => Message::UnstageHunk(current),
    };
    let hunk_tip = local
        .ignore_whitespace
        .then(|| lang.text(Msg::GitViewHunkLockedWhitespace));
    let first = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .push(page_line(
            kind_letter(file.kind).to_owned(),
            font_size::BODY,
            palette.text,
        ))
        .push(
            container(page_heading(
                &fit_middle(&file.path, PATH_ROOM, font_size::ROW),
                palette,
            ))
            .width(Length::Fill)
            .clip(true),
        )
        .extend((!narrow).then(|| {
            page_line(
                lang.text(state_text).to_owned(),
                font_size::SMALL,
                palette.dim_text,
            )
        }))
        .push(compact_button(
            lang.text(toggle_label),
            None,
            Some(toggle),
            Tone::Primary,
            palette,
        ))
        .push(compact_button(
            lang.text(hunk_label),
            hunk_tip,
            (total > 0 && !local.ignore_whitespace && takes_hunks(local)).then_some(hunk_message),
            Tone::Secondary,
            palette,
        ))
        .push(layout_choice(local.unified, ctx))
        .push(whitespace_choice(local.ignore_whitespace, ctx))
        .push(change_stepper(local.hunk, total, narrow, ctx));
    let buttons = FileButtons {
        committed: !file.untracked,
        on_disk: file.kind != ChangeKind::Deleted,
    };
    let sides = fill_template(lang.text(comparison), &[("{path}", &file.path)]);
    column![bar(first.into()), file_row(buttons, sides, ctx)].into()
}

fn side_of(line: Option<&DiffRow>, old: bool) -> DiffSide {
    match line {
        Some(shown) => DiffSide {
            number: if old { shown.old_line } else { shown.new_line },
            content: shown.text.clone(),
            tone: tone_of(shown.kind),
        },
        None => DiffSide {
            number: None,
            content: String::new(),
            tone: DiffTone::Empty,
        },
    }
}

/// The lines of one hunk, in one column or old and new next to each other.
fn hunk_lines<'a>(
    hunk: &'a DiffHunk,
    unified: bool,
    ctx: ViewCtx<'a>,
) -> Vec<Element<'a, Message>> {
    if unified {
        hunk.rows
            .iter()
            .map(|line| {
                diff_unified_line(
                    line.old_line,
                    line.new_line,
                    line.text.clone(),
                    tone_of(line.kind),
                    ctx.palette,
                )
            })
            .collect()
    } else {
        pairs(hunk)
            .into_iter()
            .map(|pair| {
                diff_pair(
                    side_of(pair.left, true),
                    side_of(pair.right, false),
                    ctx.palette,
                )
            })
            .collect()
    }
}

/// "End of file · n lines": the length of the whole file on each side, under
/// each side when they are next to each other. Without a length (a binary or
/// too large file) there is no line.
fn end_of_file<'a>(
    diff: &ncrs_git::FileDiff,
    unified: bool,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let footer = |total: Option<u32>| {
        total.map(|count| {
            diff_note(
                fill_template(
                    ctx.lang.text(Msg::GitViewDiffEndOfFile),
                    &[("{count}", &count.to_string())],
                ),
                ctx.palette,
            )
        })
    };
    if unified {
        footer(diff.new_total)
    } else if diff.old_total.is_none() && diff.new_total.is_none() {
        None
    } else {
        Some(
            row![
                footer(diff.old_total).unwrap_or_else(|| Space::new().into()),
                footer(diff.new_total).unwrap_or_else(|| Space::new().into()),
            ]
            .into(),
        )
    }
}

fn hunk_actions<'a>(
    local: &'a LocalChanges,
    staged: bool,
    index: usize,
    ctx: ViewCtx<'a>,
) -> Vec<Element<'a, Message>> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let locked = local.ignore_whitespace;
    let tip = locked.then(|| lang.text(Msg::GitViewHunkLockedWhitespace));
    let press = |message: Message| (!locked).then_some(message);
    if staged {
        vec![compact_button(
            lang.text(Msg::GitViewHunkUnstage),
            tip,
            press(Message::UnstageHunk(index)),
            Tone::Secondary,
            palette,
        )]
    } else {
        vec![
            compact_button(
                lang.text(Msg::GitViewHunkStage),
                tip,
                press(Message::StageHunk(index)),
                Tone::Secondary,
                palette,
            ),
            compact_button(
                lang.text(Msg::GitViewHunkDiscard),
                tip,
                press(Message::DiscardHunk(index)),
                Tone::DangerOutline,
                palette,
            ),
        ]
    }
}

/// Git takes a single hunk only of a file both sides hold; a new, deleted or
/// renamed file is staged or discarded whole.
fn takes_hunks(local: &LocalChanges) -> bool {
    crate::wip::selected(local).is_some_and(|(_, _, file)| file.kind == ChangeKind::Modified)
}

fn hunks<'a>(local: &'a LocalChanges, has_keys: bool, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some(diff) = &local.diff else {
        return Space::new().into();
    };
    if let Some(preview) = local.preview.as_ref().filter(|_| diff.binary) {
        return super::diff::pictures(preview, ctx);
    }
    let staged = matches!(local.selected, Some((ChangeSide::Staged, _)));
    let takes = takes_hunks(local);
    let current = local.hunk.min(diff.hunks.len().saturating_sub(1));
    let mut rows = Column::new().width(Length::Fill);
    for (index, hunk) in diff.hunks.iter().enumerate() {
        let actions = if takes {
            hunk_actions(local, staged, index, ctx)
        } else {
            Vec::new()
        };
        let mut block =
            Column::new()
                .width(Length::Fill)
                .push(hunk_bar(hunk_title(hunk), actions, palette));
        for line in hunk_lines(hunk, local.unified, ctx) {
            block = block.push(line);
        }
        let ring = index == current && local.diff_open && has_keys;
        rows = rows.push(focused_frame(block, ring, palette));
    }
    if let Some(footer) = end_of_file(diff, local.unified, ctx) {
        rows = rows.push(footer);
    }
    page_scroll(HUNKS_ID, rows.into())
}

/// The middle while a change is open: the toolbar and the hunks.
/// `has_keys`: the diff, not a commit field, has the keyboard.
pub fn diff_view<'a>(
    local: &'a LocalChanges,
    has_keys: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    column![
        toolbar(local, ctx),
        theme::horizontal_rule(ctx.palette.border_inactive),
        hunks(local, has_keys, ctx),
    ]
    .height(Length::Fill)
    .into()
}
