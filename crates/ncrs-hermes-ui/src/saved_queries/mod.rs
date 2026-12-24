//! The reports page: searches over the index kept under a name, the hits each one finds today,
//! and the dialogs of editing, deleting and exporting. The criteria are only shown; they are
//! changed in the search. Nothing is copied before the export dialog has shown where to and
//! how many.

mod view;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use iced::widget::operation;
use iced::Task;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::FilingModule;
use ncrs_filing::query_work::{self, ExportSummary, QueryAccess, QueryHit};
use ncrs_i18n::{Language, Msg};
use ncrs_index::{tag_name, Amount, Kinds, QuerySpec, SavedQuery, SavedQueryId};

use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::Message as PageMessage;
use crate::state::Hermes;
use crate::update::{blocking, Outcome};

pub use view::{board, dialog};

const NAME_ID: &str = "saved-query-name";

/// Hits listed in the dialog; the rest is counted.
const VISIBLE_HITS: usize = 5;

/// Everything the saved queries page sends. A number is the position of a report in the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Edit(usize),
    New,
    /// An entry of the template list of the new report (0: none).
    Template(usize),
    /// The search opens on the criteria of the report, to change that one.
    EditInSearch,
    NameChanged(String),
    Save,
    AskDelete(usize),
    ConfirmDelete,
    /// The report runs, then the dialog asks where to and shows what would be copied.
    StartExport(usize),
    PickFolder,
    FolderPicked(Option<PathBuf>),
    Export,
    /// Closes the dialog that is up; a search that is not saved is dropped.
    CancelStep,
    /// The box that takes the missing hits out of the index with the save.
    ToggleRemoveMissing,
    /// ↑ and ↓ in the dialog: the cursor of the listed hits moves this far.
    StepHit(isize),
    /// ⇥ and ⇧⇥ in the dialog: the keys go to the next (previous) part of it.
    StepFocus {
        back: bool,
    },
    /// ↵ in the dialog: acts on the part the keys are on.
    EnterKey,
    /// ␣ in the dialog: acts on the part the keys are on.
    SpaceKey,
    /// "Ordner zeigen" on a missing hit.
    ShowFolderOf(PathBuf),
    /// The background is done. Dropped when the page was closed or opened again meanwhile.
    Done {
        generation: u64,
        answer: Result<Answer, String>,
    },
}

/// What the background came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Loaded(Vec<SavedQuery>),
    /// The hits of every saved query, for the list.
    Counted(Vec<(SavedQueryId, usize)>),
    Saved(SavedQueryId),
    Deleted(SavedQueryId),
    /// The hits of the run with this number.
    Ran(u64, Vec<QueryHit>),
    /// Said also when the page was opened again meanwhile: the copying went on.
    Exported(Result<ExportSummary, String>),
}

/// The part of the report dialog the keys act on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditFocus {
    Name,
    #[default]
    Hits,
    Check,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NameMissing,
    /// The work on the index or the files failed; the detail stays English.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    /// The name and the criteria of the selected or the new report.
    Edit,
    Delete,
    /// The export waits for the user's go, to this folder.
    Export(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    pub id: Option<SavedQueryId>,
    pub name: String,
    pub spec: QuerySpec,
    /// The name is new or changed: the report is written.
    pub rename: bool,
    /// Files whose documents leave the index with the save.
    pub forget: Vec<PathBuf>,
}

/// What belongs to the report shown and goes when another one is.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    pub hits: Option<Vec<QueryHit>>,
    pub problem: Option<Problem>,
    /// What the last export did, until something else is done.
    pub exported: Option<ExportSummary>,
    /// The box "remove from the index when saving" for the missing hits is ticked.
    pub remove_missing: bool,
    /// Files that are gone, marked with ␣; saving takes out only these when any are marked.
    pub marked: BTreeSet<PathBuf>,
    /// The listed hit the cursor is on, or past the end of the list.
    pub hit_cursor: usize,
    pub focus: EditFocus,
}

