//! The state changes of the comparison. What reaches outside them comes back
//! as actions.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use iced::Task;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::io_reason::io_reason_text;
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::list_window::ListWindow;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_model::ListModel;
use ncrs_ui_kit::page::question::{Answer, Question};

use crate::action::Action;
use crate::core::{can_delete_in, sync_plan, Choices, Direction, SyncPlan};
use crate::ctx::Ctx;
use crate::message::Message;
use crate::scan::{self, Scan, ScanError};
use crate::state::{AfterSync, Choice, Compare, Folders, Line, Run, StartDialog, SyncDialog};

pub type Outcome = (Task<Message>, Vec<Action>);

/// How many rows of a sync list are shown.
pub const COPY_ROWS: usize = 9;
pub const DELETE_ROWS: usize = 4;

pub fn update(compare: &mut Compare, message: Message, ctx: &Ctx<'_>) -> Outcome {
    let mut actions = Vec::new();
    let task = match message {
        Message::Open => {
            if !ctx.blocking_overlay_open {
                compare.start = Some(StartDialog {
                    folders: Folders {
                        left: ctx.left.to_owned(),
                        right: ctx.right.to_owned(),
                    },
                    question: Question::new(Tone::Primary),
                });
                compare.list = ListModel::default();
                actions.push(Action::CloseContextMenu);
            }
            Task::none()
        }
        Message::Key(key) => key_pressed(compare, key, ctx, &mut actions),
        Message::Pressed(line) => {
            line_pressed(compare, line);
            Task::none()
        }
        Message::Confirm => confirm(compare, ctx, &mut actions),
        Message::Cancel => {
            cancel(compare);
            Task::none()
        }
        Message::Finished { generation, result } => {
            finished(
                compare,
                generation,
                result.map(|found| *found),
                ctx,
                &mut actions,
            );
            Task::none()
        }
        Message::ToggleOnlyDifferences => {
            if let Some(run) = compare.run.as_mut() {
                run.only_differences = !run.only_differences;
                actions.push(Action::MarksChanged);
            }
            Task::none()
        }
        Message::Again if compare.is_ready() => again(compare, ctx, &mut actions),
        Message::Again => Task::none(),
        Message::Done => {
            end(compare, &mut actions);
            Task::none()
        }
        Message::OpenSync(direction) => {
            open_sync(compare, direction);
            Task::none()
        }
        Message::ToggleDelete => {
            toggle_delete(compare);
            show_cursor(compare);
            Task::none()
        }
        Message::SyncScrolled { deletions, delta } => {
            scroll_sync(compare, deletions, delta);
            Task::none()
        }
        Message::PanelsChanged => {
            let left_moved = compare
                .run
                .as_ref()
                .is_some_and(|run| run.folders.left != ctx.left || run.folders.right != ctx.right);
            if left_moved {
                end(compare, &mut actions);
            }
            Task::none()
        }
        Message::OpsIdle { completed } => match compare.after_sync.take() {
            Some(AfterSync::Copying { deletions, side }) if completed && !deletions.is_empty() => {
                compare.after_sync = Some(AfterSync::Deleting);
                actions.push(Action::Delete {
                    side,
                    sources: deletions,
                });
                Task::none()
            }
            Some(AfterSync::Copying { .. } | AfterSync::Deleting) => {
                again(compare, ctx, &mut actions)
            }
            None => Task::none(),
        },
    };
    (task, actions)
}

/// PageUp and PageDown keep one row of what was shown.
const PAGE_STEP: isize = COPY_ROWS.cast_signed() - 1;

