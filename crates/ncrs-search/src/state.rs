//! The search as the app holds it: the view, whether it is up, and the run
//! that fills it, with the tasks that start and stop that run.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use iced::widget::operation;
use iced::{Point, Size, Task};
use ncrs_core::PanelSide;
use ncrs_index::Origin;
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::layout::{self, HIT_LIST_ROW_HEIGHT};
use ncrs_ui_kit::page::keys::KeyMode;

use crate::ctx::Ctx;
use crate::engine::{self, search_events, SearchError, SearchEvent};
use crate::message::SearchMessage;
use crate::view::{field_id, NAMES_ID};
use crate::view_state::{SearchView, INDEX_HIT_LIMIT};

/// How long the search view waits for the next keystroke before it searches.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub struct Search {
    /// The search view. Kept when it is closed, so reopening shows the last
    /// fields.
    pub view: Option<SearchView>,
    /// Whether the search view is up, in place of the panel on `side`.
    pub open: bool,
    pub side: PanelSide,
    /// Result rows that fit into the search view.
    pub rows: usize,
    /// Counts the searches started, so a late timer or batch can tell it is
    /// of a search it abandoned.
    pub generation: u64,
    /// Stops the running search when dropped, which also drops the receiver
    /// of a search it abandoned.
    pub handle: Option<iced::task::Handle>,
    /// The question asked of the index last, shared with the blocking
    /// threads that answer it.
    pub index_asked: Arc<AtomicU64>,
}

fn events_message(generation: u64, events: Vec<SearchEvent>) -> SearchMessage {
    SearchMessage::Events { generation, events }
}

impl Search {
    pub fn new(window: Size) -> Self {
        Self {
            view: None,
            open: false,
            side: PanelSide::Left,
            rows: layout::search_visible_rows(window, 0.0, false, false, HIT_LIST_ROW_HEIGHT),
            generation: 0,
            handle: None,
            index_asked: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn resize(&mut self, window: Size, bar_height: f32) {
        self.rows = self.rows_for(window, bar_height);
        if let Some(view) = self.view.as_mut() {
            view.ensure_visible(self.rows);
        }
    }

    /// The result rows that fit in `window` at the height the search's rows
    /// have now.
    pub fn rows_for(&self, window: Size, bar_height: f32) -> usize {
        let row_height = self
            .view
            .as_ref()
            .map_or(HIT_LIST_ROW_HEIGHT, SearchView::row_height);
        let more = self
            .view
            .as_ref()
            .map_or(layout::SearchMore::Folded, SearchView::search_more);
        layout::search_visible_rows_with(
            window,
            bar_height,
            self.filtered(),
            self.in_files(),
            more,
            row_height,
        )
    }

    /// Whether the search shows its filters.
    pub fn filtered(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.filters.is_some())
    }

    /// Whether the search shows the field for the text in files.
    pub fn in_files(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.in_files)
    }

    /// What the keys mean now: `Field` while a text field has them.
    pub fn key_mode(&self) -> KeyMode {
        self.view
            .as_ref()
            .map_or(KeyMode::List, SearchView::key_mode)
    }

    /// Where the menu of the cursor row opens: below the row, in the panel that starts at
    /// `panel_left`. `None` without a cursor.
    pub fn cursor_row_anchor(&self, panel_left: f32, bar_height: f32) -> Option<Point> {
        let view = self.view.as_ref()?;
        let row_in_view = view.cursor?.checked_sub(view.scroll_offset)?;
        let header =
            layout::search_header_height(self.filtered(), self.in_files(), view.search_more());
        Some(layout::cursor_row_anchor(
            panel_left,
            row_in_view,
            view.row_height(),
            bar_height + header,
        ))
    }

    /// The mail accounts that are still reading their first mails, by the
    /// name the user gave them. Does nothing while the view does not exist
    /// yet; the app calls it again when the search opens.
    pub fn set_mail_unfinished(&mut self, accounts: Vec<String>) {
        if let Some(view) = self.view.as_mut() {
            view.mail_unfinished = accounts;
        }
    }

    /// The rows of the search after its filters changed what they offer.
    pub fn refresh_rows(&mut self, ctx: &Ctx) {
        self.resize(ctx.window_size, ctx.favourites_bar_height);
    }

