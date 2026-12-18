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
use crate::waiting::{pause_queue_after_failure, without_clear_status, Waiting};
use crate::waiting_delete::unchanged_by;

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
        move || unchanged_by(SourceIdentity::of_target, &paths, &checked),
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

    fn queued_with_identity(archives: &[PathBuf]) -> Ops {
        let mut ops = Ops::default();
        let identities = archives
            .iter()
            .map(|path| SourceIdentity::of_target(path))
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
            panic!("expected a queued unpack")
        };
        let unchanged = unchanged_by(
            SourceIdentity::of_target,
            std::slice::from_ref(&archive),
            identities,
        );
        assert_eq!(unchanged, [false]);

        ops.waiting.push_back(Waiting::Extract {
            archives: vec![PathBuf::from("later.zip")],
            side: PanelSide::Left,
            identities: Vec::new(),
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
        let archive = folder.path().join("same.zip");
        std::fs::write(&archive, "one").unwrap();
        let ops = queued_with_identity(std::slice::from_ref(&archive));
        let Some(Waiting::Extract { identities, .. }) = &ops.starting else {
            panic!("expected a queued unpack")
        };
        assert_eq!(
            unchanged_by(
                SourceIdentity::of_target,
                std::slice::from_ref(&archive),
                identities
            ),
            [true]
        );
    }

    #[test]
    fn an_archive_this_app_is_writing_is_not_checked_later() {
        use crate::state::{ArchiveWrite, ArchiveWriteKind};
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("a.zip");
        std::fs::write(&archive, "one").unwrap();
        let mut ops = Ops {
            archive_write: Some(ArchiveWrite {
                side: PanelSide::Left,
                archive: archive.clone(),
                what: ArchiveWriteKind::CopyIn,
            }),
            ..Ops::default()
        };
        assert!(ops.archive_is_being_written(&archive));
        drop(with_ctx(false, |ctx| {
            crate::archive_flow::start_extract_here(&mut ops, vec![archive], PanelSide::Left, ctx)
        }));
        let Some(Waiting::Extract { identities, .. }) = ops.waiting.front() else {
            panic!("expected a queued unpack")
        };
        assert_eq!(identities, &[None]);
    }

    #[test]
    fn an_archive_a_copy_may_overwrite_is_not_checked_later() {
        let archive = PathBuf::from("/dest/a.zip");
        let mut ops = Ops::default();
        ops.waiting
            .push_back(Waiting::Transfer(crate::waiting::QueuedTransfer {
                kind: ncrs_core::TransferKind::Copy,
                sources: vec![PathBuf::from("/src/a.zip")],
                target: PathBuf::from("/dest"),
                policy: crate::transfer::Policy::Overwrite,
                targets: Vec::new(),
                facts: crate::transfer_flow::TransferFacts::default(),
                source_side: PanelSide::Left,
                staging: None,
            }));
        assert!(ops.archive_is_being_written(&archive));
        assert!(!ops.archive_is_being_written(&PathBuf::from("/elsewhere/a.zip")));
        assert!(
            !ops.archive_is_being_written(&PathBuf::from("/dest/other.zip")),
            "a copy into the folder writes only what it copies"
        );
    }

    #[test]
    fn a_waiting_copy_is_found_under_the_numbered_name_it_will_get() {
        let mut ops = Ops::default();
        ops.waiting
            .push_back(Waiting::Transfer(crate::waiting::QueuedTransfer {
                kind: ncrs_core::TransferKind::Copy,
                sources: vec![PathBuf::from("/one/a.zip"), PathBuf::from("/two/a.zip")],
                target: PathBuf::from("/dest"),
                policy: crate::transfer::Policy::Overwrite,
                targets: Vec::new(),
                facts: crate::transfer_flow::TransferFacts::default(),
                source_side: PanelSide::Left,
                staging: None,
            }));
        let numbered = ncrs_fs::flat_names::flat_names(&[
            PathBuf::from("/one/a.zip"),
            PathBuf::from("/two/a.zip"),
        ]);
        let second = numbered[1].clone().unwrap();
        assert_ne!(second, std::ffi::OsString::from("a.zip"));
        assert!(ops.archive_is_being_written(&PathBuf::from("/dest").join(second)));
    }

    #[cfg(unix)]
    #[test]
    fn an_archive_reached_through_a_link_is_found_by_its_real_path() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let linked = folder.path().join("linked");
        std::os::unix::fs::symlink(&real, &linked).unwrap();
        std::fs::write(real.join("a.zip"), "one").unwrap();
        let mut ops = Ops::default();
        ops.waiting
            .push_back(Waiting::Transfer(crate::waiting::QueuedTransfer {
                kind: ncrs_core::TransferKind::Copy,
                sources: vec![PathBuf::from("/src/a.zip")],
                target: real.canonicalize().unwrap(),
                policy: crate::transfer::Policy::Overwrite,
                targets: Vec::new(),
                facts: crate::transfer_flow::TransferFacts::default(),
                source_side: PanelSide::Left,
                staging: None,
            }));
        assert!(ops.archive_is_being_written(&linked.join("a.zip")));
    }

    #[test]
    fn a_running_unpack_does_not_write_its_archive() {
        use crate::state::{ArchiveWrite, ArchiveWriteKind};
        let archive = PathBuf::from("/x/a.zip");
        let ops = Ops {
            archive_write: Some(ArchiveWrite {
                side: PanelSide::Left,
                archive: archive.clone(),
                what: ArchiveWriteKind::ExtractHere { archives: 1 },
            }),
            ..Ops::default()
        };
        assert!(!ops.archive_is_being_written(&archive));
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
        let mut ops = queued_with_identity(&[kept.clone(), replaced.clone()]);
        ops.waiting.push_back(Waiting::Extract {
            archives: vec![PathBuf::from("later.zip")],
            side: PanelSide::Left,
            identities: Vec::new(),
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
