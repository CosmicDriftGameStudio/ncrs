//! The right side while the working copy row is chosen: the files not staged
//! and staged, each with its buttons, and the commit box.

use iced::widget::{column, container, row, Column, Space};
use iced::{alignment, Element, Length, Padding, Task};
use ncrs_git::ChangedFile;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::action_rows::{action_row, context_area, ActionRow};
use ncrs_ui_kit::format::{estimated_width, fit_middle};
use ncrs_ui_kit::git_rows::{ref_chip, RefChipKind};
use ncrs_ui_kit::kit::{focused, small_button, Tone};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::page_line;
use ncrs_ui_kit::row_scroll::{row_in_window, row_into_view};
use ncrs_ui_kit::section_head::{section_head_with, SectionHead};
use ncrs_ui_kit::theme::{font_size, spacing};

use super::diff_toolbar::kind_letter;
use super::{
    commit_box, rows_set_in, splitter_between, DETAIL_INSETS, DETAIL_PADDING, ROWS_INSET,
    ROWS_INSET_END,
};
use crate::actions::{ChangeSide, LocalChanges, WipFocus};
use crate::ctx::ViewCtx;
use crate::handlers::current_branch;
use crate::message::Message;
use crate::panes::{Split, FILE_ROW, WIP_HEAD_LINE};
use crate::state::{Area, State};

/// Room the scroll bar and the gaps of a row take from its path.
const ROW_OVERHEAD: f32 = 56.0;

fn file_rows<'a>(
    files: &'a [ChangedFile],
    side: ChangeSide,
    local: &'a LocalChanges,
    (width, active): (f32, bool),
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    Column::with_children(files.iter().enumerate().map(|(index, file)| {
        let mut labels = Vec::new();
        let mut actions = Vec::new();
        let lit = active && local.selected == Some((side, index));
        let mut add = |label: &str, message: Message, tone: Tone| {
            labels.push(label.to_owned());
            let shown_tone = if lit { Tone::OnAccent } else { tone };
            actions.push(small_button(label, Some(message), shown_tone, palette));
        };
        match side {
            ChangeSide::Unstaged => {
                add(
                    lang.text(Msg::GitViewStage),
                    Message::Stage(index),
                    Tone::Secondary,
                );
                if file.untracked {
                    add(
                        lang.text(Msg::GitViewIgnore),
                        Message::IgnoreFile(file.path.clone()),
                        Tone::Secondary,
                    );
                }
                add(
                    lang.text(Msg::GitViewDiscardFile),
                    Message::DiscardFile(index),
                    Tone::DangerOutline,
                );
            }
            ChangeSide::Staged => add(
                lang.text(Msg::GitViewUnstage),
                Message::Unstage(index),
                Tone::Secondary,
            ),
        }
        let trail = vec![
            (format!("+{}", file.added), palette.success),
            (format!("\u{2212}{}", file.removed), palette.error),
        ];
        let taken: f32 = labels
            .iter()
            .map(|label| {
                estimated_width(label, font_size::SMALL) + 2.0 * (spacing::M - 2.0) + spacing::M
            })
            .chain(
                trail
                    .iter()
                    .map(|(count, _)| estimated_width(count, font_size::SMALL) + spacing::M),
            )
            .sum();
        let shown = action_row(
            ActionRow {
                lead: Some((kind_letter(file.kind).to_owned(), palette.text)),
                label: fit_middle(&file.path, width - taken - ROW_OVERHEAD, font_size::BODY),
                trail,
                actions,
                chosen: local.selected == Some((side, index)),
                active,
                on_press: Message::SelectChange(side, index),
            },
            palette,
        );
        let mut line = container(shown).height(FILE_ROW).center_y(FILE_ROW);
        if local.selected == Some((side, index)) {
            line = line.id(CHOSEN_FILE_ID);
        }
        context_area(line.into(), Message::OpenChangeMenu(side, index))
    }))
    .into()
}

fn empty_line<'a>(text: &str, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    container(page_line(
        text.to_owned(),
        font_size::SMALL,
        ctx.palette.dim_text,
    ))
    .padding([0.0, spacing::CELL_PADDING_X])
    .height(FILE_ROW)
    .center_y(FILE_ROW)
    .into()
}

fn header<'a>(
    state: &'a State,
    local: &'a LocalChanges,
    width: f32,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let mut summary = fill_template(
        lang.text(Msg::GitViewWipSummary),
        &[
            (
                "{changed}",
                &(local.unstaged.len() + local.staged.len()).to_string(),
            ),
            ("{staged}", &local.staged.len().to_string()),
        ],
    );
    if let Some(worktree) = state.current_worktree() {
        let template = lang.text(Msg::GitViewWipWorktree);
        let frame = fill_template(template, &[("{path}", "")]);
        let room = width
            - DETAIL_INSETS
            - estimated_width(&format!("{summary} \u{b7} {frame}"), font_size::SMALL);
        let path = worktree.path.display().to_string();
        summary = format!(
            "{summary} \u{b7} {}",
            fill_template(
                template,
                &[("{path}", &fit_middle(&path, room, font_size::SMALL))],
            )
        );
    }
    let line = |content: Element<'a, Message>| {
        container(content)
            .height(WIP_HEAD_LINE)
            .center_y(WIP_HEAD_LINE)
    };
    let head = column![
        line(
            row![
                page_line(
                    lang.text(Msg::GitViewWipOn).to_owned(),
                    font_size::BODY,
                    palette.text
                ),
                ref_chip(current_branch(state), RefChipKind::Head, palette),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center)
            .into()
        ),
        line(page_line(summary, font_size::SMALL, palette.dim_text)),
    ]
    .spacing(spacing::XS);
    container(head).padding(DETAIL_PADDING).into()
}

