//! Changing permissions: the dialog, then one background job that reports
//! its progress like a copy does.

use std::sync::atomic::Ordering;

use iced::futures::SinkExt as _;
use iced::Task;
use ncrs_fs::permissions::{change_permissions, count_work_reporting, Outcome as Changes};
use ncrs_i18n::{fill_template, Msg};
use ncrs_jobs::{Job, JobKind};
use ncrs_ui_kit::focus::release_focus;

use crate::action::{Action, ProgressJobBuilder, StartProgressJob};
use crate::ctx::FlowCtx;
use crate::delete::{CANCEL_FOCUS, CONFIRM_FOCUS};
use crate::delete_flow::{actions, idle, Outcome};
use crate::message::{OpsMessage, PermissionsMessage};
use crate::permissions::{CountJob, PermissionTarget, PermissionsDialog};
use crate::state::Ops;
use crate::waiting::pause_queue_after_failure;

/// The rights key or the menu entry: ask before anything is changed. Nothing
/// to act on, or a job or another dialog in the way, means nothing happens.
pub fn open_permissions(
    ops: &mut Ops,
    targets: Vec<PermissionTarget>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    if ctx.start_blocked || ops.permissions_dialog.is_some() || targets.is_empty() {
        return idle();
    }
    ops.permissions_dialog = Some(PermissionsDialog::new(targets, cfg!(windows)));
    actions(vec![
        Action::ClearStatus,
        Action::FocusDialogButton(CONFIRM_FOCUS),
    ])
}

/// A message of the dialog.
pub fn update_permissions(ops: &mut Ops, message: PermissionsMessage) -> Outcome {
    let Some(dialog) = ops.permissions_dialog.as_mut() else {
        return idle();
    };
    let was_recursive = dialog.is_recursive();
    match message {
        PermissionsMessage::Toggle(index) => dialog.click(index),
        PermissionsMessage::OctalInput(text) => dialog.type_octal(text),
        PermissionsMessage::Preset(mode) => dialog.apply_preset(mode),
        PermissionsMessage::ToggleContents => dialog.toggle_contents(),
        PermissionsMessage::SetForFiles(choice) => dialog.set_for_files(choice),
        PermissionsMessage::SetForFolders(choice) => dialog.set_for_folders(choice),
        PermissionsMessage::ToggleAdvanced => {
            dialog.toggle_advanced();
            return idle();
        }
        PermissionsMessage::ToggleForeign => {
            dialog.toggle_foreign();
            return idle();
        }
        PermissionsMessage::CountProgress { generation, seen } => {
            dialog.note_count_progress(generation, seen);
            return idle();
        }
        PermissionsMessage::Counted { generation, count } => {
            dialog.finish_count(generation, count);
            return idle();
        }
        PermissionsMessage::Submit => {
            // Into folders there is no undo, so Enter in the field must not apply.
            return if dialog.is_recursive() {
                idle()
            } else {
                confirm(ops)
            };
        }
        PermissionsMessage::Cancel => {
            dialog.stop_count();
            ops.permissions_dialog = None;
            return (release_focus(), Vec::new());
        }
        PermissionsMessage::Confirm => return confirm(ops),
    }
    recount(dialog, was_recursive)
}

/// The boxes or the choices changed: count again when the change goes into
/// folders, and move the focus to the safe button when it starts to.
fn recount(dialog: &mut PermissionsDialog, was_recursive: bool) -> Outcome {
    let focus = (dialog.is_recursive() != was_recursive).then(|| {
        Action::FocusDialogButton(if dialog.is_recursive() {
            CANCEL_FOCUS
        } else {
            CONFIRM_FOCUS
        })
    });
    let task = dialog.begin_count().map_or_else(Task::none, count_task);
    (task, focus.into_iter().collect())
}

fn count_task(job: CountJob) -> Task<OpsMessage> {
    let CountJob {
        generation,
        paths,
        plan,
        stopped,
    } = job;
    Task::run(
        iced::stream::channel(PROGRESS_KEPT, async move |mut output| {
            let running = output.clone();
            let joined = tokio::task::spawn_blocking(move || {
                count_work_reporting(
                    &paths,
                    &plan,
                    &|| stopped.load(Ordering::Relaxed),
                    &|seen| {
                        // A full channel drops a report: the next one is larger.
                        drop(running.clone().try_send(OpsMessage::Permissions(
                            PermissionsMessage::CountProgress { generation, seen },
                        )));
                    },
                )
            })
            .await;
            drop(
                output
                    .send(OpsMessage::Permissions(PermissionsMessage::Counted {
                        generation,
                        count: joined.ok().flatten(),
                    }))
                    .await,
            );
        }),
        std::convert::identity,
    )
}

/// How many progress reports wait for the UI before further ones are dropped.
const PROGRESS_KEPT: usize = 4;

/// Apply: close the dialog and start the job, or only close when nothing was
/// touched.
fn confirm(ops: &mut Ops) -> Outcome {
    if ops
        .permissions_dialog
        .as_ref()
        .is_some_and(|dialog| !dialog.octal_is_valid())
    {
        return idle();
    }
    let Some(mut dialog) = ops.permissions_dialog.take() else {
        return idle();
    };
    dialog.stop_count();
    let Some(plan) = dialog.plan() else {
        return (release_focus(), Vec::new());
    };
    let chosen = dialog.paths();
    ops.permissions_running = true;
    ops.bump_generation();
    let generation = ops.generation;
    let job = Job {
        kind: JobKind::Permissions,
        path: chosen
            .first()
            .and_then(|first| first.parent())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default(),
        total: None,
    };
    let build: ProgressJobBuilder = Box::new(move |progress_tx| {
        Task::perform(
            tokio::task::spawn_blocking(move || change_permissions(&chosen, &plan, &progress_tx)),
            move |joined| OpsMessage::PermissionsDone {
                generation,
                result: joined.map_err(|failure| failure.to_string()),
            },
        )
    });
    (
        release_focus(),
        vec![
            Action::ClearStatus,
            Action::ResetJobDone,
            Action::ClearJobProgress,
            Action::StartJobWithProgress(StartProgressJob { job, build }),
        ],
    )
}