    pub fn focus_field<T: Send + 'static>(&self) -> Task<T> {
        let id = self
            .view
            .as_ref()
            .map_or(NAMES_ID, |view| field_id(view.focused));
        operation::focus(id).chain(operation::select_all(id))
    }

    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    /// Searches for the changed question once the typing pauses; the running search stops now.
    pub fn schedule(&mut self) -> Task<SearchMessage> {
        self.handle = None;
        let generation = self.next_generation();
        if let Some(view) = self.view.as_mut() {
            view.generation = generation;
            view.running = false;
            view.forget_place();
            if !view.origin.includes_files() {
                view.files_found = None;
            }
        }
        Task::perform(
            async { tokio::time::sleep(SEARCH_DEBOUNCE).await },
            move |()| SearchMessage::Debounced(generation),
        )
    }

    /// Asks the same question again now, for when the files changed under the results; the
    /// cursor keeps its place.
    pub fn restart(&mut self, ctx: &Ctx) -> Task<SearchMessage> {
        // The search walks the disk of this computer; a panel on a server has
        // nothing for it to walk.
        if !self.open || ctx.side_is_remote {
            return Task::none();
        }
        self.handle = None;
        if let Some(view) = self.view.as_mut() {
            view.remember_place();
        }
        let generation = self.next_generation();
        let task = self.start(generation, ctx);
        if let Some(view) = self.view.as_mut() {
            view.settle_place();
            view.ensure_visible(self.rows);
        }
        task
    }

    /// Stops the run and empties the results, for a folder that cannot be
    /// searched.
    pub fn stop_and_clear(&mut self) {
        self.handle = None;
        let generation = self.next_generation();
        if let Some(view) = self.view.as_mut() {
            view.generation = generation;
            view.forget_place();
            view.clear_results();
        }
    }

    pub fn start(&mut self, generation: u64, ctx: &Ctx) -> Task<SearchMessage> {
        if self.view.as_ref().is_some_and(|view| view.folder_missing) {
            self.stop_and_clear();
            return Task::none();
        }
        let mails = self.ask_mails(ctx);
        if self
            .view
            .as_ref()
            .is_some_and(|view| !view.origin.includes_files())
        {
            self.handle = None;
            if let Some(view) = self.view.as_mut() {
                view.generation = generation;
                view.clear_results();
            }
            self.refresh_rows(ctx);
            return mails;
        }
        let asked = Task::batch([mails, self.ask_index(ctx)]);
        let Some(view) = self.view.as_mut() else {
            return asked;
        };
        view.generation = generation;
        if view.is_filtered() {
            // The index answers; the walk would find other things.
            self.handle = None;
            view.running = view
                .filters
                .as_ref()
                .is_some_and(crate::filters::SearchFilters::is_busy);
            return asked;
        }
        let walk = match engine::compile(&view.query_for_engine()) {
            // Nothing to look for yet: the empty list is the answer.
            Err(SearchError::Empty) => {
                view.clear_results();
                Task::none()
            }
            Err(error) => {
                view.clear_results();
                view.error = Some(error);
                Task::none()
            }
            Ok(compiled) => {
                view.begin(generation);
                let (task, handle) = Task::run(
                    search_events(compiled, generation, events_message),
                    std::convert::identity,
                )
                .abortable();
                self.handle = Some(handle.abort_on_drop());
                task
            }
        };
        self.refresh_rows(ctx);
        Task::batch([asked, walk])
    }

    /// Asks the index for the mails of the words, unless it answered these
    /// already. The facets narrow the answer here; the origin only decides
    /// whether it is listed, so the choice can always count the mails.
    fn ask_mails(&mut self, ctx: &Ctx) -> Task<SearchMessage> {
        let Some(view) = self.view.as_mut() else {
            return Task::none();
        };
        let Some(access) = ctx.index.clone().filter(|_| view.filters.is_some()) else {
            view.clear_mail_answer();
            return Task::none();
        };
        let words = view.mail_words();
        if view.mail.has_answer_for(&words) {
            return Task::none();
        }
        let (generation, query) = view.mail.ask(&words);
        Task::perform(
            tokio::task::spawn_blocking(move || access.search_mails(&query)),
            move |joined| {
                let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                SearchMessage::MailsRan { generation, result }
            },
        )
    }

    /// The origin was chosen: the files are walked again or left alone.
    pub fn origin_changed(&mut self, origin: Origin, ctx: &Ctx) -> Task<SearchMessage> {
        let Some(view) = self.view.as_mut() else {
            return Task::none();
        };
        if view.origin == origin {
            return Task::none();
        }
        view.choose_origin(origin);
        self.refresh_rows(ctx);
        self.restart(ctx)
    }

    /// Asks the index for the documents of the words below the folder of the
    /// search, on a blocking thread; the filters count and narrow its answer.
    fn ask_index(&mut self, ctx: &Ctx) -> Task<SearchMessage> {
        let Some(view) = self.view.as_mut() else {
            return Task::none();
        };
        let root = view.root.clone();
        let words = view.content_text().to_owned();
        let Some(filters) = view.filters.as_mut() else {
            return Task::none();
        };
        if filters.has_answer_for(&words, &root) {
            // Only the name filter or the folder filter moved: the answer
            // stands, the list is rebuilt from it.
            let rows = self.rows;
            if let Some(shown) = self.view.as_mut().filter(|shown| shown.is_filtered()) {
                shown.mirror_index(rows);
            }
            self.refresh_rows(ctx);
            return self.request_snippets(ctx);
        }
        let (generation, spec) = filters.ask(&words);
        filters.asking_under(&root);
        let Some(access) = ctx.index.clone() else {
            filters.failed(ncrs_core::INDEX_NOT_OPEN.to_owned());
            return Task::none();
        };
        self.index_asked.store(generation, Ordering::Relaxed);
        let latest = Arc::clone(&self.index_asked);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    // Typing on queues one question per pause behind the lock
                    // of the index; one that is no longer the latest is
                    // skipped, its answer would be dropped anyway.
                    if latest.load(Ordering::Relaxed) == generation {
                        access.run_under(&spec, &root, INDEX_HIT_LIMIT)
                    } else {
                        Ok(Vec::new())
                    }
                })
                .await
            },
            move |joined| {
                let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                SearchMessage::IndexRan { generation, result }
            },
        )
    }

    /// Asks for the snippets of the documents shown.
    pub fn request_snippets(&self, ctx: &Ctx) -> Task<SearchMessage> {
        let Some(filters) = self
            .view
            .as_ref()
            .filter(|view| view.is_filtered())
            .and_then(|view| view.filters.as_ref())
        else {
            return Task::none();
        };
        let generation = filters.generation();
        let Some((paths, words)) = filters.snippet_request() else {
            return Task::none();
        };
        let Some(access) = ctx.index.clone() else {
            return Task::none();
        };
        Task::perform(
            tokio::task::spawn_blocking(move || access.snippets(&paths, &words)),
            move |joined| {
                let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                SearchMessage::SnippetsLoaded { generation, result }
            },
        )
    }

    /// Asks the index, in one lookup, where the file rows in view came from
    /// and whether Hermes filed them; rows asked before are not asked again.
    pub fn request_provenance(&mut self, ctx: &Ctx) -> Task<SearchMessage> {
        let rows = self.rows;
        let Some(access) = ctx.index.clone() else {
            return Task::none();
        };
        let Some(view) = self.view.as_mut() else {
            return Task::none();
        };
        let paths = view.provenance_to_ask(rows);
        if paths.is_empty() {
            return Task::none();
        }
        Task::perform(
            tokio::task::spawn_blocking(move || access.provenance(&paths)),
            |joined| {
                SearchMessage::ProvenanceLoaded(joined.unwrap_or_else(|join| Err(join.to_string())))
            },
        )
    }

    /// A value was chosen or cleared: the walk takes over or the index
    /// answer is narrowed anew.
    pub fn clear_filters(&mut self, ctx: &Ctx) -> Task<SearchMessage> {
        if let Some(filters) = self.view.as_mut().and_then(|view| view.filters.as_mut()) {
            filters.clear_all();
        }
        self.filters_changed(ctx)
    }

    pub fn filters_changed(&mut self, ctx: &Ctx) -> Task<SearchMessage> {
        self.refresh_rows(ctx);
        if !self.view.as_ref().is_some_and(SearchView::is_filtered) {
            return self.restart(ctx);
        }
        self.handle = None;
        let generation = self.next_generation();
        let rows = self.rows;
        if let Some(view) = self.view.as_mut() {
            view.generation = generation;
            view.mirror_index(rows);
        }
        self.refresh_rows(ctx);
        self.request_snippets(ctx)
    }

    /// Stops the run and drops what it still sends.
    pub fn close(&mut self) -> Task<SearchMessage> {
        // Late timers and batches of the stopped search find another
        // generation and are dropped.
        self.open = false;
        self.handle = None;
        let generation = self.next_generation();
        if let Some(kept) = self.view.as_mut() {
            kept.running = false;
            kept.generation = generation;
            if let Some(filters) = kept.filters.as_mut() {
                filters.leave_report();
            }
        }
        release_focus()
    }
}
