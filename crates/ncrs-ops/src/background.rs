//! Work off the UI thread that goes on where it was asked for: what to do with
//! the answer is written beside the work, not as a message of its own.

use std::sync::{Arc, Mutex, PoisonError};

use iced::Task;

use crate::ctx::FlowCtx;
use crate::delete_flow::{idle, Outcome};
use crate::message::OpsMessage;
use crate::state::Ops;

pub type Step = Box<dyn FnOnce(&mut Ops, &FlowCtx<'_>) -> Outcome + Send>;

/// The rest of a flow, with the answer it waited for. Runs once.
#[derive(Clone)]
pub struct Then {
    /// What the answer is to, for logs and tests.
    pub label: &'static str,
    pub step: Arc<Mutex<Option<Step>>>,
}

impl std::fmt::Debug for Then {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Then").field(&self.label).finish()
    }
}

impl PartialEq for Then {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.step, &other.step)
    }
}

impl Then {
    pub fn run(self, ops: &mut Ops, ctx: &FlowCtx<'_>) -> Outcome {
        let step = self
            .step
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        step.map_or_else(idle, |go_on| go_on(ops, ctx))
    }
}

/// Runs `work` on the blocking pool, so a slow disk cannot freeze the window,
/// and goes on with `then` on the UI thread. A panic in `work` arrives as its
/// text.
pub fn background<T: Send + 'static>(
    label: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
    then: impl FnOnce(&mut Ops, Result<T, String>, &FlowCtx<'_>) -> Outcome + Send + 'static,
) -> Task<OpsMessage> {
    Task::perform(tokio::task::spawn_blocking(work), move |joined| {
        let done = joined.map_err(|panic| panic.to_string());
        let step: Step = Box::new(move |ops, ctx| then(ops, done, ctx));
        OpsMessage::Then(Then {
            label,
            step: Arc::new(Mutex::new(Some(step))),
        })
    })
}