fn permissions_changed_text(ctx: &FlowCtx<'_>, changed: usize) -> String {
    let template = if changed == 1 {
        Msg::PermissionsDoneOne
    } else {
        Msg::PermissionsDone
    };
    fill_template(
        ctx.lang.text(template),
        &[("{count}", &changed.to_string())],
    )
}

/// The job is over. A result of a job that was aborted meanwhile is dropped.
pub fn permissions_done(
    ops: &mut Ops,
    generation: u64,
    result: Result<Changes, String>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    if generation != ops.generation || !ops.permissions_running {
        return idle();
    }
    ops.permissions_running = false;
    ops.bump_generation();
    let mut asked = vec![Action::FinishJob, Action::ClearJobProgress];
    let mut failed = true;
    match result {
        Ok(changes) => match changes.failures.first() {
            None => {
                failed = false;
                asked.push(Action::ShowNotice(permissions_changed_text(
                    ctx,
                    changes.changed,
                )));
            }
            Some(first) => {
                let count = changes.failures.len();
                let name = first
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| first.path.display().to_string());
                let template = if count == 1 {
                    Msg::PermissionsFailedOne
                } else {
                    Msg::PermissionsFailed
                };
                asked.push(Action::ShowError(fill_template(
                    ctx.lang.text(template),
                    &[
                        ("{count}", &count.to_string()),
                        ("{name}", &name),
                        ("{reason}", &first.reason),
                    ],
                )));
            }
        },
        Err(reason) => asked.push(Action::ShowError(reason)),
    }
    asked.extend([Action::ReloadPanels, Action::RestartSearch]);
    let ended = actions(asked);
    if failed {
        pause_queue_after_failure(ops, ctx.lang, ended)
    } else {
        ended
    }
}

/// Stops the change whose job was aborted. `None` when none runs. Entries
/// already changed stay changed, so the panels are read again.
pub fn abort_permissions(ops: &mut Ops) -> Option<Outcome> {
    if !std::mem::take(&mut ops.permissions_running) {
        return None;
    }
    ops.bump_generation();
    Some(actions(vec![Action::ReloadPanels, Action::RestartSearch]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_target() -> PermissionTarget {
        PermissionTarget {
            path: "/home/anna/d".into(),
            is_dir: true,
            mode: Some(0o755),
            owner: Some("anna".into()),
            group: Some("staff".into()),
            read_only: None,
            owned_by_me: true,
        }
    }

    fn ops_with_folder_dialog() -> Ops {
        Ops {
            permissions_dialog: Some(PermissionsDialog::new(vec![folder_target()], false)),
            ..Ops::default()
        }
    }

    fn focus_of(actions: &[Action]) -> Option<usize> {
        actions.iter().find_map(|action| match action {
            Action::FocusDialogButton(button) => Some(*button),
            _ => None,
        })
    }

    #[test]
    fn going_into_the_folders_puts_the_focus_on_cancel_and_leaving_them_back() {
        let mut ops = ops_with_folder_dialog();
        let (_, asked) = update_permissions(&mut ops, PermissionsMessage::ToggleContents);
        assert_eq!(focus_of(&asked), Some(CANCEL_FOCUS));
        let (_, asked_back) = update_permissions(&mut ops, PermissionsMessage::ToggleContents);
        assert_eq!(focus_of(&asked_back), Some(CONFIRM_FOCUS));
    }

    #[test]
    fn enter_in_the_octal_field_does_not_apply_into_folders() {
        let mut ops = ops_with_folder_dialog();
        drop(update_permissions(
            &mut ops,
            PermissionsMessage::ToggleContents,
        ));
        drop(update_permissions(
            &mut ops,
            PermissionsMessage::OctalInput("700".into()),
        ));
        drop(update_permissions(&mut ops, PermissionsMessage::Submit));
        assert!(ops.permissions_dialog.is_some(), "Submit closed the dialog");
        assert!(!ops.permissions_running);
    }

    #[test]
    fn enter_in_the_octal_field_applies_a_flat_change() {
        let mut ops = ops_with_folder_dialog();
        drop(update_permissions(
            &mut ops,
            PermissionsMessage::OctalInput("700".into()),
        ));
        drop(update_permissions(&mut ops, PermissionsMessage::Submit));
        assert!(ops.permissions_dialog.is_none());
        assert!(ops.permissions_running);
    }

    #[test]
    fn cancel_stops_a_running_count() {
        let mut ops = ops_with_folder_dialog();
        drop(update_permissions(
            &mut ops,
            PermissionsMessage::ToggleContents,
        ));
        let job = ops
            .permissions_dialog
            .as_mut()
            .and_then(PermissionsDialog::begin_count)
            .unwrap();
        drop(update_permissions(&mut ops, PermissionsMessage::Cancel));
        assert!(job.stopped.load(Ordering::Relaxed));
        assert!(ops.permissions_dialog.is_none());
    }
}
