use crate::app::*;

impl App {
    /// F8 / Shift+F8: ask before deleting.
    pub(in crate::app) fn open_delete_dialog(&mut self, permanent: bool) -> Task<Message> {
        let side = self.source_side();
        let request = ncrs_ops::DeleteRequest {
            permanent,
            sources: self.action_sources(),
            side,
            in_archive: self.panel(side).archive.is_some(),
        };
        self.with_ops(|ops, _| ncrs_ops::open_delete(ops, request))
    }

    pub(in crate::app) fn confirm_delete(&mut self) -> Task<Message> {
        self.with_ops(ncrs_ops::confirm_delete)
    }

    /// Runs `step` on the file operation flows and then what they ask of the app.
    pub(in crate::app) fn with_ops(
        &mut self,
        step: impl FnOnce(&mut ncrs_ops::Ops, &ncrs_ops::FlowCtx<'_>) -> ncrs_ops::Outcome,
    ) -> Task<Message> {
        let outcome = self.with_ops_ctx(step);
        self.run_ops_outcome(outcome)
    }

    /// Runs `step` on the flows' state, taken out of the app for it since the
    /// context borrows the rest.
    pub(in crate::app) fn with_ops_ctx<R>(
        &mut self,
        step: impl FnOnce(&mut ncrs_ops::Ops, &ncrs_ops::FlowCtx<'_>) -> R,
    ) -> R {
        self.with_ops_and_panels_ctx(|ops, flow, _| step(ops, flow))
    }

    /// As [`Self::with_ops_ctx`], with the panels to read from.
    fn with_ops_and_panels_ctx<R>(
        &mut self,
        step: impl FnOnce(&mut ncrs_ops::Ops, &ncrs_ops::FlowCtx<'_>, &Panels) -> R,
    ) -> R {
        let start_blocked = self.jobs.is_busy() || self.ops.is_busy() || self.ops.has_work_left();
        let transfer_dialog_open = self.ops.transfer_dialog.is_some();
        let permanent_delete_key = self
            .keymap
            .shortcut_label(&Message::Delete { permanent: true });
        let restore_last_key = self
            .keymap
            .shortcut_label(&KeyAction::RestoreLastDeletion.message());
        self.ensure_ai_model();
        let mut ops = std::mem::take(&mut self.ops);
        let outcome = step(
            &mut ops,
            &ncrs_ops::FlowCtx {
                lang: self.lang,
                trash: &self.trash,
                trash_rows: self.trash_rows(),
                jobs_busy: self.jobs.is_busy(),
                start_blocked,
                transfer_dialog_open,
                has_job_error: self.job_error.is_some(),
                sandbox: &self.sandbox,
                source_side: self.source_side(),
                left_archive: self.panel(PanelSide::Left).archive.as_deref(),
                right_archive: self.panel(PanelSide::Right).archive.as_deref(),
                left_server: self.panel(PanelSide::Left).remote().map(|s| s.root_path()),
                right_server: self.panel(PanelSide::Right).remote().map(|s| s.root_path()),
                left_folder: self.panel(PanelSide::Left).path.clone(),
                right_folder: self.panel(PanelSide::Right).path.clone(),
                remote: &self.remote,
                permanent_delete_key,
                restore_last_key,
                index: self
                    .hermes
                    .filing
                    .as_ref()
                    .and_then(FilingModule::query_access)
                    .map(|access| Arc::new(access) as Arc<dyn ncrs_index::SearchIndex>),
                model: self.hermes_model.clone(),
            },
            &self.panels,
        );
        self.ops = ops;
        outcome
    }

    /// As [`Self::with_ops`], with the panels to read from.
    pub(in crate::app) fn with_ops_and_panels(
        &mut self,
        step: impl FnOnce(&mut ncrs_ops::Ops, &ncrs_ops::FlowCtx<'_>, &Panels) -> ncrs_ops::Outcome,
    ) -> Task<Message> {
        let outcome = self.with_ops_and_panels_ctx(step);
        self.run_ops_outcome(outcome)
    }

    pub(in crate::app) fn run_ops_actions(
        &mut self,
        actions: Vec<ncrs_ops::Action>,
    ) -> Task<Message> {
        self.run_ops_outcome((Task::none(), actions))
    }

    fn run_ops_outcome(&mut self, (task, actions): ncrs_ops::Outcome) -> Task<Message> {
        let mut tasks = vec![task.map(Message::from)];
        for action in actions {
            tasks.push(self.run_ops_action(action));
        }
        Task::batch(tasks)
    }

    fn run_ops_action(&mut self, action: ncrs_ops::Action) -> Task<Message> {
        use ncrs_ops::Action as Ask;
        match action {
            Ask::ClearStatus => {
                self.job_error = None;
                self.notice = None;
                Task::none()
            }
            Ask::ShowNotice(text) => self.show_notice(text),
            Ask::ShowError(text) => {
                self.set_status_error(&text);
                Task::none()
            }
            Ask::FocusDialogButton(button) => {
                self.dialog_focus = button;
                Task::none()
            }
            Ask::OpenWithSystem(path) => {
                self.open_with_system(&path);
                Task::none()
            }
            Ask::StartJob(start) => self.start_job(start.job, start.build),
            Ask::StartJobWithProgress(start) => {
                self.start_job_with_progress(start.job, start.build)
            }
            Ask::FinishJob => {
                self.jobs.finish();
                Task::none()
            }
            Ask::SetJobProgress(tick) => {
                self.ops.meter.note(&tick, std::time::Instant::now());
                self.job_progress = Some(tick);
                Task::none()
            }
            Ask::ClearJobProgress => {
                self.job_progress = None;
                Task::none()
            }
            Ask::ClearSelection(side) => {
                self.panel_mut(side).selection.clear();
                Task::none()
            }
            Ask::ReloadSourceThenTarget => {
                self.panels.folder_sizes.clear();
                let source_side = self.source_side();
                let sides = [source_side, source_side.other()];
                Task::batch(sides.map(|each| {
                    let path = self.panel(each).path.clone();
                    self.load(each, path, None)
                }))
            }
            Ask::ReloadPanelsSelecting { folder, name } => {
                self.panels.folder_sizes.clear();
                let tasks = [PanelSide::Left, PanelSide::Right].map(|each| {
                    let path = self.panel(each).path.clone();
                    let select = (path == folder).then(|| OsString::from(name.clone()));
                    self.load(each, path, select)
                });
                Task::batch(tasks)
            }
            Ask::CountJobDone => {
                self.job_done += 1;
                Task::none()
            }
            Ask::ResetJobDone => {
                self.job_done = 0;
                Task::none()
            }
            Ask::LaunchViewCopy {
                path,
                was_executable,
                origin,
            } => {
                let from = match origin {
                    ncrs_ops::ViewOrigin::Archive => CopyOf::Archive,
                    ncrs_ops::ViewOrigin::Server => CopyOf::Server,
                };
                self.launch_external(fs::OpenKind::View, path, None, from, was_executable);
                Task::none()
            }
            Ask::ReloadPanels => {
                self.panels.folder_sizes.clear();
                let tasks = [PanelSide::Left, PanelSide::Right]
                    .map(|each| self.reload_keeping_cursor(each));
                Task::batch(tasks)
            }
            Ask::RenameRefused { from, text } => {
                if !self.panels.refuse_rename(&from, text.clone()) {
                    self.set_status_error(&text);
                }
                Task::none()
            }
            Ask::RenameEnded {
                side,
                from,
                renamed_to,
            } => self.end_rename(side, &from, renamed_to),
            Ask::RenameApplied { from, to } => self.apply_rename(&from, &to),
            Ask::RestartSearch => self.restart_search(),
            Ask::ListTrash => self.list_trash(),
            Ask::CloseQuickOpenAndPalette => {
                Task::batch([self.close_quick_open(), self.close_command_palette()])
            }
            Ask::OpenTrash(side) => self.open_trash_on(side),
            Ask::OpenTrashInFinder => self.open_trash_in_finder(),
            Ask::DropFiles(paths) => {
                if self.blocking_overlay_is_open() {
                    let text = self.lang.text(Msg::StatusDropBusy).to_owned();
                    self.show_notice(text)
                } else {
                    self.copy_external_files_into_active_panel(paths)
                }
            }
            Ask::AbortJob => self.abort_job(),
            Ask::ConfirmQuit => self.confirm_quit_with_job(),
            Ask::TagByPattern {
                side,
                pattern,
                untag,
            } => self.update_panel(PanelMessage::TagByPattern {
                side,
                pattern,
                untag,
            }),
            Ask::GoToPath(text) => self.update_panel(PanelMessage::GoToPathSubmit(text)),
            Ask::EditFile(path) => {
                self.launch_external(fs::OpenKind::Edit, path, None, CopyOf::Nothing, false);
                Task::none()
            }
            Ask::ShowErrorWithFinderPress(text) => {
                self.set_status_error_with_press(
                    &text,
                    Message::Ops(OpsMessage::Trash(TrashMessage::OpenInFinder)),
                );
                Task::none()
            }
        }
    }

    /// The name input closes. After a rename the folder is read again with
    /// the cursor on the new name; the other panel keeps its own cursor.
    fn end_rename(
        &mut self,
        side: PanelSide,
        from: &Path,
        renamed_to: Option<PathBuf>,
    ) -> Task<Message> {
        self.panels.end_rename_of(from);
        let Some(to) = renamed_to else {
            return release_focus();
        };
        self.panels.rename_hits(from, &to);
        self.panels.folder_sizes.clear();
        let name = to.file_name().map(OsStr::to_os_string);
        let other = side.other();
        let own_path = self.panel(side).path.clone();
        let inside_renamed = self
            .panel(other)
            .path
            .strip_prefix(from)
            .ok()
            .map(|rest| to.join(rest));
        let reload_other = match inside_renamed {
            Some(moved) => self.load(other, moved, None),
            None => self.reload_keeping_cursor(other),
        };
        Task::batch([
            release_focus(),
            self.load(side, own_path, name),
            reload_other,
        ])
    }

    /// A rename the user has replaced by another finished: hit lists and sizes
    /// move to the new path and a panel inside the renamed folder follows it.
    fn apply_rename(&mut self, from: &Path, to: &Path) -> Task<Message> {
        self.panels.rename_hits(from, to);
        self.panels.folder_sizes.clear();
        let tasks = [PanelSide::Left, PanelSide::Right].map(|side| {
            let inside_renamed = self
                .panel(side)
                .path
                .strip_prefix(from)
                .ok()
                .map(|rest| to.join(rest));
            match inside_renamed {
                Some(moved) => self.load(side, moved, None),
                None => self.reload_keeping_cursor(side),
            }
        });
        Task::batch(tasks)
    }

    pub(in crate::app) fn update_ops(&mut self, message: OpsMessage) -> Task<Message> {
        self.with_ops(|ops, ctx| ncrs_ops::update(ops, message, ctx))
    }

    // --- the trash ---

    /// Rows of the trash view that fit the window.
    pub(in crate::app) fn trash_rows(&self) -> usize {
        layout::trash_visible_rows(self.window_size, self.favourites_bar_height())
    }

    /// Shows the trash in place of the panel on `side` and reads it. Where the
    /// app cannot read the trash, the Finder opens it instead.
    pub(in crate::app) fn open_trash_on(&mut self, side: PanelSide) -> Task<Message> {
        if self.blocking_overlay_is_open() {
            return Task::none();
        }
        let reach = self.trash.reach();
        if reach == fs::TrashReach::FinderOnly {
            return self.open_trash_in_finder();
        }
        self.close_context_menu();
        self.job_error = None;
        self.notice = None;
        let closed_search = if self.search.open && self.search.side == side {
            self.update_search(SearchMessage::Close)
        } else {
            Task::none()
        };
        self.panels.active = side;
        let listing = self.ops.show_trash(side, reach, &self.trash);
        Task::batch([
            closed_search,
            listing.map(OpsMessage::Trash).map(Message::Ops),
        ])
    }

    /// Reads the trash on the blocking pool; the answer carries the generation,
    /// so a late one finds the view closed or read again.
    fn list_trash(&mut self) -> Task<Message> {
        self.ops
            .list_trash(&self.trash)
            .map(OpsMessage::Trash)
            .map(Message::Ops)
    }

    pub(in crate::app) fn trash_panel(&self, side: PanelSide) -> Element<'_, Message> {
        let Some(view) = self.ops.trash_view.as_ref() else {
            return Space::new().into();
        };
        trash_ui::view(trash_ui::Props {
            view,
            visible_rows: self.trash_rows(),
            is_active: self.panels.active == side,
            panel_width: self.panel_side_width(side),
            lang: self.lang,
            date_format: self.columns.date_format,
            palette: &self.palette,
            finder_key: self
                .keymap
                .shortcut_label(&KeyAction::OpenTrashInFinder.message()),
        })
        .map(Message::from)
    }

    /// Shows the trash folder in the Finder, where the app cannot list it.
    #[cfg(target_os = "macos")]
    fn open_trash_in_finder(&mut self) -> Task<Message> {
        if let Err(reason) = self.launcher.launch(&fs::trash_in_finder_command()) {
            let text = fill_template(
                self.lang.text(Msg::TrashFinderFailed),
                &[("{reason}", &reason)],
            );
            self.set_status_error(&text);
        }
        Task::none()
    }

    /// Only the Finder has a trash the app cannot list; no other platform
    /// offers the action.
    #[cfg(not(target_os = "macos"))]
    fn open_trash_in_finder(&mut self) -> Task<Message> {
        Task::none()
    }

    pub(in crate::app) fn open_pack_prompt(&mut self) -> Task<Message> {
        let (sources, source_side) = (self.action_sources(), self.source_side());
        self.with_ops_and_panels(|ops, ctx, panels| {
            let facts = selection_facts(panels, source_side, sources);
            ncrs_ops::open_pack_prompt(ops, facts, ctx)
        })
    }

    /// `+` and `-`: the pattern prompt of the active panel.
    pub(in crate::app) fn open_tag_pattern_prompt(&mut self, untag: bool) -> Task<Message> {
        if self.overlay_is_open()
            || self.text_field_has_keys()
            || self.search_has_keys()
            || self.trash_has_keys()
            || self.shown_tab != ShownTab::Panels
        {
            return Task::none();
        }
        let parent = self.active_panel().path.clone();
        self.open_prompt(Prompt::tag_pattern(parent, untag))
    }

    /// Cmd/Ctrl+G: the dialog that takes a typed or pasted path for the active
    /// panel.
    pub(in crate::app) fn open_go_to_path_prompt(&mut self) -> Task<Message> {
        if self.overlay_is_open()
            || self.text_field_has_keys()
            || self.search_has_keys()
            || self.trash_has_keys()
            || self.shown_tab != ShownTab::Panels
        {
            return Task::none();
        }
        self.command_line.leave();
        let parent = self.active_panel().path.clone();
        self.open_prompt(Prompt::go_to_path(parent))
    }

    /// "Extract here": the tagged archives, else the one under the cursor.
    pub(in crate::app) fn extract_here(&mut self) -> Task<Message> {
        let archives: Vec<PathBuf> = self
            .action_rows()
            .into_iter()
            .filter(|entry| !entry.is_dir && fs::archive::is_archive_name(&entry.name))
            .map(|entry| entry.path.clone())
            .collect();
        let side = self.panels.active;
        self.with_ops(|ops, ctx| ncrs_ops::start_extract_here(ops, archives, side, ctx))
    }

    /// The rights key or menu entry: the dialog for the tagged entries, else
    /// the one under the cursor. The search and trash views have no entries
    /// of a folder to change.
    pub(in crate::app) fn open_permissions_dialog(&mut self) -> Task<Message> {
        if self.search_has_keys() || self.trash_has_keys() {
            return Task::none();
        }
        let entries: Vec<fs::FileEntry> = self.action_rows().into_iter().cloned().collect();
        let targets = ncrs_ops::targets_of(&entries);
        self.with_ops(|ops, ctx| ncrs_ops::open_permissions(ops, targets, ctx))
    }

    /// The entries to rename together: two or more tagged. With fewer the
    /// rename stays inline on the row.
    pub(in crate::app) fn tagged_entries_to_rename(&self) -> Vec<fs::FileEntry> {
        let panel = self.active_panel();
        if !panel.selection.any_tagged() {
            return Vec::new();
        }
        panel
            .selection
            .ordered(&panel.entries)
            .into_iter()
            .filter(|entry| !entry.is_parent)
            .cloned()
            .collect()
    }

    /// The rename key with two or more entries tagged: one dialog for all.
    pub(in crate::app) fn open_batch_rename_dialog(
        &mut self,
        entries: Vec<fs::FileEntry>,
    ) -> Task<Message> {
        let side = self.panels.active;
        let panel = self.panel(side);
        let folder = panel.path.clone();
        let folder_names = panel
            .entries
            .iter()
            .chain(&panel.compare_hidden)
            .filter(|entry| !entry.is_parent)
            .map(|entry| entry.name.to_string_lossy().into_owned())
            .collect();
        let request = ncrs_ops::BatchRenameRequest {
            side,
            folder,
            entries,
            folder_names,
        };
        self.with_ops(|ops, ctx| ncrs_ops::open_batch_rename(ops, request, ctx))
    }

    /// Stops the running job, see `OpsMessage::AbortJob`.
    pub(in crate::app) fn abort_job(&mut self) -> Task<Message> {
        // The folder size walks do not run through the queue.
        self.panels.stop_folder_size_run();
        if !self.jobs.abort_running() {
            return Task::none();
        }
        self.drop_progress_channel();
        self.with_ops(ncrs_ops::abort_running)
    }

    /// Both halves of the progress channel go together: a sender kept without
    /// its receiver makes every later transfer fail on a closed channel.
    /// Dropping the receiver is also what stops a blocking copy, whose next
    /// tick cannot be sent.
    pub(in crate::app) fn drop_progress_channel(&mut self) {
        self.job_done = 0;
        self.job_progress = None;
        self.progress_rx = None;
        self.progress_tx = None;
    }

    /// F5 / F6: resolve what to transfer and ask before anything starts.
    ///
    /// The rows are resolved here rather than at the confirmation because a
    /// conflict dialog pauses the operation, and by then the selection may
    /// have moved. With a transfer already running the key brings its progress
    /// back instead: one transfer at a time owns the conflict state.
    pub(in crate::app) fn open_transfer_dialog(&mut self, kind: TransferKind) -> Task<Message> {
        self.open_transfer_dialog_to(kind, None)
    }

    pub(in crate::app) fn open_transfer_dialog_to(
        &mut self,
        kind: TransferKind,
        preset: Option<PathBuf>,
    ) -> Task<Message> {
        if !self.changes_allowed() {
            return self.refuse_locked_change();
        }
        let (sources, source_side) = (self.action_sources(), self.source_side());
        self.with_ops_and_panels(|ops, ctx, panels| {
            let facts = selection_facts(panels, source_side, sources);
            ncrs_ops::open_transfer_dialog(ops, kind, preset, facts, ctx)
        })
    }

    #[cfg(test)]
    pub(in crate::app) fn prompt_error(&self, err: &CreateDirError) -> String {
        self.ops.prompt_error(self.lang, err)
    }

    fn progress_sender(&mut self) -> mpsc::UnboundedSender<fs::transfer::Tick> {
        match &self.progress_tx {
            Some(tx) => tx.clone(),
            None => {
                let (created, receiver) = tokio::sync::mpsc::unbounded_channel();
                self.progress_tx = Some(created.clone());
                self.progress_rx = Some(Arc::new(tokio::sync::Mutex::new(receiver)));
                created
            }
        }
    }

    /// The search view is up and its panel is the active one: the keys and the
    /// file actions are the search's. After Tab or a click on the other panel
    /// they are that panel's again, while the search stays on screen.
    /// The trash view is up and its panel is the active one: its keys are
    /// the cursor's.
    pub(in crate::app) fn trash_has_keys(&self) -> bool {
        self.ops.trash_view.is_some() && self.panels.active == self.ops.trash_side
    }

    /// `trash_key` refuses the keys already; the command list and the function bar come past here.
    pub(in crate::app) fn is_refused_by_the_trash(&self, message: &Message) -> bool {
        self.trash_has_keys()
            && KeyAction::ALL
                .iter()
                .any(|action| !action.allowed_over_trash() && action.message() == *message)
    }

    /// Starts the next confirmed job once nothing runs. Called after every
    /// message: the end of any job, whichever feature ran it, frees the queue.
    pub(in crate::app) fn start_next_waiting_job(&mut self) -> Task<Message> {
        if !self.ops.has_work_left() {
            return Task::none();
        }
        self.with_ops(ncrs_ops::start_next_waiting)
    }

    fn show_busy_notice(&mut self) -> Task<Message> {
        let text = ncrs_ops::delete_flow::busy_text(self.lang);
        self.show_notice(text)
    }

    /// Starts the job if nothing runs; a job asked for while another runs is
    /// refused with a notice.
    pub(in crate::app) fn start_job<M>(
        &mut self,
        job: jobs::Job,
        build: impl FnOnce() -> Task<M> + 'static,
    ) -> Task<Message>
    where
        Message: From<M>,
        M: Send + 'static,
    {
        // The queue keeps only the description of a job, never its work: a job
        // queued behind a running one would be lost and would take the place
        // of the next one that is started.
        if !self.changes_allowed() {
            return self.refuse_locked_change();
        }
        if self.jobs.is_busy() {
            return self.show_busy_notice();
        }
        self.ops.quit_confirmed = false;
        self.jobs.enqueue(job);
        self.jobs
            .start_next(move |_| build().map(Message::from))
            .unwrap_or_else(Task::none)
    }

    /// As `start_job`, for work that sends its progress through the channel,
    /// which is made first.
    pub(in crate::app) fn start_job_with_progress<M>(
        &mut self,
        job: jobs::Job,
        build: impl FnOnce(mpsc::UnboundedSender<fs::transfer::Tick>) -> Task<M> + 'static,
    ) -> Task<Message>
    where
        Message: From<M>,
        M: Send + 'static,
    {
        if !self.changes_allowed() {
            return self.refuse_locked_change();
        }
        if self.jobs.is_busy() {
            return self.show_busy_notice();
        }
        let progress_tx = self.progress_sender();
        self.ops.quit_confirmed = false;
        self.jobs.enqueue(job);
        self.jobs
            .start_next(move |_| build(progress_tx).map(Message::from))
            .unwrap_or_else(Task::none)
    }
}
