//! A queued unpack is checked once more before it starts: an archive that was replaced since it
//! was queued is left out and named, so what is unpacked is what the user chose.

use std::path::PathBuf;

use ncrs_core::PanelSide;
use ncrs_i18n::{fill_template, Msg};

use crate::action::Action;
use crate::archive_flow::run_extract_here;
use crate::checked_flow::off_the_ui_thread;
use crate::ctx::FlowCtx;
use crate::delete_flow::{idle, Outcome};
use crate::message::OpsMessage;
use crate::queue::view::names;
use crate::source_identity::SourceIdentity;
use crate::state::Ops;
use crate::waiting::{start_next_waiting, without_clear_status, Waiting};
use crate::waiting_delete::unchanged_sources;

/// Checks, off the UI thread, which archives of a queued unpack are still the ones that were
/// queued: reading them can hang on a network mount. [`queued_extract_checked`] starts it.
pub fn start_queued_extract(
    ops: &mut Ops,
    (archives, side, identities): (Vec<PathBuf>, PanelSide, Vec<Option<SourceIdentity>>),
) -> Outcome {
    let paths = archives.clone();
    let checked = identities.clone();
    let none_unchanged = vec![false; archives.len()];
    ops.starting = Some(Waiting::Extract {
        archives,
        side,
        identities,
    });
    let task = off_the_ui_thread(
        move || unchanged_sources(&paths, &checked),
        none_unchanged,
        |unchanged| OpsMessage::QueuedExtractChecked { unchanged },
    );
    (task, Vec::new())
}

/// The recheck of the queued unpack at the front is back: unpacks the archives that are still
/// the queued ones; the others are left alone and named.
pub fn queued_extract_checked(ops: &mut Ops, unchanged: &[bool], ctx: &FlowCtx<'_>) -> Outcome {
    let (archives, side) = match ops.starting.take() {
        Some(Waiting::Extract { archives, side, .. }) if archives.len() == unchanged.len() => {
            (archives, side)
        }
        other => {
            ops.starting = other;
            return idle();
        }
    };
    let (kept, changed): (Vec<_>, Vec<_>) = archives
        .into_iter()
        .zip(unchanged)
        .partition(|(_, is_unchanged)| **is_unchanged);
    let kept: Vec<PathBuf> = kept.into_iter().map(|(path, _)| path).collect();
    if changed.is_empty() {
        return without_clear_status(run_extract_here(ops, kept, side, ctx));
    }
    let left_out: Vec<PathBuf> = changed.into_iter().map(|(path, _)| path).collect();
    let notice = Action::ShowNotice(fill_template(
        ctx.lang.text(Msg::StatusQueuedExtractChanged),
        &[("{names}", &names(&left_out, ctx.lang))],
    ));
    let (task, mut asked) = if kept.is_empty() {
        start_next_waiting(ops, ctx)
    } else {
        without_clear_status(run_extract_here(ops, kept, side, ctx))
    };
    asked.push(notice);
    (task, asked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::with_ctx;

    fn queued_with_identity(archives: &[PathBuf]) -> Ops {
        let mut ops = Ops::default();
        let identities = archives
            .iter()
            .map(|path| SourceIdentity::of(path))
            .collect();
        ops.starting = Some(Waiting::Extract {
            archives: archives.to_vec(),
            side: PanelSide::Left,
            identities,
        });
        ops
    }

    #[test]
    fn a_replaced_archive_is_left_out_and_named() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("old.zip");
        std::fs::write(&archive, "one").unwrap();
        let mut ops = queued_with_identity(std::slice::from_ref(&archive));
        std::fs::write(&archive, "a longer replacement").unwrap();

        let Waiting::Extract { identities, .. } = ops.starting.as_ref().unwrap() else {
            unreachable!()
        };
        let unchanged = unchanged_sources(std::slice::from_ref(&archive), identities);
        assert_eq!(unchanged, [false]);

        let (_, asked) = with_ctx(false, |ctx| {
            queued_extract_checked(&mut ops, &unchanged, ctx)
        });
        assert!(ops.starting.is_none());
        assert!(asked
            .iter()
            .any(|action| matches!(action, Action::ShowNotice(text) if text.contains("old.zip"))));
    }

    #[test]
    fn an_untouched_archive_passes_the_check() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("same.zip");
        std::fs::write(&archive, "one").unwrap();
        let ops = queued_with_identity(std::slice::from_ref(&archive));
        let Some(Waiting::Extract { identities, .. }) = &ops.starting else {
            unreachable!()
        };
        assert_eq!(
            unchanged_sources(std::slice::from_ref(&archive), identities),
            [true]
        );
    }
}