#[derive(Debug, Clone, Default)]
pub struct SavedQueries {
    pub rows: Vec<SavedQuery>,
    pub hit_counts: HashMap<SavedQueryId, usize>,
    pub kinds: Kinds,
    /// The year the templates count back from.
    pub this_year: i32,
    /// The list is loading or the work is running; the view takes no new task.
    pub busy: bool,
    /// The report shown; the list may not have it yet.
    pub selected: Option<SavedQueryId>,
    /// The criteria of a new report, or of a search handed over to be saved as one.
    pub unsaved: Option<QuerySpec>,
    /// What is typed in the name field.
    pub name: String,
    /// The entry of the template list chosen for a new report; 0 is none.
    pub template_choice: usize,
    pub dialog: Option<Dialog>,
    pub shown: Shown,
    /// Which run the hits are waiting for; an older answer is dropped.
    pub run_serial: u64,
}

/// The ready-made reports a new one starts from, by name; the first is none.
pub fn templates(this_year: i32, lang: Language) -> [(Msg, QuerySpec); 4] {
    let of_kind = |kind: &str| QuerySpec {
        kind: Some(kind.to_owned()),
        ..QuerySpec::default()
    };
    let this_years_invoices = QuerySpec {
        year: Some(this_year),
        ..of_kind("invoice")
    };
    let open_invoices = QuerySpec {
        tags: [tag_name(lang.text(Msg::SavedQueriesTagOpen))].into(),
        ..of_kind("invoice")
    };
    [
        (Msg::SavedQueriesTemplateNone, QuerySpec::default()),
        (Msg::SavedQueriesTemplateInvoicesOfYear, this_years_invoices),
        (Msg::SavedQueriesTemplateContracts, of_kind("contract")),
        (Msg::SavedQueriesTemplateOpenInvoices, open_invoices),
    ]
}

/// One sum per currency over every hit with an amount, missing files included, by currency
/// code. Currencies are never added together.
pub fn totals(hits: &[QueryHit]) -> Vec<Amount> {
    let mut sums: Vec<Amount> = Vec::new();
    for amount in hits.iter().filter_map(|hit| hit.fields.amount.as_ref()) {
        match sums.iter_mut().find(|sum| sum.currency == amount.currency) {
            Some(sum) => sum.minor_units = sum.minor_units.saturating_add(amount.minor_units),
            None => sums.push(amount.clone()),
        }
    }
    sums.sort_by(|left, right| left.currency.as_str().cmp(right.currency.as_str()));
    sums
}

impl SavedQueries {
    /// Opens busy: the list loads with the view.
    pub fn new(this_year: i32) -> Self {
        Self {
            this_year,
            busy: true,
            ..Self::default()
        }
    }

    pub fn selected(&self) -> Option<&SavedQuery> {
        let wanted = self.selected?;
        self.rows.iter().find(|query| query.id == wanted)
    }

    /// What the report shown asks the index.
    pub fn spec(&self) -> Option<&QuerySpec> {
        let saved = self.selected().map(|query| &query.spec);
        saved.or(self.unsaved.as_ref())
    }

    /// The dialog that is up; the one of the export waits for the hits.
    pub fn dialog(&self) -> Option<&Dialog> {
        let waits = matches!(self.dialog, Some(Dialog::Export(_))) && self.shown.hits.is_none();
        self.dialog.as_ref().filter(|_| !waits)
    }

    pub fn edit_is_open(&self) -> bool {
        self.dialog == Some(Dialog::Edit)
    }

    /// The dialog of the name and criteria holds something that is not saved.
    pub fn holds_unsaved_input(&self) -> bool {
        self.edit_is_open()
            && match &self.unsaved {
                Some(spec) => !self.name.trim().is_empty() || *spec != QuerySpec::default(),
                None => self.is_renamed(),
            }
    }

    /// The report is new, or the name field holds another name than it has.
    fn is_renamed(&self) -> bool {
        let saved_name = self.selected().map(|query| query.name.as_str());
        self.unsaved.is_some() || saved_name.is_some_and(|name| name != self.name.trim())
    }

    /// There is something to write: a new report, a new name, or the missing hits to take out.
    pub fn has_change(&self) -> bool {
        self.is_renamed() || (self.shown.remove_missing && !self.counted_gone().is_empty())
    }

