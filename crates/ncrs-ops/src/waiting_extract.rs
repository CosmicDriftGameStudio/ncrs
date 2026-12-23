//! A queued unpack is checked once more before it starts: an archive that was replaced since it
//! was queued is left out and named, so what is unpacked is what the user chose.

use std::path::PathBuf;

use ncrs_core::PanelSide;
use ncrs_i18n::{fill_template, Msg};

use crate::action::Action;
use crate::archive_flow::run_extract_here;
use crate::background::background;
use crate::ctx::FlowCtx;
use crate::delete_flow::{idle, Outcome};
use crate::queue::view::names;
use crate::source_identity::{QueuedIdentities, SourceIdentity};
use crate::state::Ops;
use crate::waiting::{pause_queue_after_failure, without_clear_status, Waiting};
use crate::waiting_delete::{once_read, unchanged_by};

/// Checks, off the UI thread, which archives of a queued unpack are still the ones that were
/// queued: reading them can hang on a network mount. [`queued_extract_checked`] starts it.
pub fn start_queued_extract(
    ops: &mut Ops,
    (archives, side, identities): (Vec<PathBuf>, PanelSide, QueuedIdentities),
) -> Outcome {
    let paths = archives.clone();
    let none_unchanged = vec![false; archives.len()];
    ops.starting = Some(Waiting::Extract {
        archives,
        side,
        identities: QueuedIdentities::known(Vec::new()),
    });
    let task = background(
        "queued unpack",
        move || {
            once_read(identities, paths.len(), |known| {
                unchanged_by(SourceIdentity::of_target, &paths, known)
            })
        },
        move |state, unchanged, ctx| {
            queued_extract_checked(state, &unchanged.unwrap_or(none_unchanged), ctx)
        },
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
    let (kept_pairs, changed): (Vec<_>, Vec<_>) = archives
        .into_iter()
        .zip(unchanged)
        .partition(|(_, is_unchanged)| **is_unchanged);
    let kept: Vec<PathBuf> = kept_pairs.into_iter().map(|(path, _)| path).collect();
    if changed.is_empty() {
        return without_clear_status(run_extract_here(ops, kept, side, ctx));
    }
    let left_out: Vec<PathBuf> = changed.into_iter().map(|(path, _)| path).collect();
    let refusal = Action::ShowError(fill_template(
        ctx.lang.text(Msg::StatusQueuedExtractChanged),
        &[("{names}", &names(&left_out, ctx.lang))],
    ));
    // What waits stays until the user continues: a later job may delete the archive that was
    // left out.
    let (task, mut asked) = if kept.is_empty() {
        idle()
    } else {
        without_clear_status(run_extract_here(ops, kept, side, ctx))
    };
    asked.insert(0, refusal);
    pause_queue_after_failure(ops, ctx.lang, (task, asked))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::with_ctx;

    fn starting_unpack(archives: &[PathBuf]) -> Ops {
        Ops {
            starting: Some(Waiting::Extract {
                archives: archives.to_vec(),
                side: PanelSide::Left,
                identities: QueuedIdentities::known(Vec::new()),
            }),
            ..Ops::default()
        }
    }

    fn identities_of(archives: &[PathBuf]) -> QueuedIdentities {
        QueuedIdentities::known(
            archives
                .iter()
                .map(|path| SourceIdentity::of_target(path))
                .collect(),
        )
    }

    fn checked(identities: QueuedIdentities, archives: &[PathBuf]) -> Vec<bool> {
        once_read(identities, archives.len(), |known| {
            unchanged_by(SourceIdentity::of_target, archives, known)
        })
    }

    #[test]
    fn a_replaced_archive_is_left_out_and_named() {
        let folder = tempfile::tempdir().unwrap();
        let archives = [folder.path().join("old.zip")];
        std::fs::write(&archives[0], "one").unwrap();
        let identities = identities_of(&archives);
        let mut ops = starting_unpack(&archives);
        std::fs::write(&archives[0], "a longer replacement").unwrap();

        let unchanged = checked(identities, &archives);
        assert_eq!(unchanged, [false]);

        ops.waiting.push_back(Waiting::Extract {
            archives: vec![PathBuf::from("later.zip")],
            side: PanelSide::Left,
            identities: QueuedIdentities::known(Vec::new()),
        });
        let (_, asked) = with_ctx(false, |ctx| {
            queued_extract_checked(&mut ops, &unchanged, ctx)
        });
        assert!(ops.starting.is_none());
        assert!(
            ops.queue_paused,
            "what waits stays until the user continues"
        );
        assert!(asked
            .iter()
            .any(|action| matches!(action, Action::ShowError(text) if text.contains("old.zip"))));
    }

    #[test]
    fn an_untouched_archive_passes_the_check() {
        let folder = tempfile::tempdir().unwrap();
        let archives = [folder.path().join("same.zip")];
        std::fs::write(&archives[0], "one").unwrap();
        assert_eq!(checked(identities_of(&archives), &archives), [true]);
    }

    #[test]
    fn one_replaced_archive_is_named_while_the_other_unpacks_and_the_queue_is_held() {
        let folder = tempfile::tempdir().unwrap();
        let (kept, replaced) = (
            folder.path().join("kept.zip"),
            folder.path().join("new.zip"),
        );
        std::fs::write(&kept, "one").unwrap();
        std::fs::write(&replaced, "one").unwrap();
        let mut ops = starting_unpack(&[kept.clone(), replaced.clone()]);
        ops.waiting.push_back(Waiting::Extract {
            archives: vec![PathBuf::from("later.zip")],
            side: PanelSide::Left,
            identities: QueuedIdentities::known(Vec::new()),
        });
        let (_, asked) = with_ctx(false, |ctx| {
            queued_extract_checked(&mut ops, &[true, false], ctx)
        });
        assert_eq!(
            ops.archive_write.as_ref().map(|write| &write.archive),
            Some(&kept)
        );
        assert!(ops.queue_paused);
        assert!(asked
            .iter()
            .any(|action| matches!(action, Action::ShowError(text) if text.contains("new.zip"))));
        assert!(!asked
            .iter()
            .any(|action| matches!(action, Action::ClearStatus)));
    }
}