fn key_pressed(
    compare: &mut Compare,
    key: PageKey,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let answer = match (key, compare.sync.as_mut(), compare.start.as_mut()) {
        (_, None, None) => return Task::none(),
        (PageKey::Move(step), ..) => {
            let stops = compare.stops();
            compare.list.move_by(step.rows(PAGE_STEP), &stops);
            Answer::Open
        }
        (PageKey::Space, Some(_), _) => {
            toggle_delete(compare);
            Answer::Open
        }
        (PageKey::Space, None, Some(_)) => {
            let stops = compare.stops();
            if let Some(Line::Choice(choice)) = compare.list.cursor(&stops).map(|stop| stop.key) {
                tick(&mut compare.choices, choice);
            }
            Answer::Open
        }
        (_, Some(sync), _) => sync.question.key(key),
        (_, None, Some(start)) => start.question.key(key),
    };
    match answer {
        Answer::Yes => return confirm(compare, ctx, actions),
        Answer::No => cancel(compare),
        Answer::Open => show_cursor(compare),
    }
    Task::none()
}

fn line_pressed(compare: &mut Compare, line: Line) {
    let stops = compare.stops();
    compare.list.move_to(line);
    // Lets the list remember the place, for when the line goes.
    compare.list.move_by(0, &stops);
    if let (Line::Choice(choice), Some(_)) = (line, &compare.start) {
        tick(&mut compare.choices, choice);
    }
    show_cursor(compare);
}

const fn tick(choices: &mut Choices, choice: Choice) {
    let field = match choice {
        Choice::Size => &mut choices.size,
        Choice::Date => &mut choices.date,
        Choice::Content => &mut choices.content,
        Choice::Subfolders => &mut choices.subfolders,
    };
    *field = !*field;
}

/// Brings the line under the cursor into the shown part of its list.
fn show_cursor(compare: &mut Compare) {
    let at = compare.list.index(&compare.stops());
    let Some((_, plan)) = compare.plan() else {
        return;
    };
    let Some(dialog) = compare.sync.as_mut() else {
        return;
    };
    let (copies, deletions) = (plan.copies.len(), plan.deletions.len());
    match at.checked_sub(copies) {
        None => dialog.copy_window.ensure_visible(at, copies, COPY_ROWS),
        Some(deletion) => dialog
            .delete_window
            .ensure_visible(deletion, deletions, DELETE_ROWS),
    }
}

fn confirm(compare: &mut Compare, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    if compare.sync.is_some() {
        confirm_sync(compare, actions);
        Task::none()
    } else if let Some(start) = compare.start.take() {
        let only_differences = compare.run.as_ref().is_some_and(|run| run.only_differences);
        actions.push(Action::MarksChanged);
        start_run(compare, start.folders, only_differences, ctx)
    } else {
        Task::none()
    }
}

fn cancel(compare: &mut Compare) {
    if compare.sync.take().is_none() {
        compare.start = None;
    }
}

/// The look of the button that starts the sync.
pub const fn sync_tone(plan: &SyncPlan) -> Tone {
    if plan.deletions.is_empty() {
        Tone::Primary
    } else {
        Tone::Danger
    }
}

/// With something to delete the dialog stands on Cancel.
fn toggle_delete(compare: &mut Compare) {
    let Some(target) = compare
        .sync
        .zip(compare.run.as_ref())
        .map(|(sync, run)| run.folders.of(sync.direction.target()))
    else {
        return;
    };
    if !can_delete_in(target) {
        return;
    }
    if let Some(dialog) = compare.sync.as_mut() {
        dialog.delete = !dialog.delete;
    }
    let tone = compare
        .plan()
        .map_or(Tone::Primary, |(_, plan)| sync_tone(&plan));
    if let Some(dialog) = compare.sync.as_mut() {
        dialog.question = Question::new(tone);
    }
}

fn end(compare: &mut Compare, actions: &mut Vec<Action>) {
    if compare.run.is_some() {
        actions.push(Action::MarksChanged);
    }
    compare.end();
}

