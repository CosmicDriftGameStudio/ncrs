use crate::app::*;
use crate::messages::SpaceUndoFailure;
use ncrs_config::panes::PaneKey;
use ncrs_space_view::Action as Ask;

impl App {
    fn space_panes(&self) -> ncrs_space_view::SavedPanes {
        ncrs_space_view::SavedPanes {
            side: self.saved_pane_size(PaneKey::SpaceSide),
            detail: self.saved_pane_size(PaneKey::SpaceDetail),
            log: self.saved_pane_size(PaneKey::SpaceLog),
        }
    }

    fn space_log_dir(&self) -> Option<PathBuf> {
        self.state_path
            .as_deref()
            .and_then(Path::parent)
            .map(|folder| folder.join("space-logs"))
    }

    /// The repositories the Repos tab knows: where worktrees and `target` folders are looked for.
    fn space_repos(&self) -> Vec<PathBuf> {
        ncrs_repos::Store::known(self.repos.as_ref(), self.repos_file().as_deref())
            .map(|store| store.paths())
            .unwrap_or_default()
    }

    pub(in crate::app) fn space_ctx(&self) -> ncrs_space_view::Ctx {
        ncrs_space_view::Ctx {
            lang: self.lang,
            home: self.home.clone(),
            repos: self.space_repos(),
            settings: self.space_settings.clone(),
            processes_known: self.space_processes_known,
            store_build: cfg!(feature = "sandbox"),
            log_dir: self.space_log_dir(),
            trash_can_purge: self.trash.can_purge(),
            can_undo_trash: self.can_undo_trash(),
            changes_allowed: self.changes_allowed(),
            window: self.page_size(),
            panes: self.space_panes(),
            now: self.wall_clock.now(),
            last_scan: self.space_last_scan.clone(),
        }
    }

