//! A queued delete is checked once more before it starts: a source that was replaced since the
//! user confirmed is left out and named.

use std::path::{Path, PathBuf};

use ncrs_i18n::{fill_template, Msg};

use crate::action::Action;
use crate::checked_flow::off_the_ui_thread;
use crate::ctx::FlowCtx;
use crate::delete_flow::{idle, start_delete, Outcome};
use crate::message::OpsMessage;
use crate::queue::view::names;
use crate::source_identity::SourceIdentity;
use crate::state::{Deletion, Ops};
use crate::waiting::{start_next_waiting, without_clear_status, Waiting};

/// Checks, off the UI thread, which sources of a queued delete are still the ones the user
/// confirmed: reading them can hang on a network mount. [`queued_delete_checked`] starts it.
pub fn start_queued_delete(
    ops: &mut Ops,
    (deletion, archive, identities): (Deletion, Option<PathBuf>, Vec<Option<SourceIdentity>>),
) -> Outcome {
    let sources = deletion.sources.clone();
    let checked = identities.clone();
    let none_unchanged = vec![false; sources.len()];
    ops.starting = Some(Waiting::Delete {
        deletion,
        archive,
        identities,
    });
    let task = off_the_ui_thread(
        move || unchanged_sources(&sources, &checked),
        none_unchanged,
        |unchanged| OpsMessage::QueuedDeleteChecked { unchanged },
    );
    (task, Vec::new())
}

/// For each source whether it is still what `identities` says; a source without an identity
/// (on a server, in an archive) is not checked and counts as unchanged.
pub fn unchanged_sources(sources: &[PathBuf], identities: &[Option<SourceIdentity>]) -> Vec<bool> {
    unchanged_by(SourceIdentity::of, sources, identities)
}

/// [`unchanged_sources`] with the way the identity is read given.
pub fn unchanged_by(
    read: fn(&Path) -> Option<SourceIdentity>,
    sources: &[PathBuf],
    identities: &[Option<SourceIdentity>],
) -> Vec<bool> {
    sources
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let confirmed = identities.get(index).copied().flatten();
            confirmed.is_none_or(|identity| read(path) == Some(identity))
        })
        .collect()
}

/// The recheck of the queued delete at the front is back: starts it with the entries that are
/// still the ones the user confirmed; the others are left alone and named.
pub fn queued_delete_checked(ops: &mut Ops, unchanged: &[bool], ctx: &FlowCtx<'_>) -> Outcome {
    let (mut deletion, archive) = match ops.starting.take() {
        Some(Waiting::Delete {
            deletion, archive, ..
        }) if deletion.sources.len() == unchanged.len() => (deletion, archive),
        other => {
            ops.starting = other;
            return idle();
        }
    };
    let (kept, changed): (Vec<_>, Vec<_>) = deletion
        .sources
        .iter()
        .zip(unchanged)
        .partition(|(_, is_unchanged)| **is_unchanged);
    let notice_if_any = (!changed.is_empty()).then(|| {
        let left_out: Vec<PathBuf> = changed.iter().map(|(path, _)| (*path).clone()).collect();
        Action::ShowNotice(fill_template(
            ctx.lang.text(Msg::StatusQueuedDeleteChanged),
            &[("{names}", &names(&left_out, ctx.lang))],
        ))
    });
    deletion.sources = kept.into_iter().map(|(path, _)| path.clone()).collect();
    let Some(left_out_notice) = notice_if_any else {
        return without_clear_status(start_delete(ops, deletion, archive, ctx));
    };
    let (task, mut asked) = if deletion.sources.is_empty() {
        start_next_waiting(ops, ctx)
    } else {
        without_clear_status(start_delete(ops, deletion, archive, ctx))
    };
    asked.push(left_out_notice);
    (task, asked)
}
