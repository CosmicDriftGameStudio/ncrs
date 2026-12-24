use super::fixed::*;
use crate::app::*;
use ncrs_ui_kit::page::keys::{PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

impl App {
    /// Runs `message` and then the answers of the checks that ran off the UI
    /// thread (the drive menu, and before a job start the target, pack name and staged paste), but not the
    /// jobs those start.
    pub async fn settle_checks_for_test(&mut self, message: Message) {
        use iced_test::futures::futures::StreamExt as _;
        use iced_test::runtime::{task, Action};
        let mut queue = vec![message];
        while let Some(next) = queue.pop() {
            let Some(mut stream) = task::into_stream(self.update(next)) else {
                continue;
            };
            while let Some(action) = stream.next().await {
                if let Action::Output(reported) = action {
                    if is_check_answer(&reported) {
                        queue.push(reported);
                    }
                }
            }
        }
    }

    /// Fixed panels with the connect dialog up.
    pub fn with_connect_dialog(dialog: ncrs_remote::dialog::ConnectDialog) -> Self {
        let mut app = Self::with_fixed_panels();
        app.remote_ui.dialog = Some(dialog);
        app
    }

    /// Fixed panels with the settings tab open on `feature`, with `filing` as
    /// the config says.
    pub fn with_settings_open(feature: crate::messages::SettingsFeature, filing: Filing) -> Self {
        let mut app = Self::with_fixed_panels();
        app.hermes.filing_config = filing;
        let mut state = settings_ui::SettingsState::new(false, Ok(Box::default()), false);
        state.show(feature, None);
        app.settings.page = Some(state);
        app.shown_tab = ShownTab::Settings;
        app
    }

    /// Fixed panels with the settings tab open on `feature`, showing `file`
    /// as the config read when it opened. A config that loads is in effect.
    pub fn with_settings_file(
        feature: crate::messages::SettingsFeature,
        file: Result<Config, ConfigError>,
    ) -> Self {
        let filing = file
            .as_ref()
            .map(|config| config.filing.clone())
            .unwrap_or_default();
        let mut app = Self::with_settings_open(feature, filing);
        if let Ok(config) = &file {
            app.open_programs = config.open.clone();
            app.saved_servers = config.servers.clone();
            app.apply_look(config.clone());
        }
        if let Some(state) = app.settings.page.as_mut() {
            state.type_rows = file
                .as_ref()
                .map(|config| settings_ui::rows_of(&config.open.type_rules()))
                .unwrap_or_default();
            state.file = file.map(Box::new);
        }
        app
    }

    /// Fixed panels with the theme download card up, in the state of `card`.
    pub fn with_theme_fetch_card(card: ThemeFetch) -> Self {
        let mut app = Self::with_fixed_panels();
        app.settings.theme_fetch = Some(card);
        app
    }

    /// The settings tab is open on `feature`, as it is while a page of Hermes
    /// is shown.
    pub fn showing_setting(mut self, feature: crate::messages::SettingsFeature) -> Self {
        let mut state = settings_ui::SettingsState::new(false, Ok(Box::default()), false);
        state.feature = feature;
        self.settings.page = Some(state);
        self.shown_tab = ShownTab::Settings;
        self
    }

    /// The own-server dialog is waiting for the answer of "Test connection",
    /// without a request going out.
    #[cfg(feature = "media-tools")]
    pub fn asking_ai_server(mut self) -> Self {
        if let Some(state) = self.settings.page.as_mut() {
            state.ai_check = ncrs_settings::settings::AiCheck::Asking;
        }
        self
    }

    /// The page of Hermes the open settings tab shows, if any.
    pub fn open_hermes_page(&self) -> Option<HermesPage> {
        self.settings.page.as_ref().and(self.hermes.open_page())
    }

    pub fn rules_for_test(&self) -> Option<&crate::rules_page::RulesPage> {
        self.hermes.rules.as_ref()
    }

    /// Fixed panels with the filing page up, its one target holding the rules
    /// in the state of `view`.
    pub fn with_rules(view: crate::rules_page::RulesPage) -> Self {
        let mut app = Self::with_fixed_panels();
        app.set_idle_hermes_status();
        app.hermes.filing_config.targets = vec![main_target_for_test()];
        app.hermes.sorting = Some(Default::default());
        app.hermes.rules = Some(view);
        app.showing_setting(crate::messages::SettingsFeature::Hermes)
    }

    /// A ready, idle Hermes module, so the status line of the filing pages
    /// shows its sentence.
    fn set_idle_hermes_status(&mut self) {
        let mut idle = ncrs_pipeline::Snapshot::off();
        idle.state = ncrs_pipeline::RunnerState::Idle;
        self.hermes
            .filing_status
            .set_snapshot(idle, self.wall_clock.now());
    }

    /// `count` files of one source wait for an answer.
    pub fn with_questions(mut self, count: usize) -> Self {
        let asked = ncrs_hermes_ui::filing_status::SourceQuestions {
            source: PathBuf::from("/home/test/Scans"),
            count,
        };
        self.hermes.filing_status.questions_arrived(Ok(vec![asked]));
        self
    }

    /// The files the index leaves out of Hermes, listed on the read errors page.
    pub fn with_excluded_files(mut self, files: Vec<PathBuf>) -> Self {
        self.hermes.filing_status.excluded_arrived(Ok(files));
        self
    }

    /// Every group of the read errors page folded open.
    pub fn with_every_read_error_group_open(mut self) -> Self {
        let open_all = crate::messages::Message::HermesList(ncrs_hermes_ui::ListMessage::OpenAll);
        drop(self.update(open_all));
        self
    }

    /// The size on disk of a file of the read errors page, without a file to measure.
    pub fn with_read_error_size(mut self, file: PathBuf, bytes: u64) -> Self {
        self.hermes
            .filing_status
            .read_errors_mut()
            .set_size(file, bytes);
        self
    }

    /// The keyboard in the open Hermes page, its cursor on the stop with this number.
    pub fn with_cursor_on_row(mut self, row: usize) -> Self {
        drop(self.update(crate::messages::Message::Settings(
            crate::messages::SettingsMessage::SetFocus(ncrs_settings::focus::Focus::in_rows(0)),
        )));
        let steps = std::iter::once(Step::First).chain(std::iter::repeat_n(Step::Down, row));
        for step in steps {
            let key = PageMessage::Key(PageKey::Move(step));
            drop(self.update(crate::messages::Message::HermesList(
                ncrs_hermes_ui::ListMessage::Page(key),
            )));
        }
        self
    }

    /// The PDF library could not be loaded; `searched` is where it was looked for.
    pub fn with_pdf_library_missing(mut self, searched: PathBuf) -> Self {
        self.hermes.pdf_library_missing = Some(searched);
        self
    }

    pub fn saved_queries_generation_for_test(&self) -> u64 {
        self.hermes.saved_queries_generation
    }

    /// The search view up over `filters`, which `hits_below` builds from the
    /// folder of the search, as if the filing had an index to ask.
    pub fn with_search_filters(
        query: &str,
        hits_below: impl FnOnce(&Path) -> SearchFilters,
    ) -> Self {
        Self::with_fixed_panels().searching_filters_for_test(query, hits_below)
    }

    /// `with_search_filters` on an app that is already set up.
    pub fn searching_filters_for_test(
        mut self,
        query: &str,
        hits_below: impl FnOnce(&Path) -> SearchFilters,
    ) -> Self {
        let app = &mut self;
        // The home the README screenshots use, so the search shows the same paths.
        app.panels.left.path = PathBuf::from("/Users/alex/Documents");
        drop(app.update(Message::OpenSearch));
        let root = app.panel(PanelSide::Left).path.clone();
        app.refresh_search_rows();
        let rows = app.search.rows;
        if let Some(view) = app.search.view.as_mut() {
            view.query = query.to_owned();
            view.in_files = true;
            view.filters = Some(hits_below(&root));
            view.mirror_index(rows);
        }
        self
    }

    pub fn search_rows_for_test(&self) -> usize {
        self.search.rows
    }

    pub fn search_for_test_mut(&mut self) -> Option<&mut SearchView> {
        self.search.view.as_mut()
    }

    pub fn tags_for_test(&self) -> Option<&TagsPage> {
        self.hermes.tags.as_ref()
    }

    pub fn tags_generation_for_test(&self) -> u64 {
        self.hermes.tags_generation
    }

    pub fn tag_exceptions_for_test(&self) -> &TagExceptions {
        &self.tag_exceptions
    }

    /// Fixed panels with the tags page up, in the state of `page`.
    pub fn with_tags(page: TagsPage) -> Self {
        let mut app = Self::with_fixed_panels();
        app.hermes.tags = Some(page);
        app.showing_setting(crate::messages::SettingsFeature::Tags)
    }

    pub fn tags_menu_is_open_for_test(&self) -> bool {
        self.hermes.tags.is_some() && self.hermes.list.menu().is_some()
    }

    pub fn with_tag_group_open(mut self, group: crate::file_list_tags::TagGroup) -> Self {
        let head = ncrs_hermes_ui::Line::TagGroup(group);
        self.hermes.list.list_mut().set_open(head, false, true);
        self
    }

    pub fn saved_queries_for_test(&self) -> Option<&SavedQueries> {
        self.hermes.saved_queries.as_ref()
    }

    /// Fixed panels with the saved queries page up, in the state of `view`.
    pub fn with_saved_queries(view: SavedQueries) -> Self {
        let mut app = Self::with_fixed_panels();
        app.hermes.saved_queries = Some(view);
        app.showing_setting(crate::messages::SettingsFeature::Reports)
    }

    /// A Hermes module that is switched on but has no index yet, so its pages
    /// open and complain instead of reading anything.
    pub fn with_starting_hermes_for_test(mut self) -> Self {
        self.hermes.filing = Some(FilingModule::in_phase(Phase::Starting));
        self
    }

    /// A ready Hermes module without an index, so Quick Open asks for documents.
    pub fn with_ready_hermes_for_test(mut self) -> Self {
        self.hermes.filing = Some(FilingModule::in_phase_with_index(Phase::Ready, false));
        self
    }

    /// Opens Quick Open, ranks `files` for `query` and types the text, as the
    /// field would. Hands the answer to the full-text search back to `update`.
    pub fn type_into_quick_open_for_test(&mut self, query: &str) {
        drop(
            self.update(Message::QuickOpen(QuickOpenMessage::QueryChanged(
                query.to_owned(),
            ))),
        );
        self.rank_quick_open_for_test();
    }

    /// Finishes the name ranking the way its background task would.
    fn rank_quick_open_for_test(&mut self) {
        if let Some(quick_open) = self.quick_open.as_mut() {
            quick_open.rank_now();
        }
    }

    pub fn deliver_documents_for_test(
        &mut self,
        result: Result<Vec<crate::filing::FoundDocument>, String>,
    ) {
        let Some(quick_open) = self.quick_open.as_ref() else {
            return;
        };
        let message = QuickOpenMessage::DocumentsFound {
            walk_generation: quick_open.walk_generation(),
            generation: quick_open.documents_generation(),
            result,
        };
        drop(self.update(Message::QuickOpen(message)));
    }

    pub fn quick_open_for_test(&self) -> Option<&QuickOpen> {
        self.quick_open.as_ref()
    }

    /// Opens Quick Open as Cmd/Ctrl+P does and fills it as a finished walk
    /// over `files` (relative to the active panel's directory) would, ranked
    /// for `query` at once.
    pub fn open_quick_open_for_test(&mut self, files: &[&str], query: &str) {
        use crate::quick_open::WalkEvent;
        drop(self.update(Message::QuickOpen(QuickOpenMessage::Open)));
        let Some(quick_open) = self.quick_open.as_mut() else {
            return;
        };
        let mut events: Vec<WalkEvent> = files
            .iter()
            .map(|file| WalkEvent::File {
                path: quick_open.root().join(file),
            })
            .collect();
        events.push(WalkEvent::Finished { truncated: false });
        quick_open.apply_events(events);
        if let Some(ranking) = quick_open.set_query(query.to_string()) {
            if let QuickOpenMessage::Ranked {
                walk_generation,
                generation,
                hits,
                chunks_scored,
            } = ranking.run()
            {
                quick_open.apply_ranked(walk_generation, generation, hits, chunks_scored);
            }
        }
    }

    pub fn panel_mut_for_test(&mut self, side: PanelSide) -> &mut PanelState {
        self.panel_mut(side)
    }

    pub fn set_visible_rows_for_test(&mut self, rows: usize) {
        self.visible_rows = rows;
    }

    /// Whether the job queue is empty.
    ///
    /// Read by the end-to-end tests, which cannot reach the private field.
    pub fn job_is_idle(&self) -> bool {
        !self.jobs.is_busy()
    }

    /// Whether F3 is unpacking a file out of an archive.
    ///
    /// Read by the end-to-end tests, which cannot reach the private field.
    pub fn quit_for_test(&mut self) {
        drop(self.quit());
    }

    pub fn is_extracting_for_test(&self) -> bool {
        self.ops.extracting.is_some()
    }

    /// Whether a transfer is waiting on the overwrite dialog.
    ///
    /// Read by the end-to-end tests, which cannot reach the private field.
    pub fn conflict_is_pending(&self) -> bool {
        self.ops.conflict.is_some()
    }

    /// The originals the open trash view lists, newest first.
    pub fn trash_view_originals(&self) -> Option<Vec<PathBuf>> {
        self.ops.trash_view.as_ref().map(|view| {
            view.items
                .iter()
                .map(|item| item.original.clone())
                .collect()
        })
    }

    /// The trash view is up and its panel is the active one.
    pub fn trash_view_has_keys(&self) -> bool {
        self.trash_has_keys()
    }

    /// Whether the restore is done and its dialog gone.
    pub fn restore_is_idle(&self) -> bool {
        self.ops.restoring.is_none() && self.ops.conflict.is_none()
    }

    /// Tags the row at `index`, addressed by position the way a keypress is.
    pub fn toggle_tag_for_test(&mut self, index: usize) {
        let Some(path) = self.panels.left.entries.get(index).map(|e| e.path.clone()) else {
            return;
        };
        self.panels.left.selection.toggle(&path);
    }

    #[cfg(target_os = "macos")]
    pub fn tag_all_for_test(&mut self) {
        let mut selection = crate::selection::SelectionSet::new();
        selection.tag_all(&self.panels.left.entries);
        self.panels.left.selection = selection;
    }

    pub fn left_panel_selection_tagged_for_test(&self, index: usize) -> bool {
        self.panels
            .left
            .entries
            .get(index)
            .is_some_and(|e| self.panels.left.selection.is_tagged(&e.path))
    }

    pub fn move_selection_for_test(&mut self, delta: isize) {
        let rows = self.visible_rows;
        self.panels.left.move_selection(delta, rows);
    }

    /// The columns the panels show, as the settings hold them.
    pub fn columns_for_test(&self) -> &ncrs_config::panel_columns::PanelColumns {
        &self.columns
    }

    /// The tab the window shows.
    pub fn shown_tab_for_test(&self) -> crate::messages::ShownTab {
        self.shown_tab
    }

    /// Replaces the clipboard read, so a paste never touches the developer's
    /// real clipboard.
    pub fn with_clipboard_reader_for_test(
        mut self,
        read: fn() -> iced::Task<Option<crate::clipboard_paste::PastedContent>>,
    ) -> Self {
        self.read_clipboard = read;
        self
    }

    /// Whether a modal prompt (new folder, pasted file name, ...) is up.
    pub fn prompt_is_open_for_test(&self) -> bool {
        self.ops.prompt.is_some()
    }

    /// Whether the permissions dialog is up.
    #[cfg(unix)]
    pub fn permissions_dialog_is_open(&self) -> bool {
        self.ops.permissions_dialog.is_some()
    }

    /// Whether the delete confirmation is up.
    pub fn delete_dialog_is_open(&self) -> bool {
        self.ops.delete_dialog.is_some()
    }

    /// Replaces the clock type-ahead reads.
    pub fn path_field_for_test(&self) -> Option<&str> {
        self.panels.path_field.as_deref()
    }

    pub fn command_line_for_test(&self) -> &CommandLine {
        &self.command_line
    }

    /// A config warning in the status bar, for the snapshot tests.
    pub fn with_config_warning(mut self, text: &str) -> Self {
        self.config_error = Some(text.to_owned());
        self
    }

    /// The status bar's notice, for the snapshot tests.
    pub fn notice_for_test(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn with_clock(
        mut self,
        clock: impl Fn() -> std::time::Instant + Send + Sync + 'static,
    ) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    /// Keeps the session in `path`, so a test can read what was saved.
    pub fn with_state_path(mut self, path: PathBuf) -> Self {
        self.state_path = Some(path);
        self
    }

    pub fn visible_rows_for_test(&self) -> usize {
        self.visible_rows
    }

    #[cfg(feature = "media-tools")]
    pub fn with_favourites_for_test(mut self, list: &[&str]) -> Self {
        self.panels.favourites = list.iter().map(PathBuf::from).collect();
        self
    }

    #[cfg(feature = "media-tools")]
    pub fn activate_panel_for_test(&mut self, side: PanelSide) {
        self.panels.active = side;
    }

    /// A finished comparison of the two panels' folders, as if it had been scanned.
    #[cfg(any(test, feature = "media-tools"))]
    pub fn with_comparison_for_test(mut self, compared: ncrs_compare::Compared) -> Self {
        self.compare.run = Some(ncrs_compare::state::Run {
            folders: ncrs_compare::state::Folders {
                left: self.panels.left.path.clone(),
                right: self.panels.right.path.clone(),
            },
            generation: 1,
            stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            result: Some(compared),
            only_differences: false,
        });
        self.refit_for_favourites_bar();
        self
    }

    /// The commands the command list shows under "Recent", most recent first.
    #[cfg(feature = "media-tools")]
    pub fn with_recent_commands_for_test(mut self, recent: &[KeyAction]) -> Self {
        self.recent_commands = recent.to_vec();
        self
    }

    /// Shows the look of `preset`, as the settings page does after a change.
    #[cfg(feature = "media-tools")]
    pub fn show_theme_preset_for_test(&mut self, preset: ThemePreset) {
        self.theme_preset = preset;
        self.palette = preset.palette();
    }

    /// The settings tab on the colour scheme row, as running "Color scheme"
    /// from the command list opens it, on a config that loads.
    #[cfg(feature = "media-tools")]
    pub fn with_colour_scheme_row_for_test() -> Self {
        let mut app = Self::with_settings_file(
            crate::messages::SettingsFeature::Look,
            Ok(Config::default()),
        );
        let label = app.lang.text(Msg::SettingsRowPreset).to_owned();
        if let Some(state) = app.settings.page.as_mut() {
            state.show(crate::messages::SettingsFeature::Look, Some(label));
        }
        app
    }

    /// What the key subscription would know now, so a recorded key takes the
    /// route it takes in the window.
    #[cfg(feature = "media-tools")]
    pub fn prompt_key_state_for_test(&self) -> PromptKeyState {
        self.prompt_key_state()
    }

    pub fn favourites_for_test(&self) -> &[PathBuf] {
        &self.panels.favourites
    }

    /// Replaces the launcher, so a test never starts a real program.
    pub fn with_launcher(mut self, launcher: Arc<dyn fs::Launcher>) -> Self {
        self.launcher = launcher;
        self
    }

    /// Opens the folder F3 unpacks archive files into at `root`, so a test
    /// unpacks into its own.
    #[cfg(test)]
    pub fn with_view_copies_in(mut self, root: &Path) -> Self {
        self.ops.view_copies = fs::archive::ViewCopies::open(root).ok();
        self
    }

    /// Puts connections of the test's own in: no test reaches a network.
    pub fn with_remote(mut self, pool: Arc<Pool>) -> Self {
        self.remote = pool;
        self
    }

    /// Puts a password store of the test's own in; none is the user's keychain.
    pub fn with_passwords(mut self, passwords: Arc<dyn PasswordStore>) -> Self {
        self.passwords = passwords;
        self
    }

    /// Replaces the drive list, so a test offers its own directories.
    pub fn with_volumes(
        mut self,
        list: impl Fn() -> Vec<fs::Volume> + Send + Sync + 'static,
    ) -> Self {
        self.list_volumes = Arc::new(list);
        self
    }

    /// Whether the drive menu is up.
    pub fn volume_menu_is_open(&self) -> bool {
        self.panels.volume_menu.is_some()
    }

    /// The highlighted row of the open drive menu.
    pub fn volume_menu_selected(&self) -> Option<usize> {
        self.panels.volume_menu.as_ref().map(|menu| menu.selected)
    }

    /// Puts the drive menu in front of the user with a fixed list, for the
    /// snapshot tests.
    pub fn open_volume_menu_for_test(&mut self, side: PanelSide, volumes: Vec<fs::Volume>) {
        let current = self.panel(side).path.clone();
        self.panels.volume_menu = Some(VolumeMenu::new(side, volumes, &current));
    }

    /// `open_volume_menu_for_test` with favourite rows, each with the
    /// `present` flag the menu would have read from the disk.
    pub fn open_volume_menu_with_favourites_for_test(
        &mut self,
        side: PanelSide,
        volumes: Vec<fs::Volume>,
        favourites: &[(&str, bool)],
        selected: usize,
    ) {
        let current = self.panel(side).path.clone();
        let rows = favourites
            .iter()
            .map(|(path, present)| FavouriteRow {
                path: PathBuf::from(path),
                present: *present,
            })
            .collect();
        let mut menu = VolumeMenu::new(side, volumes, &current).with_favourites(rows);
        menu.selected = selected;
        self.panels.volume_menu = Some(menu);
    }

    /// Whether the context menu is up.
    pub fn context_menu_is_open(&self) -> bool {
        self.panels.context_menu.is_some()
    }

    /// The entry Enter would run in the open context menu.
    pub fn context_menu_selected_action(&self) -> Option<ContextAction> {
        self.panels
            .context_menu
            .as_ref()
            .and_then(ContextMenu::selected_action)
    }

    pub fn context_menu_for_test(&self) -> Option<&ContextMenu> {
        self.panels.context_menu.as_ref()
    }

    /// Where the pointer is for the next right click, as the raw event
    /// subscription would have recorded it.
    pub fn set_pointer_for_test(&self, position: Point) {
        self.input.lock().pointer = position;
    }

    pub fn set_modifiers_for_test(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    pub fn inspection_page_is_open_for_test(&self) -> bool {
        self.hermes.filing_status.page_open()
    }

    pub fn active_panel_side_for_test(&self) -> PanelSide {
        self.panels.active
    }

    /// Replaces the trash, so a test never fills the developer's real one.
    pub fn with_trash(mut self, trash: Arc<dyn fs::Trash>) -> Self {
        self.trash = trash;
        self
    }

    /// Timers fire at once and no folder is watched, so a test only waits for work.
    pub fn without_delays(mut self) -> Self {
        self.delays = Delays::NONE;
        self
    }

    /// Replaces the folder picker, so a protocol run answers it without a dialog.
    pub fn with_folder_picker(mut self, pick: fn(&Path) -> Task<Option<PathBuf>>) -> Self {
        self.pick_folder = pick;
        self
    }

    /// The filing tab: the protocol run reads what it plans.
    #[cfg(unix)]
    pub fn filing_session_for_test(&self) -> Option<&ncrs_filing_view::Session> {
        self.filing_view.session.as_ref()
    }

    /// The sources as the saved config has them.
    #[cfg(unix)]
    pub fn sources_for_test(&self) -> &[ncrs_config::config::SourceSetting] {
        &self.hermes.filing_config.sources
    }

    /// The filing module, for the protocol run that waits for its start.
    pub fn filing_module_for_test(&self) -> Option<&FilingModule> {
        self.hermes.filing.as_ref()
    }

    /// Starts a transfer of what F5 would offer, to the other panel and asking
    /// per conflict, without the confirmation. For the tests of what happens
    /// once a transfer runs, which have no real folders to confirm against.
    pub fn start_transfer(&mut self, kind: TransferKind) -> Task<Message> {
        let sources = self.action_sources();
        if sources.is_empty() {
            return Task::none();
        }
        let target = self.panel(self.source_side().other()).path.clone();
        self.with_ops(|ops, ctx| {
            ncrs_ops::start_transfer(ops, Transfer::new(kind, sources, target), ctx)
        })
    }

    /// Puts the delete dialog in front of the user for `count` fixed entries,
    /// for the snapshot tests.
    pub fn open_delete_dialog_for_test(&mut self, count: usize, permanent: bool) {
        self.dialog_focus = delete_dialog_view::default_focus(permanent);
        self.ops.delete_dialog = Some(Deletion {
            sources: (0..count)
                .map(|i| PathBuf::from("/left").join(format!("entry-{}.txt", i + 1)))
                .collect(),
            permanent,
            side: PanelSide::Left,
        });
    }

    /// Puts the open-file question in front of the user for a fixed script,
    /// for the snapshot tests.
    pub fn open_open_file_dialog_for_test(&mut self) {
        self.dialog_focus = ncrs_ops::open_file::CANCEL_FOCUS;
        self.ops.open_file_dialog = Some(PathBuf::from("/left/install-tools.command"));
    }

    /// Puts the copy confirmation in front of the user for `count` fixed
    /// entries with a finished scan and three taken names, for the snapshot
    /// tests.
    pub fn open_transfer_dialog_for_test(&mut self, count: usize) {
        let sources = (0..count)
            .map(|i| PathBuf::from("/home/test/links").join(format!("entry-{}.txt", i + 1)))
            .collect();
        let target = self.panels.right.path.clone();
        let mut dialog = TransferDialog::new(Transfer::new(TransferKind::Copy, sources, target));
        dialog.job.scan = Some(transfer_dialog::Scan {
            files: count * 4,
            folders: count.div_ceil(2),
            bytes: 48_300_000,
            largest: 12_000_000,
            unreadable: 0,
        });
        dialog.taken = Some(3);
        self.ops.transfer_dialog = Some(dialog);
    }

    /// The search view with four fixed hits for "Telekom", so the buttons that
    /// open them as a list are enabled, for the snapshot tests.
    pub fn with_fixed_search_hits() -> Self {
        let mut app = Self::with_fixed_panels();
        app.panels.left.path = fixed_hit_scope();
        app.show_search_results_for_test("Telekom", fixed_hit_search_results());
        app
    }

    /// The left panel as a hit list of the four fixed Telekom files, for the
    /// snapshot tests. Nothing is read from disk.
    pub fn with_fixed_hit_list() -> Self {
        let mut app = Self::with_fixed_panels();
        let rows = app.visible_rows;
        let scope = fixed_hit_scope();
        let panel = app.panel_mut(PanelSide::Left);
        let return_to = panel.path.clone();
        panel.begin_hit_list(HitList {
            query: "Telekom".to_owned(),
            scope,
            return_to,
        });
        panel.apply_hit_entries(fixed_hit_entries(), rows);
        app
    }

    /// The hit list with its context menu open on the second row.
    pub fn with_fixed_hit_list_menu() -> Self {
        let mut app = Self::with_fixed_hit_list();
        app.open_context_menu(PanelSide::Left, 1, Some(Point::new(260.0, 120.0)));
        app
    }

    /// The search results with the context menu open on the third row.
    pub fn with_fixed_search_hits_menu() -> Self {
        let mut app = Self::with_fixed_search_hits();
        app.set_pointer_for_test(Point::new(260.0, 380.0));
        drop(app.update(Message::Search(SearchMessage::ContextAt(2))));
        app
    }

    /// The pack prompt for the two `invoice.pdf` of the fixed hit list.
    pub fn with_fixed_hit_list_pack() -> Self {
        let mut app = Self::with_fixed_hit_list();
        let scope = fixed_hit_scope();
        let panel = app.panel_mut(PanelSide::Left);
        for year in ["2024", "2025"] {
            panel
                .selection
                .toggle(&scope.join(format!("Telekom/{year}/invoice.pdf")));
        }
        drop(app.open_pack_prompt());
        app
    }

    /// Puts the left panel inside a fixed archive and asks for a move there,
    /// so the notice that archives are read-only shows, for the snapshot tests.
    pub fn show_archive_read_only_for_test(&mut self) {
        let folder = PathBuf::from("/home/test/fotos.zip/2024");
        let entry = |name: &str, is_dir: bool, is_parent: bool, size: u64| fs::FileEntry {
            name: std::ffi::OsString::from(name),
            path: folder.join(name),
            is_dir,
            is_symlink: false,
            is_parent,
            size,
            modified: None,
            folder_size: None,
            details: Default::default(),
        };
        let mut panel = PanelState::new(folder.clone());
        panel.archive = Some(PathBuf::from("/home/test/fotos.zip"));
        panel.entries = vec![
            entry("..", true, true, 0),
            entry("urlaub", true, false, 0),
            entry("strand.jpg", false, false, 2_400_000),
            entry("sonnenuntergang.jpg", false, false, 3_100_000),
            entry("notizen.txt", false, false, 812),
        ];
        self.panels.left = panel;
        drop(self.apply_unless_refused(Message::Transfer(TransferKind::Move)));
    }

    /// Shows the progress mask of a fixed copy that is `done` of `total`
    /// items in, for the snapshot tests.
    pub fn show_progress_for_test(&mut self, done: usize, total: usize) {
        self.ops.transfer_dialog = None;
        self.ops.transfer = Some(Transfer::new(
            TransferKind::Copy,
            vec![PathBuf::from("/home/test/links/entry-1")],
            self.panels.right.path.clone(),
        ));
        self.job_progress = Some(fs::transfer::Tick::items(done, total));
        self.ops.transfer_mask_visible = true;
    }

    /// Takes the progress mask of a finished copy away again.
    #[cfg(feature = "media-tools")]
    pub fn finish_progress_for_test(&mut self) {
        self.ops.transfer = None;
        self.job_progress = None;
        self.ops.transfer_mask_visible = false;
    }

    /// The text of the status-line error, for the end-to-end tests.
    pub fn job_error_for_test(&self) -> Option<&str> {
        self.job_error.as_deref()
    }

    /// The config error alone, for the end-to-end tests.
    pub fn config_error_for_test(&self) -> Option<&str> {
        self.config_error.as_deref()
    }

    /// Puts a conflict in front of the user, for the snapshot tests.
    ///
    /// The state is set up rather than reached through a real copy: that would
    /// make the rendered image depend on what happens to be in the directory,
    /// and the test is about the dialog, not about the copy.
    pub fn open_conflict_for_test(&mut self, target: PathBuf, name: &str) {
        let source = PathBuf::from("/left").join(name);
        self.ask_about_for_test(Transfer::new(TransferKind::Copy, vec![source], target));
    }

    /// Puts the question about the first name of `transfer` in front of the user.
    pub fn ask_about_for_test(&mut self, transfer: Transfer) {
        self.ops.transfer = Some(transfer);
        self.ops.conflict = Some(Default::default());
    }

    /// Reports the running row of a transfer as done, as its job does.
    pub fn finish_row_for_test(
        &mut self,
        generation: u64,
        result: Result<(), RowFailure>,
    ) -> Task<Message> {
        self.with_ops(|ops, ctx| ncrs_ops::row_done(ops, generation, result, Vec::new(), ctx))
    }

    /// Answers the question with "for all files" ticked.
    pub fn answer_for_all_for_test(&mut self, answer: fs::transfer::OnConflict) -> Task<Message> {
        drop(self.update(Message::Ops(OpsMessage::ToggleConflictAll)));
        self.with_ops(|ops, ctx| ncrs_ops::answer_conflict(ops, Some(answer), ctx))
    }

    /// The answer the running transfer gives to every taken name, if it has one.
    pub fn standing_rule(&self) -> Option<fs::transfer::OnConflict> {
        let rule = self.ops.transfer.as_ref()?.on_conflict;
        (rule != fs::transfer::OnConflict::Fail).then_some(rule)
    }
}

fn is_check_answer(message: &Message) -> bool {
    use ncrs_ops::OpsMessage;
    matches!(message, Message::Files(MenuMessage::VolumeMenuFacts { .. }))
        || matches!(message, Message::Ops(OpsMessage::Then(then))
        if ["transfer target", "external files", "archive to pack", "pasted file"].contains(&then.label))
}

impl App {
    /// The shown Git tab's state, for the acceptance run that reads the shown commit.
    pub fn git_view_for_test(&self) -> &ncrs_git_view::State {
        let shown = self.shown_git_tab().expect("a Git tab is shown");
        self.git_tabs.get(shown).expect("the shown Git tab is open")
    }

    pub fn git_tab_ids_for_test(&self) -> Vec<crate::messages::GitTabId> {
        self.git_tabs.ids()
    }

    /// Whether a menu of the favourites bar is up.
    pub fn favourite_menu_is_open_for_test(&self) -> bool {
        self.favourite_menu.is_some()
    }
}

impl App {
    /// What the status bar says about a running "Compute folder sizes".
    pub fn folder_size_progress_for_test(
        &self,
    ) -> Option<ncrs_files::folder_size::FolderSizeProgress> {
        self.panels.folder_size_progress()
    }
}

impl App {
    /// The id and the folder being walked of the running "Compute folder sizes".
    pub fn folder_size_walk_for_test(&self) -> Option<(u64, Option<std::path::PathBuf>)> {
        self.panels
            .folder_size_run
            .as_ref()
            .map(|run| (run.id, run.current.clone()))
    }
}

impl App {
    /// Gives the notes a whole vault, to script what the system asks.
    pub fn use_notes_vault_for_test(&mut self, vault: ncrs_notes::vault::Vault) {
        self.notes.vault = vault;
    }
}

/// The target every rule without one belongs to.
fn main_target_for_test() -> ncrs_config::config::TargetSetting {
    ncrs_config::config::TargetSetting {
        target: ncrs_intake::SortTarget {
            id: ncrs_index::TargetId::main(),
            name: "Documents".to_owned(),
            path: PathBuf::from("/home/test/Documents"),
            own_volume: None,
        },
        paused: None,
    }
}