    pub(in crate::app) fn space_area(&self) -> Container<'_, Message> {
        let content = match &self.space {
            Some(state) => {
                let ctx = ncrs_space_view::ViewCtx {
                    lang: self.lang,
                    palette: &self.palette,
                    window: self.page_size(),
                    panes: self.space_panes(),
                    keys: &self.space_keys,
                    home: &self.home,
                    now: self.wall_clock.now(),
                    store_build: cfg!(feature = "sandbox"),
                    processes_known: self.space_processes_known,
                    trash_can_purge: self.trash.can_purge(),
                    can_undo_trash: self.can_undo_trash(),
                    failure: self.job_error.as_deref(),
                    warn_from_percent: self.space_settings.warn_from_percent,
                    open_key: Some(self.monitor.space.key.as_str()).filter(|key| !key.is_empty()),
                };
                ncrs_space_view::view(state, ctx).map(Message::Space)
            }
            None => Space::new().into(),
        };
        container(content).width(Length::Fill).height(Length::Fill)
    }

    /// Shows the tab, measuring the drive when it was not open.
    pub(in crate::app) fn open_space(&mut self) -> Task<Message> {
        self.space_hint = None;
        self.job_error = None;
        if self.space.is_some() {
            self.shown_tab = ShownTab::Space;
            return Task::none();
        }
        let was_open = self.open_pages();
        let (state, task) = ncrs_space_view::open(&self.space_ctx());
        self.space = Some(state);
        self.follow_opened_pages(was_open);
        self.shown_tab = ShownTab::Space;
        task.map(Message::Space)
    }

    pub(in crate::app) fn close_space(&mut self) {
        let was_open = self.open_pages();
        if let Some(state) = &self.space {
            state.stop_all();
        }
        self.space = None;
        self.space_progress = None;
        self.follow_opened_pages(was_open);
    }

    pub(in crate::app) fn update_space(
        &mut self,
        message: ncrs_space_view::Message,
    ) -> Task<Message> {
        // What went is gone, also when the tab was closed or opened again meanwhile.
        let left = if let ncrs_space_view::Message::RunFinished(finished) = &message {
            self.worktrees_deleted(&finished.log)
        } else {
            Task::none()
        };
        if moves_the_cursor(&message) {
            self.job_error = None;
        }
        let ctx = self.space_ctx();
        let Some(state) = self.space.as_mut() else {
            return left;
        };
        let (task, actions) = ncrs_space_view::update(state, message, &ctx);
        // The actions of one update are one delete, with a trash run for each folder.
        let trash_runs = actions
            .iter()
            .filter(|action| matches!(action, Ask::TrashOwn { .. }))
            .count();
        if trash_runs > 0 && ctx.changes_allowed {
            self.begin_own_delete(trash_runs);
        }
        let asked = actions
            .into_iter()
            .map(|action| self.run_space_action(action));
        Task::batch([left, task.map(Message::Space)].into_iter().chain(asked))
    }

    /// Most rows of a run are caches; only a folder the app knows as a repository is of interest.
    fn worktrees_deleted(&mut self, log: &ncrs_space::RunLog) -> Task<Message> {
        let listed = self.space_repos();
        let gone = log.rows.iter().filter(|row| row.outcome.is_ok());
        let known: Vec<PathBuf> = gone
            .map(|row| &row.path)
            .filter(|path| listed.contains(path) || self.git_tabs.id_of(path).is_some())
            .cloned()
            .collect();
        Task::batch(known.into_iter().map(|path| self.worktree_removed(path)))
    }

    pub(in crate::app) fn run_space_action(&mut self, action: Ask) -> Task<Message> {
        match action {
            Ask::ShowInPanel(folder) => {
                self.shown_tab = ShownTab::Panels;
                self.show_folder_in_active_panel(folder, None)
            }
            Ask::PaneResized(resized) => {
                let key = match resized.id {
                    ncrs_space_view::Split::Side => PaneKey::SpaceSide,
                    ncrs_space_view::Split::Detail => PaneKey::SpaceDetail,
                    ncrs_space_view::Split::Log => PaneKey::SpaceLog,
                };
                self.save_pane_size(key, resized.size)
            }
            Ask::GrantHome => self.update_grant(GrantMessage::Open),
            Ask::Measured(scan) => {
                self.space_last_scan = Some(scan);
                Task::none()
            }
            Ask::ClearJobProgress => {
                self.space_progress = None;
                Task::none()
            }
            Ask::SetJobProgress(tick) => {
                self.space_progress = Some(tick);
                Task::none()
            }
            Ask::TrashOwn {
                root,
                items,
                empty_after,
            } => self.trash_own_files(root, items, empty_after),
            Ask::UndoTrash => self.undo_own_trash(),
            Ask::RefusedLocked => self.refuse_locked_change(),
            Ask::Closed => {
                self.close_space();
                Task::none()
            }
        }
    }

    pub(in crate::app) fn begin_own_delete(&mut self, trash_runs: usize) {
        self.last_own_delete += 1;
        self.last_own_waiting = trash_runs;
        self.last_own_trash.clear();
        self.last_own_batch.clear();
        self.job_error = None;
    }

    fn trash_own_files(
        &mut self,
        root: PathBuf,
        items: Vec<ncrs_filing::execute::OwnTrashItem>,
        empty_after: bool,
    ) -> Task<Message> {
        if !self.changes_allowed() {
            return self.refuse_locked_change();
        }
        let delete = self.last_own_delete;
        let trash = Arc::clone(&self.trash);
        let access = self
            .hermes
            .filing
            .as_ref()
            .and_then(|module| module.sorting_access(Arc::clone(&self.trash)));
        let changed_reason = self.lang.text(Msg::SpaceDecideChanged).to_owned();
        let run_name = self.lang.text(Msg::SpaceDecideTrashRunName).to_owned();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let run = match access {
                        Some(sorting) => sorting.trash_own(&run_name, &root, &items, empty_after),
                        None => ncrs_filing::execute::trash_own_items(
                            None,
                            &run_name,
                            &root,
                            &items,
                            trash.as_ref(),
                            empty_after,
                        ),
                    };
                    let failed = run.refused.first().map(|first| {
                        let reason = match first {
                            ncrs_filing::execute::SkipReason::Failed(detail) => detail.clone(),
                            ncrs_filing::execute::SkipReason::SourceChanged
                            | ncrs_filing::execute::SkipReason::SourceMissing => {
                                changed_reason.clone()
                            }
                            other => other.text(),
                        };
                        (run.refused.len(), reason)
                    });
                    (run.gone, failed, run.batch, run.batch_error, run.purged)
                })
                .await
                .unwrap_or_else(|failure| {
                    (
                        Vec::new(),
                        Some((1, failure.to_string())),
                        None,
                        None,
                        false,
                    )
                })
            },
            move |(paths, failed, batch, batch_error, purged)| Message::SpaceTrashed {
                delete,
                paths,
                failed,
                batch,
                batch_error,
                emptied: purged,
            },
        )
    }

    pub(in crate::app) fn space_trashed(
        &mut self,
        delete: u64,
        paths: Vec<PathBuf>,
        failed: Option<(usize, String)>,
        batch: Option<ncrs_index::BatchId>,
        batch_error: Option<String>,
        emptied: bool,
    ) -> Task<Message> {
        let history_note = batch_error.map(|reason| {
            ncrs_i18n::fill_template(
                self.lang.text(Msg::SpaceDecideHistoryFailed),
                &[("{reason}", &reason)],
            )
        });
        let failed_note = failed.map(|(count, reason)| {
            ncrs_i18n::fill_template(
                self.lang.text(Msg::SpaceDecideTrashFailed),
                &[("{count}", &count.to_string()), ("{reason}", &reason)],
            )
        });
        let shown = match (failed_note, history_note) {
            (Some(failed_text), Some(history_text)) => {
                Some(format!("{failed_text} {history_text}"))
            }
            (Some(text), None) | (None, Some(text)) => Some(text),
            (None, None) => None,
        };
        if let Some(text) = shown {
            self.set_status_error(&text);
        }
        if delete == self.last_own_delete {
            self.last_own_waiting = self.last_own_waiting.saturating_sub(1);
            if !emptied && !paths.is_empty() {
                self.last_own_trash.extend_from_slice(&paths);
                self.last_own_batch.extend(batch);
            }
        }
        self.update_space(ncrs_space_view::Message::Decide(
            ncrs_space_view::DecideMessage::Trashed { paths, emptied },
        ))
    }

    /// The Platz tab is shown with a decide pane or holds a trash run: there the undo command
    /// is the tab's, not the last deletion of the file panels.
    pub(in crate::app) fn space_decide_open(&self) -> bool {
        self.space_shown()
            && self.space.as_ref().is_some_and(|state| {
                // While runs are out the command stays the tab's, so it undoes no panel's delete.
                state.decide().is_some() || self.last_own_waiting > 0 || self.can_undo_trash()
            })
    }

    fn can_undo_trash(&self) -> bool {
        self.last_own_waiting == 0
            && (!self.last_own_trash.is_empty() || !self.last_own_batch.is_empty())
    }

    pub(in crate::app) fn undo_own_trash(&mut self) -> Task<Message> {
        if !self.changes_allowed() {
            return self.refuse_locked_change();
        }
        if self.last_own_waiting > 0 {
            return Task::none();
        }
        self.job_error = None;
        let delete = self.last_own_delete;
        let trash = Arc::clone(&self.trash);
        let wanted = std::mem::take(&mut self.last_own_trash);
        let expected = wanted.len();
        let batches = std::mem::take(&mut self.last_own_batch);
        let access = self
            .hermes
            .filing
            .as_ref()
            .filter(|_| !batches.is_empty())
            .and_then(|module| module.sorting_access(Arc::clone(&self.trash)));
        let unfinished = SpaceUndoFailure {
            reason: String::new(),
            paths: wanted.clone(),
            batches: batches.clone(),
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match access {
                    Some(sorting) => {
                        let (mut undone, mut left) = (0, 0);
                        let mut failure: Option<SpaceUndoFailure> = None;
                        for batch in batches {
                            match sorting.undo(batch) {
                                Ok(report) => {
                                    undone += report.undone;
                                    left += report.left;
                                }
                                Err(reason) => failure
                                    .get_or_insert_with(|| SpaceUndoFailure {
                                        reason,
                                        paths: Vec::new(),
                                        batches: Vec::new(),
                                    })
                                    .batches
                                    .push(batch),
                            }
                        }
                        (undone, left, failure)
                    }
                    None => {
                        match ncrs_filing::execute::restore_own_items(trash.as_ref(), &wanted) {
                            Ok(back) => (back, wanted.len().saturating_sub(back), None),
                            Err(reason) => (
                                0,
                                0,
                                Some(SpaceUndoFailure {
                                    reason,
                                    paths: wanted,
                                    batches,
                                }),
                            ),
                        }
                    }
                })
                .await
                .unwrap_or_else(|failure| {
                    let reason = failure.to_string();
                    (
                        0,
                        0,
                        Some(SpaceUndoFailure {
                            reason,
                            ..unfinished
                        }),
                    )
                })
            },
            move |(undone, left, failure)| Message::SpaceUndone {
                delete,
                undone,
                left: if undone == 0 && left == 0 && failure.is_none() {
                    expected
                } else {
                    left
                },
                failure,
            },
        )
    }

    pub(in crate::app) fn space_undone(
        &mut self,
        delete: u64,
        undone: usize,
        left: usize,
        failure: Option<SpaceUndoFailure>,
    ) -> Task<Message> {
        let left_note = (left > 0).then(|| {
            let template = if left == 1 {
                Msg::SpaceDecideUndoLeftOne
            } else {
                Msg::SpaceDecideUndoLeft
            };
            ncrs_i18n::fill_template(self.lang.text(template), &[("{count}", &left.to_string())])
        });
        let failed = failure.is_some();
        let failure_note = failure.map(|undo| {
            if delete == self.last_own_delete {
                self.last_own_trash.extend(undo.paths);
                self.last_own_batch.extend(undo.batches);
            }
            if undone == 0 {
                return undo.reason;
            }
            let template = if undone == 1 {
                Msg::SpaceDecideUndoneOne
            } else {
                Msg::SpaceDecideUndone
            };
            let back = ncrs_i18n::fill_template(
                self.lang.text(template),
                &[("{count}", &undone.to_string())],
            );
            format!("{back}. {}", undo.reason)
        });
        let notes: Vec<String> = failure_note.into_iter().chain(left_note).collect();
        if !notes.is_empty() {
            self.set_status_error(&notes.join(" "));
        }
        if failed && undone == 0 {
            return Task::none();
        }
        self.update_space(ncrs_space_view::Message::Decide(
            ncrs_space_view::DecideMessage::Undone(undone),
        ))
    }

    /// The name of the drive the home folder lies on.
    pub(in crate::app) fn space_drive_name(&self) -> String {
        self.monitor
            .drive_rows
            .iter()
            .flatten()
            .filter(|drive| self.home.starts_with(&drive.mount))
            .max_by_key(|drive| drive.mount.components().count())
            .map_or_else(|| "/".to_owned(), |drive| drive.name.clone())
    }

    pub(in crate::app) fn apply_space_keys(&mut self, overrides: &ncrs_config::keymap::TabKeys) {
        match crate::space_keys::resolve(overrides, &self.keymap, cfg!(target_os = "macos")) {
            Ok(keys) => self.space_keys = Arc::new(keys),
            Err(problem) => {
                self.space_keys = Arc::default();
                self.report(ConfigProblem::Invalid(
                    ncrs_config::config::ConfigError::Invalid {
                        path: self.config_path.clone().unwrap_or_default(),
                        line: problem.line,
                        reason: problem.reason,
                    },
                ));
            }
        }
    }

    /// What the System page needs of the Platz settings: the threshold, the home folder
    /// and the key that opens the tab.
    pub(in crate::app) fn refresh_space_facts(&mut self) {
        let key = self
            .keymap
            .shortcut_label_of(KeyAction::Space)
            .unwrap_or_default();
        self.monitor.set_space_facts(ncrs_monitor::SpaceFacts {
            warn_from_percent: self.space_settings.warn_from_percent,
            home: Some(self.home.clone()),
            key,
        });
    }

    /// The hourly look at the drive: measured off the UI thread.
    pub(in crate::app) fn measure_space_hint(&self) -> Task<Message> {
        let home = self.home.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || ncrs_monitor::measure_home(&home))
                    .await
                    .ok()
                    .flatten()
            },
            Message::SpaceHintMeasured,
        )
    }

    pub(in crate::app) fn space_hint_measured(
        &mut self,
        volume: Option<ncrs_os_probe::VolumeSpace>,
    ) {
        self.home_volume = volume;
        let drive_name = self.space_drive_name();
        let measured_hint = volume.and_then(|measured| {
            ncrs_monitor::home_disk_hint(measured, &self.space_settings, &drive_name)
        });
        let Some(hint) = measured_hint else {
            self.space_hint = None;
            return;
        };
        if self.space_hint.is_some() {
            self.space_hint = Some(hint);
            return;
        }
        let Some(stamp_file) = self
            .state_path
            .as_deref()
            .map(ncrs_monitor::stamp_file_beside)
        else {
            return;
        };
        let now = chrono::Utc::now().timestamp();
        if ncrs_monitor::load_stamp(&stamp_file).is_due(now) && self.space.is_none() {
            self.space_hint = Some(hint);
            ncrs_monitor::save_stamp(&stamp_file, now);
        }
    }

    pub(in crate::app) fn space_free_text(&self) -> Option<String> {
        let volume = self.home_volume?;
        Some(fill_template(
            self.lang.text(Msg::StatusSpaceFree),
            &[
                (
                    "{free}",
                    &ncrs_ui_kit::format::size_compact_gb(volume.available, self.lang),
                ),
                (
                    "{total}",
                    &ncrs_ui_kit::format::size_compact_gb(volume.total, self.lang),
                ),
            ],
        ))
    }

    /// The used share of the home drive while it is past the warn level, for the bar of every page.
    pub(in crate::app) fn disk_warning_percent(&self) -> Option<u8> {
        self.space_hint.map(|hint| hint.used_percent)
    }

    pub(in crate::app) fn space_hint_badge(&self) -> Option<statusbar::SpaceHintBadge<Message>> {
        let hint = self.space_hint?;
        let percent = hint.used_percent.to_string();
        let key = self.monitor.space.key.as_str();
        let text = if key.is_empty() {
            fill_template(
                self.lang.text(Msg::StatusDiskHint),
                &[("{percent}", &percent)],
            )
        } else {
            fill_template(
                self.lang.text(Msg::StatusDiskHintKey),
                &[("{percent}", &percent), ("{key}", key)],
            )
        };
        Some(statusbar::SpaceHintBadge {
            text,
            tooltip: self.lang.text(Msg::StatusDiskHintTooltip).to_owned(),
            on_press: Message::OpenSpace,
        })
    }
}

/// Whether the running processes can be listed here; looked up once per process.
pub(in crate::app) fn processes_known() -> bool {
    static KNOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KNOWN.get_or_init(|| ncrs_os_probe::running_processes().is_some())
}

/// The keys and the press that clear an old failure, as in the file panes.
fn moves_the_cursor(message: &ncrs_space_view::Message) -> bool {
    use ncrs_space_view::{DecideMessage as Pane, Message as List};
    matches!(
        message,
        List::Up
            | List::Down
            | List::PageUp
            | List::PageDown
            | List::First
            | List::Last
            | List::RowPressed(_)
            | List::Decide(
                Pane::Up
                    | Pane::Down
                    | Pane::PageUp
                    | Pane::PageDown
                    | Pane::First
                    | Pane::Last
                    | Pane::RowPressed(_)
            )
    )
}
