//! The mask that lists the running job and the ones that wait behind it: take
//! one out, or have it run earlier or later.

use iced::mouse::ScrollDelta;
use ncrs_ui_kit::list_window::ListWindow;

use crate::action::Action;
use crate::ctx::FlowCtx;
use crate::delete_flow::{actions, idle, Outcome};
use crate::state::Ops;
use crate::waiting::start_next_waiting;

pub mod view;

/// How many waiting jobs the mask shows at once.
pub const VISIBLE_ROWS: usize = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct QueueMask {
    /// 0 is the running job, 1 the one that waits first. Also 1 once the last
    /// waiting one was taken out: then nothing is selected.
    pub cursor: usize,
    pub window: ListWindow,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueueMessage {
    Open,
    Close,
    Move(isize),
    First,
    Last,
    Select(usize),
    /// Has the job under the cursor run one place earlier (-1) or later (1).
    Shift(isize),
    /// Takes the waiting job out of the queue, or stops the running one.
    Remove,
    /// Lets the queue run on after a job failed or was stopped.
    Continue,
    Scrolled(ScrollDelta),
}

impl Ops {
    fn select_job(&mut self, row: usize) {
        let waiting = self.waiting.len();
        if let Some(mask) = self.queue_mask.as_mut() {
            mask.cursor = row.min(waiting);
            mask.window
                .ensure_visible(mask.cursor.saturating_sub(1), waiting, VISIBLE_ROWS);
        }
    }

    /// The first waiting job became the running one. The cursor goes along, so
    /// a key pressed at that moment still means the job it was on. A cursor on
    /// the running job, which has just ended, or on nothing stays on nothing:
    /// the next Remove must not stop a job the user never chose.
    pub fn queue_moved_on(&mut self) {
        let waiting = self.waiting.len();
        let Some(cursor) = self.queue_mask.map(|mask| mask.cursor) else {
            return;
        };
        if cursor == 0 || cursor > waiting + 1 {
            if let Some(mask) = self.queue_mask.as_mut() {
                mask.cursor = waiting + 1;
            }
            return;
        }
        self.select_job(cursor - 1);
    }
}

pub fn update_queue(ops: &mut Ops, message: QueueMessage, ctx: &FlowCtx<'_>) -> Outcome {
    if message == QueueMessage::Open {
        ops.transfer_mask_visible = false;
        ops.queue_mask = Some(QueueMask::default());
        ops.select_job(1);
        return idle();
    }
    let Some(cursor) = ops.queue_mask.map(|mask| mask.cursor) else {
        return idle();
    };
    match message {
        QueueMessage::Open => {}
        QueueMessage::Close => ops.queue_mask = None,
        QueueMessage::Move(delta) => ops.select_job(cursor.saturating_add_signed(delta)),
        QueueMessage::First => ops.select_job(0),
        QueueMessage::Last => ops.select_job(usize::MAX),
        QueueMessage::Select(row) => ops.select_job(row),
        QueueMessage::Shift(delta) => {
            let place = cursor.checked_sub(1);
            let other = place.and_then(|from| from.checked_add_signed(delta));
            if let (Some(from), Some(to)) = (place, other) {
                if from.max(to) < ops.waiting.len() {
                    ops.waiting.swap(from, to);
                    ops.select_job(to + 1);
                }
            }
        }
        QueueMessage::Remove => match cursor.checked_sub(1) {
            Some(place) if place < ops.waiting.len() => {
                ops.waiting.remove(place);
                ops.select_job(cursor);
                // Emptying the queue must not end on the running job, where the
                // next press of the same key would stop it.
                if let Some(mask) = ops.queue_mask.as_mut() {
                    mask.cursor = mask.cursor.max(1);
                }
                if ops.waiting.is_empty() {
                    ops.queue_paused = false;
                }
            }
            // Nothing is selected.
            Some(_) => {}
            None if ops.is_running(ctx) => return actions(vec![Action::AbortJob]),
            None => {}
        },
        QueueMessage::Continue => {
            if ops.queue_is_paused() {
                ops.queue_paused = false;
                return start_next_waiting(ops, ctx);
            }
        }
        QueueMessage::Scrolled(delta) => {
            if let Some(mask) = ops.queue_mask.as_mut() {
                let mut place = cursor.saturating_sub(1);
                mask.window
                    .scroll(delta, ops.waiting.len(), VISIBLE_ROWS, &mut place);
                if cursor > 0 {
                    mask.cursor = place + 1;
                }
            }
        }
    }
    idle()
}

#[cfg(test)]
mod tests;