    /// Shows the search as a new report as soon as the list has loaded.
    pub fn prefill(&mut self, name: String, spec: QuerySpec) {
        self.name = name;
        self.unsaved = Some(spec);
    }

    /// Puts the cursor on the query `id` once the list has loaded.
    pub fn select_when_loaded(&mut self, id: SavedQueryId) {
        self.selected = Some(id);
    }

    pub fn loaded(&mut self, rows: Vec<SavedQuery>) {
        self.rows = rows;
        self.busy = false;
        if self.unsaved.is_some() {
            self.show_new();
        } else {
            self.take_saved_name();
        }
    }

    fn take_saved_name(&mut self) {
        let saved = self.selected().map(|query| query.name.clone());
        self.name = saved.unwrap_or_default();
    }

    pub fn failed(&mut self, detail: String) {
        self.busy = false;
        self.shown.problem = Some(Problem::Failed(detail));
        // An export that waits for the hits is off.
        self.dialog = self.dialog().cloned();
    }

    /// Backs out of the dialog that is up; a search that was not saved is dropped.
    pub fn cancel_step(&mut self) {
        self.dialog = None;
        self.unsaved = None;
        self.template_choice = 0;
        self.take_saved_name();
    }

    fn leave_query(&mut self) {
        self.dialog = None;
        self.shown = Shown::default();
        self.run_serial += 1;
    }

    pub fn select(&mut self, index: usize) {
        let found = self.rows.get(index).map(|query| query.id);
        if self.busy || found.is_none() || found == self.selected {
            return;
        }
        self.selected = found;
        self.unsaved = None;
        self.take_saved_name();
        self.leave_query();
    }

    /// Opens the dialog of the report at `index`.
    pub fn begin_edit(&mut self, index: usize) {
        self.select(index);
        self.open(Dialog::Edit);
    }

    /// Asks "really delete?" for the query shown.
    pub fn ask_delete(&mut self) {
        self.open(Dialog::Delete);
    }

    /// Asks before anything is copied, once the hits of the report are there.
    pub fn start_export(&mut self, folder: PathBuf) {
        self.shown.exported = None;
        self.open(Dialog::Export(folder));
    }

    fn open(&mut self, dialog: Dialog) {
        if !self.busy && self.selected().is_some() {
            self.dialog = Some(dialog);
        }
    }

    /// Opens the dialog for a new report with no criteria and no name.
    pub fn begin_new(&mut self) {
        if !self.busy {
            self.prefill(String::new(), QuerySpec::default());
            self.template_choice = 0;
            self.show_new();
            self.shown.focus = EditFocus::Name;
        }
    }

    fn show_new(&mut self) {
        self.selected = None;
        self.leave_query();
        self.dialog = Some(Dialog::Edit);
    }

    /// Fills the name and the criteria of the new report from the template.
    pub fn choose_template(&mut self, choice: usize, lang: Language) {
        let found = templates(self.this_year, lang).into_iter().nth(choice);
        let Some((name, spec)) = found.filter(|_| self.unsaved.is_some()) else {
            return;
        };
        let shown_name = if choice == 0 { "" } else { lang.text(name) };
        self.prefill(shown_name.to_owned(), spec);
        self.template_choice = choice;
        self.shown.problem = None;
    }

    pub fn set_name(&mut self, name: String) {
        self.name = name;
        self.shown.problem = None;
    }