fn heading<'a>(
    side: ChangeSide,
    local: &'a LocalChanges,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let (title, count, actions) = match side {
        ChangeSide::Unstaged => (
            Msg::GitViewChangesUnstaged,
            local.unstaged.len(),
            vec![
                small_button(
                    lang.text(Msg::GitViewDiscardAll),
                    (!local.unstaged.is_empty()).then_some(Message::DiscardAll),
                    Tone::DangerOutline,
                    palette,
                ),
                small_button(
                    lang.text(Msg::GitViewStageAll),
                    (!local.unstaged.is_empty()).then_some(Message::StageAll),
                    Tone::Secondary,
                    palette,
                ),
            ],
        ),
        ChangeSide::Staged => (
            Msg::GitViewChangesStaged,
            local.staged.len(),
            vec![small_button(
                lang.text(Msg::GitViewUnstageAll),
                (!local.staged.is_empty()).then_some(Message::UnstageAll),
                Tone::Secondary,
                palette,
            )],
        ),
    };
    section_head_with(
        SectionHead {
            title: lang.text(title),
            count,
            open: !local.folded.contains(&side),
            has_focus: false,
            on_toggle: Message::ToggleWipSection(side),
        },
        actions,
        palette,
    )
}

const UNSTAGED_ID: &str = "git-wip-unstaged";
const STAGED_ID: &str = "git-wip-staged";
const CHOSEN_FILE_ID: &str = "git-wip-chosen-file";

const fn list_id(side: ChangeSide) -> &'static str {
    match side {
        ChangeSide::Unstaged => UNSTAGED_ID,
        ChangeSide::Staged => STAGED_ID,
    }
}

/// Scrolls the list of `side` until the chosen file is wholly in view.
pub fn chosen_file_into_view(side: ChangeSide) -> Task<Message> {
    row_into_view(list_id(side), CHOSEN_FILE_ID)
}

/// Where the chosen file of `side` lies in the window now.
pub fn chosen_file_in_window(side: ChangeSide) -> Task<Message> {
    row_in_window(list_id(side), CHOSEN_FILE_ID).map(Message::ChangeRowMeasured)
}

pub fn view<'a>(
    state: &'a State,
    local: &'a LocalChanges,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let has_keys = state.area == Area::Detail;
    let list_ring = |stop: WipFocus| has_keys && !local.diff_open && local.focus == stop;
    let nothing = local.unstaged.is_empty() && local.staged.is_empty();
    let width = super::detail_width(state, ctx);
    let rows_width = width - ROWS_INSET - ROWS_INSET_END;
    let layout = super::layout_of(state, ctx);
    let list = |side: ChangeSide, files: &'a [ChangedFile], stop: WipFocus, empty: Msg| {
        let folded = local.folded.contains(&side);
        let head = heading(side, local, ctx);
        let body: Element<'a, Message> = if folded {
            return rows_set_in(focused(column![head], list_ring(stop), palette));
        } else if files.is_empty() {
            let text = if nothing && side == ChangeSide::Unstaged {
                Msg::GitViewNothingToCommit
            } else {
                empty
            };
            empty_line(lang.text(text), ctx)
        } else {
            page_scroll_padded(
                list_id(side),
                file_rows(files, side, local, (rows_width, list_ring(stop)), ctx),
                Padding::ZERO,
            )
        };
        rows_set_in(focused(column![head, body], list_ring(stop), palette))
    };
    let unstaged = list(
        ChangeSide::Unstaged,
        &local.unstaged,
        WipFocus::Unstaged,
        Msg::GitViewNothingToCommit,
    );
    let staged = list(
        ChangeSide::Staged,
        &local.staged,
        WipFocus::Staged,
        Msg::GitViewStagedEmpty,
    );
    let unstaged_open = !local.folded.contains(&ChangeSide::Unstaged);
    let staged_open = !local.folded.contains(&ChangeSide::Staged);
    let lists: Element<'a, Message> = if layout.has_list_bar() {
        column![
            container(unstaged).height(layout.unstaged_height_shown()),
            splitter_between(Split::Unstaged, state, ctx),
            container(staged).height(Length::Fill),
        ]
        .height(Length::Fill)
        .into()
    } else {
        let fill = |open: bool| if open { Length::Fill } else { Length::Shrink };
        let rest = if unstaged_open || staged_open {
            Length::Shrink
        } else {
            Length::Fill
        };
        column![
            container(unstaged).height(fill(unstaged_open)),
            container(staged).height(fill(staged_open)),
            Space::new().height(rest),
        ]
        .height(Length::Fill)
        .into()
    };
    column![
        header(state, local, width, ctx),
        lists,
        splitter_between(Split::CommitBox, state, ctx),
        commit_box::view(local, has_keys, layout.commit_growth(), ctx),
    ]
    .height(Length::Fill)
    .into()
}