/// Reads the two folders again, with the choices of the dialog.
fn start_run(
    compare: &mut Compare,
    folders: Folders,
    only_differences: bool,
    ctx: &Ctx<'_>,
) -> Task<Message> {
    if let Some(old) = compare.run.take() {
        old.stop.store(true, Ordering::Relaxed);
    }
    compare.generation = compare.generation.wrapping_add(1);
    let generation = compare.generation;
    let stop = Arc::new(AtomicBool::new(false));
    let scanning = Scan {
        pool: Arc::clone(ctx.pool),
        choices: compare.choices,
        stop: Arc::clone(&stop),
    };
    let (left, right) = (folders.left.clone(), folders.right.clone());
    compare.run = Some(Run {
        folders,
        generation,
        stop,
        result: None,
        only_differences,
    });
    Task::perform(scan::compare(scanning, left, right), move |result| {
        Message::Finished {
            generation,
            result: result.map(Box::new),
        }
    })
}

fn again(compare: &mut Compare, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    let Some(run) = compare.run.as_ref() else {
        return Task::none();
    };
    let (folders, only_differences) = (run.folders.clone(), run.only_differences);
    compare.sync = None;
    actions.push(Action::MarksChanged);
    start_run(compare, folders, only_differences, ctx)
}

fn finished(
    compare: &mut Compare,
    generation: u64,
    result: Result<crate::core::Compared, ScanError>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) {
    if compare
        .run
        .as_ref()
        .is_none_or(|run| run.generation != generation)
    {
        return;
    }
    match result {
        Ok(compared) => {
            if let Some(run) = compare.run.as_mut() {
                run.result = Some(compared);
            }
        }
        Err(ScanError::Cancelled) => compare.end(),
        Err(ScanError::Failed(reason)) => end_with_failure(compare, &reason, ctx, actions),
        Err(ScanError::Io { kind, text }) => {
            let reason = io_reason_text(kind, &text, ctx.lang);
            end_with_failure(compare, &reason, ctx, actions);
        }
    }
    actions.push(Action::MarksChanged);
}

fn end_with_failure(compare: &mut Compare, reason: &str, ctx: &Ctx<'_>, actions: &mut Vec<Action>) {
    compare.end();
    actions.push(Action::ShowError(fill_template(
        ctx.lang.text(Msg::CompareFailed),
        &[("{reason}", reason)],
    )));
}

fn open_sync(compare: &mut Compare, direction: Direction) {
    let has_copies = compare
        .compared()
        .is_some_and(|compared| !sync_plan(compared, direction, false).copies.is_empty());
    if !has_copies || !compare.is_ready() {
        return;
    }
    compare.sync = Some(SyncDialog {
        direction,
        delete: false,
        copy_window: ListWindow::default(),
        delete_window: ListWindow::default(),
        question: Question::new(Tone::Primary),
    });
    compare.list = ListModel::default();
}

fn scroll_sync(compare: &mut Compare, deletions: bool, delta: iced::mouse::ScrollDelta) {
    let Some((_, plan)) = compare.plan() else {
        return;
    };
    let Some(dialog) = compare.sync.as_mut() else {
        return;
    };
    let mut unused_cursor = 0;
    if deletions {
        dialog
            .delete_window
            .scroll(delta, plan.deletions.len(), DELETE_ROWS, &mut unused_cursor);
    } else {
        dialog
            .copy_window
            .scroll(delta, plan.copies.len(), COPY_ROWS, &mut unused_cursor);
    }
}

/// The copies go to the copy queue, and the deletes follow once it is done.
fn confirm_sync(compare: &mut Compare, actions: &mut Vec<Action>) {
    let plan = compare.plan();
    compare.sync = None;
    let Some((direction, SyncPlan { copies, deletions })) = plan else {
        return;
    };
    compare.after_sync = Some(AfterSync::Copying {
        deletions: deletions.into_iter().map(|row| row.path).collect(),
        side: direction.target(),
    });
    actions.push(Action::Copy {
        rows: copies
            .into_iter()
            .map(|row| (row.path, row.target_dir))
            .collect(),
    });
}