    /// The report as the name field holds it, to be saved. A missing name is reported and
    /// nothing is returned.
    pub fn begin_save(&mut self) -> Option<SaveRequest> {
        let spec = self.spec().filter(|_| !self.busy)?.clone();
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            self.shown.problem = Some(Problem::NameMissing);
            return None;
        }
        self.start_work();
        let forget = if self.shown.remove_missing {
            self.counted_gone()
        } else {
            Vec::new()
        };
        Some(SaveRequest {
            id: self.selected().map(|query| query.id),
            name,
            spec,
            rename: self.is_renamed(),
            forget: forget.into_iter().map(|hit| hit.path.clone()).collect(),
        })
    }

    fn start_work(&mut self) {
        self.busy = true;
        self.shown.problem = None;
    }

    /// The query is saved; the list is loaded again, with the cursor on it.
    pub fn saved(&mut self, id: SavedQueryId) {
        self.selected = Some(id);
        self.dialog = None;
        self.unsaved = None;
        self.template_choice = 0;
        self.hit_counts.remove(&id);
        self.shown.hits = None;
    }

    pub fn begin_delete(&mut self) -> Option<SavedQueryId> {
        if self.busy || self.dialog != Some(Dialog::Delete) {
            return None;
        }
        self.dialog = None;
        self.start_work();
        self.selected
    }

    pub fn deleted(&mut self, id: SavedQueryId) {
        self.hit_counts.remove(&id);
        self.selected = None;
        self.leave_query();
    }

    /// Whether the export has files to copy and nothing else runs.
    pub fn can_export(&self) -> bool {
        !self.busy && query_work::copies_of(self.hits()) > 0
    }

    /// What to copy and where, once the user said go.
    pub fn begin_export(&mut self) -> Option<(Vec<QueryHit>, PathBuf)> {
        let hits = self.shown.hits.clone().filter(|_| !self.busy)?;
        let Some(Dialog::Export(folder)) = self.dialog.clone() else {
            return None;
        };
        self.dialog = None;
        self.start_work();
        Some((hits, folder))
    }

    pub fn export_done(&mut self, summary: ExportSummary) {
        self.busy = false;
        self.shown.exported = Some(summary);
    }

    /// The selected criteria as a question to the index, with the number of the run its answer
    /// is for; nothing when no report is shown.
    pub fn begin_run(&mut self) -> Option<(u64, QuerySpec)> {
        let spec = self.spec()?.clone();
        self.run_serial += 1;
        self.shown.problem = None;
        self.shown.hits = None;
        self.shown.exported = None;
        Some((self.run_serial, spec))
    }

    /// The answer of run `serial`; one of an older run is dropped.
    pub fn ran(&mut self, serial: u64, hits: Vec<QueryHit>) {
        if serial != self.run_serial {
            return;
        }
        if let Some(id) = self.selected {
            self.hit_counts.insert(id, hits.len());
        }
        self.shown.hits = Some(hits);
    }

    fn hits(&self) -> &[QueryHit] {
        self.shown.hits.as_deref().unwrap_or_default()
    }

    /// The hits the dialog lists: the missing ones while there are any, else all.
    fn listable(&self) -> impl Iterator<Item = &QueryHit> {
        let only_missing = self.hits().iter().any(|hit| hit.missing);
        let hits = self.hits().iter();
        hits.filter(move |hit| hit.missing || !only_missing)
    }

    fn listed(&self) -> impl Iterator<Item = &QueryHit> {
        self.listable().take(VISIBLE_HITS)
    }

    fn hit_under_cursor(&self) -> Option<&QueryHit> {
        self.listed().take(self.shown.hit_cursor + 1).last()
    }

    pub fn step_hit_cursor(&mut self, delta: isize) {
        let last = self.listed().count().saturating_sub(1);
        let at = self.shown.hit_cursor.min(last);
        self.shown.hit_cursor = at.saturating_add_signed(delta).min(last);
    }

    /// The part of the dialog the keys act on, one step on (`back` goes the other way). The
    /// tick box is left out while there are no files that are gone.
    pub fn step_edit_focus(&mut self, back: bool) {
        let has_box = self.hits().iter().any(QueryHit::is_gone);
        self.shown.focus = match (self.shown.focus, back) {
            (EditFocus::Name, true) | (EditFocus::Hits, false) if has_box => EditFocus::Check,
            (EditFocus::Hits, _) => EditFocus::Name,
            (EditFocus::Check, false) if has_box => EditFocus::Name,
            _ => EditFocus::Hits,
        };
    }

    /// The file whose last folder ↵ shows: the hit under the cursor if it is gone for good.
    pub fn folder_to_show(&self) -> Option<PathBuf> {
        let gone = self.hit_under_cursor().filter(|hit| hit.is_gone());
        gone.map(|hit| hit.path.clone())
    }

    /// ␣ on the cursor row: marks it, or takes the mark off. Only files that are gone for good
    /// can be marked.
    pub fn toggle_mark(&mut self) {
        if let Some(path) = self.folder_to_show() {
            if !self.shown.marked.remove(&path) {
                self.shown.marked.insert(path);
            }
        }
    }

    pub fn toggle_remove_missing(&mut self) {
        self.shown.remove_missing = !self.shown.remove_missing;
    }

    /// The files the tick box counts and saving takes out: the marked ones, or every file that
    /// is gone when none is marked.
    pub fn counted_gone(&self) -> Vec<&QueryHit> {
        let marked = &self.shown.marked;
        let gone = self.hits().iter().filter(|hit| hit.is_gone());
        gone.filter(|hit| marked.is_empty() || marked.contains(&hit.path))
            .collect()
    }
}

/// The index in the background, and the opening of the page its answers are for.
struct Asker {
    generation: u64,
    index: Option<QueryAccess>,
}

impl Asker {
    fn of(hermes: &Hermes) -> Self {
        Self {
            generation: hermes.saved_queries_generation,
            index: hermes.filing.as_ref().and_then(FilingModule::query_access),
        }
    }

    fn answer(
        &self,
        work: impl FnOnce() -> Result<Answer, String> + Send + 'static,
    ) -> Task<Message> {
        let generation = self.generation;
        blocking(work, move |answer| Message::Done { generation, answer })
    }

    /// Without an index the page says so and nothing runs.
    fn ask(
        &self,
        page: &mut SavedQueries,
        work: impl FnOnce(&QueryAccess) -> Result<Answer, String> + Send + 'static,
    ) -> Option<Task<Message>> {
        let Some(index) = self.index.clone() else {
            page.failed(INDEX_NOT_OPEN.to_owned());
            return None;
        };
        Some(self.answer(move || work(&index)))
    }

    /// Asks for the hits of the report shown.
    fn run(&self, page: &mut SavedQueries) -> Option<Task<Message>> {
        let (serial, spec) = page.begin_run()?;
        self.ask(page, move |index| {
            Ok(Answer::Ran(serial, index.run(&spec)?))
        })
    }

    fn load(&self, page: &mut SavedQueries) -> Option<Task<Message>> {
        self.ask(page, |index| index.load().map(Answer::Loaded))
    }
}

pub fn open(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<PageMessage> {
    actions.push(Action::CloseContextMenu);
    hermes.saved_queries_generation += 1;
    let asker = Asker::of(hermes);
    let page = hermes.saved_queries.insert(SavedQueries {
        kinds: ctx.kinds.clone(),
        ..SavedQueries::new(chrono::Datelike::year(&chrono::Local::now()))
    });
    let load = asker.load(page).unwrap_or_else(Task::none);
    load.map(PageMessage::SavedQueries)
}

pub fn update(hermes: &mut Hermes, message: Message, ctx: &Ctx<'_>) -> Outcome {
    let mut actions = Vec::new();
    let asker = Asker::of(hermes);
    let page = hermes.saved_queries.as_mut();
    let reaction = page.and_then(|open| react(open, message, &asker, ctx, &mut actions));
    let task = reaction.unwrap_or_else(Task::none);
    (task.map(PageMessage::SavedQueries), actions)
}

fn react(
    page: &mut SavedQueries,
    message: Message,
    asker: &Asker,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Option<Task<Message>> {
    match message {
        Message::Edit(index) => {
            page.begin_edit(index);
            if page.edit_is_open() && page.shown.hits.is_none() {
                return asker.run(page);
            }
        }
        Message::New => {
            page.begin_new();
            let run = asker.run(page);
            return Some(Task::batch(run.into_iter().chain([focus_name()])));
        }
        Message::Template(choice) => {
            page.choose_template(choice, ctx.lang);
            return asker.run(page);
        }
        Message::EditInSearch => {
            let spec = page.spec()?.clone();
            let report = page.selected().map(|query| query.id);
            actions.push(Action::OpenSearchFor { spec, report });
        }
        Message::NameChanged(name) => page.set_name(name),
        Message::Save => {
            let request = page.begin_save()?;
            return asker.ask(page, move |index| {
                let id = match request.id {
                    Some(id) if !request.rename => id,
                    _ => index.save(request.id, &request.name, &request.spec)?,
                };
                index.forget_files(&request.forget)?;
                Ok(Answer::Saved(id))
            });
        }
        Message::AskDelete(index) => {
            page.select(index);
            page.ask_delete();
        }
        Message::ConfirmDelete => {
            let id = page.begin_delete()?;
            return asker.ask(page, move |index| {
                index.delete(id).map(|_| Answer::Deleted(id))
            });
        }
        Message::StartExport(index) => {
            page.select(index);
            if page.rows.get(index).map(|query| query.id) != page.selected {
                return None;
            }
            // The other panel's folder is where files are usually wanted.
            page.start_export(ctx.other_panel_path.to_path_buf());
            if page.shown.hits.is_none() {
                return asker.run(page);
            }
        }
        Message::PickFolder => {
            if let Some(Dialog::Export(folder)) = page.dialog() {
                actions.push(Action::PickExportFolder(folder.clone()));
            }
        }
        Message::FolderPicked(picked) => {
            if let (Some(Dialog::Export(folder)), Some(chosen)) = (&mut page.dialog, picked) {
                *folder = chosen;
            }
        }
        Message::Export => {
            let (hits, folder) = page.begin_export()?;
            let now = chrono::Local::now().naive_local();
            return Some(
                asker.answer(move || Ok(Answer::Exported(query_work::export(&hits, &folder, now)))),
            );
        }
        Message::CancelStep => page.cancel_step(),
        Message::ToggleRemoveMissing => page.toggle_remove_missing(),
        Message::StepHit(delta) => {
            if page.shown.focus == EditFocus::Hits {
                page.step_hit_cursor(delta);
            }
        }
        Message::StepFocus { back } => {
            page.step_edit_focus(back);
            return Some(if page.shown.focus == EditFocus::Name {
                focus_name()
            } else {
                ncrs_ui_kit::focus::release_focus()
            });
        }
        Message::EnterKey => match page.shown.focus {
            EditFocus::Hits => actions.extend(page.folder_to_show().map(Action::RevealFile)),
            EditFocus::Check => page.toggle_remove_missing(),
            EditFocus::Name => {}
        },
        Message::SpaceKey => match page.shown.focus {
            EditFocus::Hits => page.toggle_mark(),
            EditFocus::Check => page.toggle_remove_missing(),
            EditFocus::Name => {}
        },
        Message::ShowFolderOf(file) => actions.push(Action::RevealFile(file)),
        Message::Done { generation, answer } => {
            let is_of_this_page = generation == asker.generation;
            match answer {
                Ok(done) if is_of_this_page => return take_answer(page, done, asker),
                Err(detail) if is_of_this_page => page.failed(detail),
                // The page was opened again meanwhile and may be at work itself: only the news.
                Ok(Answer::Exported(Ok(summary))) => page.shown.exported = Some(summary),
                Ok(Answer::Exported(Err(detail))) => {
                    page.shown.problem = Some(Problem::Failed(detail));
                }
                _ => {}
            }
        }
    }
    None
}

fn take_answer(page: &mut SavedQueries, answer: Answer, asker: &Asker) -> Option<Task<Message>> {
    match answer {
        Answer::Loaded(rows) => {
            page.loaded(rows);
            let focus = page.unsaved.is_some().then(focus_name);
            let queries = page.rows.clone();
            let run = asker.run(page);
            let count = asker.ask(page, move |index| {
                index.counts(&queries).map(Answer::Counted)
            });
            return Some(Task::batch([focus, run, count].into_iter().flatten()));
        }
        Answer::Counted(counts) => page.hit_counts.extend(counts),
        Answer::Saved(id) => {
            page.saved(id);
            return asker.load(page);
        }
        Answer::Deleted(id) => {
            page.deleted(id);
            return asker.load(page);
        }
        Answer::Ran(serial, hits) => page.ran(serial, hits),
        Answer::Exported(Ok(summary)) => page.export_done(summary),
        Answer::Exported(Err(detail)) => page.failed(detail),
    }
    None
}

fn focus_name() -> Task<Message> {
    operation::focus(NAME_ID)
}

#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal"
)]
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;

#[cfg(test)]
// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
mod tests;
