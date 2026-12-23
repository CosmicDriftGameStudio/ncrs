//! State of the reports page: the list of saved queries, the one shown (or a
//! search not saved yet), what running it found, and the dialogs of editing,
//! deleting and exporting. The criteria are only shown here; they are changed
//! in the search. No widgets and no tasks; the Hermes UI state owns it and changes it from
//! `update`, the view is `ui::saved_queries`.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use ncrs_index::{tag_name, Amount, Kinds, QuerySpec, SavedQuery, SavedQueryId};

use ncrs_filing::query_work::{copies_of, ExportSummary, QueryHit};
use ncrs_i18n::{Language, Msg};

/// A ready-made report the user starts from; the search it opens is theirs
/// to change before saving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportTemplate {
    InvoicesOfYear {
        year: i32,
    },
    Contracts,
    /// Invoices that carry the tag for open.
    OpenInvoices,
}

/// The templates on offer: the invoices of `this_year`, contracts and open
/// invoices.
pub fn templates(this_year: i32) -> Vec<ReportTemplate> {
    vec![
        ReportTemplate::InvoicesOfYear { year: this_year },
        ReportTemplate::Contracts,
        ReportTemplate::OpenInvoices,
    ]
}

impl ReportTemplate {
    /// The name of the template, as menu entry and as name of the report.
    pub fn name(&self, lang: Language) -> String {
        match self {
            Self::InvoicesOfYear { .. } => lang
                .text(Msg::SavedQueriesTemplateInvoicesOfYear)
                .to_owned(),
            Self::Contracts => lang.text(Msg::SavedQueriesTemplateContracts).to_owned(),
            Self::OpenInvoices => lang.text(Msg::SavedQueriesTemplateOpenInvoices).to_owned(),
        }
    }

    pub fn spec(&self, lang: Language) -> QuerySpec {
        match self {
            Self::InvoicesOfYear { year } => QuerySpec {
                year: Some(*year),
                kind: Some("invoice".to_owned()),
                ..QuerySpec::default()
            },
            Self::Contracts => QuerySpec {
                kind: Some("contract".to_owned()),
                ..QuerySpec::default()
            },
            Self::OpenInvoices => QuerySpec {
                kind: Some("invoice".to_owned()),
                tags: [tag_name(lang.text(Msg::SavedQueriesTagOpen))].into(),
                ..QuerySpec::default()
            },
        }
    }
}

/// Hits listed in the dialog; the rest is counted.
pub const VISIBLE_HITS: usize = 5;

/// The part of the report dialog the keys act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditFocus {
    Name,
    Hits,
    Check,
}

/// A search not saved as a report yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub spec: QuerySpec,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NameMissing,
    /// The work on the index or the files failed; the detail stays English.
    Failed(String),
}

/// What running a query found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Results {
    pub hits: Vec<QueryHit>,
}

impl Results {
    /// One sum per currency over every hit with an amount, missing files
    /// included, by currency code. Currencies are never added together.
    pub fn totals(&self) -> Vec<Amount> {
        let mut sums: Vec<Amount> = Vec::new();
        for amount in self
            .hits
            .iter()
            .filter_map(|hit| hit.fields.amount.as_ref())
        {
            match sums.iter_mut().find(|sum| sum.currency == amount.currency) {
                Some(sum) => sum.minor_units = sum.minor_units.saturating_add(amount.minor_units),
                None => sums.push(amount.clone()),
            }
        }
        sums.sort_by(|left, right| left.currency.as_str().cmp(right.currency.as_str()));
        sums
    }

    pub fn missing(&self) -> usize {
        self.hits.iter().filter(|hit| hit.missing).count()
    }

    /// Hits whose file is gone for good, not just on a drive that is not connected.
    pub fn gone(&self) -> usize {
        self.hits.iter().filter(|hit| hit.is_gone()).count()
    }
}

/// The export waits for the user's go: where to, and how many files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportStep {
    pub folder: PathBuf,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRequest {
    pub hits: Vec<QueryHit>,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedQueries {
    rows: Vec<SavedQuery>,
    /// `None` is the search that is not saved yet, if there is one.
    cursor: Option<usize>,
    /// The dialog with the name and the criteria of the report is up.
    edit_open: bool,
    /// "Exportieren" waits for the hits of the report; the dialog opens with
    /// this folder when they are there.
    export_when_ran: Option<PathBuf>,
    /// The list is loading or the work is running; the view takes no new task.
    busy: bool,
    /// What is typed in the name field.
    name: String,
    problem: Option<Problem>,
    results: Option<Results>,
    /// Which run the results are waiting for; an older answer is dropped.
    run_serial: u64,
    /// Hits counted so far, by query, for the list.
    hit_counts: HashMap<SavedQueryId, usize>,
    /// The box "remove from the index when saving" for the missing hits is ticked.
    remove_missing: bool,
    confirming_delete: bool,
    export: Option<ExportStep>,
    exported: Option<ExportSummary>,
    /// The query to put the cursor on when the list is loaded next.
    select_after_load: Option<SavedQueryId>,
    /// A search to show as the unsaved row once the list is there.
    pending_draft: Option<Draft>,
    unsaved: Option<Draft>,
    /// The year the templates count back from.
    this_year: i32,
    /// The entry of the template list chosen for a new report; 0 is none.
    template_choice: usize,
    kinds: Kinds,
    /// The part of the dialog the keys act on.
    edit_focus: EditFocus,
    /// The listed hit the cursor is on.
    hit_cursor: usize,
    /// Files that are gone, marked with ␣; saving takes out only these when any are marked.
    marked: BTreeSet<PathBuf>,
}

impl SavedQueries {
    /// Opens busy: the list loads with the view.
    pub fn new(this_year: i32) -> Self {
        Self {
            rows: Vec::new(),
            cursor: None,
            edit_open: false,
            export_when_ran: None,
            busy: true,
            name: String::new(),
            problem: None,
            results: None,
            run_serial: 0,
            hit_counts: HashMap::new(),
            remove_missing: false,
            confirming_delete: false,
            export: None,
            exported: None,
            select_after_load: None,
            pending_draft: None,
            unsaved: None,
            this_year,
            template_choice: 0,
            kinds: Kinds::default(),
            edit_focus: EditFocus::Hits,
            hit_cursor: 0,
            marked: BTreeSet::new(),
        }
    }

    pub fn with_kinds(self, kinds: Kinds) -> Self {
        Self { kinds, ..self }
    }

    pub fn set_kinds(&mut self, kinds: Kinds) {
        self.kinds = kinds;
    }

    pub const fn kinds(&self) -> &Kinds {
        &self.kinds
    }

    pub fn templates(&self) -> Vec<ReportTemplate> {
        templates(self.this_year)
    }

    pub fn rows(&self) -> &[SavedQuery] {
        &self.rows
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn selected(&self) -> Option<&SavedQuery> {
        let index = self.cursor?;
        self.rows.get(index)
    }

    /// The search that is not saved yet, while its row is the selected one.
    pub fn unsaved(&self) -> Option<&Draft> {
        self.unsaved.as_ref().filter(|_| self.cursor.is_none())
    }

    /// What the selected row asks the index.
    pub fn selected_spec(&self) -> Option<&QuerySpec> {
        match self.selected() {
            Some(query) => Some(&query.spec),
            None => self.unsaved().map(|draft| &draft.spec),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    pub fn results(&self) -> Option<&Results> {
        self.results.as_ref()
    }

    pub fn hit_count(&self, id: SavedQueryId) -> Option<usize> {
        self.hit_counts.get(&id).copied()
    }

    pub fn is_confirming_delete(&self) -> bool {
        self.confirming_delete
    }

    pub fn export_step(&self) -> Option<&ExportStep> {
        self.export.as_ref()
    }

    /// What the last export did, until something else is done.
    pub fn exported(&self) -> Option<&ExportSummary> {
        self.exported.as_ref()
    }

    /// How many files the export would copy.
    pub fn copies(&self) -> usize {
        self.results
            .as_ref()
            .map_or(0, |results| copies_of(&results.hits))
    }

    /// The dialog of the name and criteria: of a report, or of a search that
    /// is not saved yet.
    pub fn edit_is_open(&self) -> bool {
        self.edit_open || self.unsaved().is_some()
    }

    /// A dialog the user can still back out of is up.
    pub fn dialog_is_open(&self) -> bool {
        self.confirming_delete || self.export.is_some() || self.edit_is_open()
    }

    /// The dialog of the name and criteria holds something that is not saved.
    pub fn holds_unsaved_input(&self) -> bool {
        let draft_has_input = self.unsaved().is_some_and(|draft| {
            !self.name.trim().is_empty() || draft.spec != QuerySpec::default()
        });
        self.edit_is_open() && (draft_has_input || self.name_is_changed())
    }

    /// Backs out of the dialog that is up; a search that was not saved is
    /// dropped. Whether there was one.
    pub fn cancel_step(&mut self) -> bool {
        let was_open = self.dialog_is_open();
        self.confirming_delete = false;
        self.export = None;
        self.export_when_ran = None;
        self.edit_open = false;
        if self.unsaved.take().is_some() {
            self.pending_draft = None;
            self.template_choice = 0;
            self.name.clear();
        } else if let Some(name) = self.selected().map(|query| query.name.clone()) {
            self.name = name;
        }
        was_open
    }

    /// The list the work returned. The cursor goes to the query that was just
    /// saved, else stays on the one it was on if it is still there, else on
    /// the first.
    pub fn loaded(&mut self, rows: Vec<SavedQuery>) {
        let wanted = self
            .select_after_load
            .take()
            .or_else(|| self.selected().map(|query| query.id));
        self.rows = rows;
        self.busy = false;
        if let Some(draft) = self.pending_draft.take() {
            self.cursor = None;
            self.name.clone_from(&draft.name);
            self.unsaved = Some(draft);
            self.leave_query();
            return;
        }
        self.cursor = wanted.and_then(|id| self.rows.iter().position(|query| query.id == id));
        if let Some(name) = self.selected().map(|query| query.name.clone()) {
            self.name = name;
        }
    }

    /// Puts the cursor on the query `id` once the list has loaded.
    pub fn select_when_loaded(&mut self, id: SavedQueryId) {
        self.select_after_load = Some(id);
    }

    pub fn remove_missing(&self) -> bool {
        self.remove_missing
    }

    pub fn toggle_remove_missing(&mut self) {
        self.remove_missing = !self.remove_missing;
    }

    /// The hits the dialog lists: the missing ones while there are any, else the first.
    pub fn listed_hits(&self) -> Vec<&QueryHit> {
        let Some(results) = self.results.as_ref() else {
            return Vec::new();
        };
        let only_missing = results.missing() > 0;
        results
            .hits
            .iter()
            .filter(|hit| hit.missing || !only_missing)
            .take(VISIBLE_HITS)
            .collect()
    }

    pub const fn edit_focus(&self) -> EditFocus {
        self.edit_focus
    }

    /// The part of the dialog the keys act on, one step on (`back` goes the other way). The
    /// tick box is left out while there are no files that are gone.
    pub fn step_edit_focus(&mut self, back: bool) {
        let has_box = self
            .results
            .as_ref()
            .is_some_and(|results| results.gone() > 0);
        let order: &[EditFocus] = if has_box {
            &[EditFocus::Name, EditFocus::Hits, EditFocus::Check]
        } else {
            &[EditFocus::Name, EditFocus::Hits]
        };
        let at = order
            .iter()
            .position(|part| *part == self.edit_focus)
            .unwrap_or(0);
        let next = if back {
            (at + order.len() - 1) % order.len()
        } else {
            (at + 1) % order.len()
        };
        self.edit_focus = order.get(next).copied().unwrap_or(EditFocus::Hits);
    }

    pub fn set_edit_focus(&mut self, focus: EditFocus) {
        self.edit_focus = focus;
    }

    /// The listed hit the cursor is on, if there is a list.
    pub fn hit_cursor(&self) -> Option<usize> {
        let listed = self.listed_hits().len();
        (listed > 0).then(|| self.hit_cursor.min(listed - 1))
    }

    pub fn step_hit_cursor(&mut self, delta: isize) {
        let listed = self.listed_hits().len();
        if listed == 0 {
            return;
        }
        let at = self.hit_cursor.min(listed - 1);
        self.hit_cursor = at.saturating_add_signed(delta).min(listed - 1);
    }

    fn hit_under_cursor(&self) -> Option<&QueryHit> {
        let at = self.hit_cursor()?;
        self.listed_hits().get(at).copied()
    }

    /// The file whose last folder ⏎ shows: the hit under the cursor if it is gone for good.
    pub fn folder_to_show(&self) -> Option<PathBuf> {
        self.hit_under_cursor()
            .filter(|hit| hit.is_gone())
            .map(|hit| hit.path.clone())
    }

    /// ␣ on the cursor row: marks it, or takes the mark off. Only files that are gone for good
    /// can be marked.
    pub fn toggle_mark(&mut self) {
        let Some(path) = self
            .hit_under_cursor()
            .filter(|hit| hit.is_gone())
            .map(|hit| hit.path.clone())
        else {
            return;
        };
        if !self.marked.remove(&path) {
            self.marked.insert(path);
        }
    }

    pub fn is_marked(&self, path: &Path) -> bool {
        self.marked.contains(path)
    }

    /// The files the tick box counts and saving takes out: the marked ones, or every file that is
    /// gone when none is marked.
    fn counted_gone(&self) -> Vec<&QueryHit> {
        let gone = self
            .results
            .iter()
            .flat_map(|results| &results.hits)
            .filter(|hit| hit.is_gone());
        if self.marked.is_empty() {
            gone.collect()
        } else {
            gone.filter(|hit| self.marked.contains(&hit.path)).collect()
        }
    }

    pub fn counted_gone_len(&self) -> usize {
        self.counted_gone().len()
    }

    pub fn has_marks(&self) -> bool {
        !self.marked.is_empty()
    }

    /// There is something to write: a new report, a new name, or the missing hits to take out.
    pub fn has_change(&self) -> bool {
        self.unsaved.is_some()
            || self.name_is_changed()
            || (self.remove_missing && self.counted_gone_len() > 0)
    }

    /// The name field holds another name than the selected report has.
    pub fn name_is_changed(&self) -> bool {
        self.selected()
            .is_some_and(|query| query.name != self.name.trim())
    }

    /// Shows `draft` as the unsaved row as soon as the list has loaded, so the
    /// list does not replace it.
    pub fn prefill(&mut self, draft: Draft) {
        self.pending_draft = Some(draft);
    }

    /// The unsaved row the list is waiting to show.
    pub fn is_prefilled(&self) -> bool {
        self.pending_draft.is_some()
    }

    pub fn failed(&mut self, detail: String) {
        self.busy = false;
        self.export_when_ran = None;
        self.problem = Some(Problem::Failed(detail));
    }

    pub fn select(&mut self, index: usize) {
        if self.busy || self.cursor == Some(index) {
            return;
        }
        let Some(query) = self.rows.get(index) else {
            return;
        };
        self.name.clone_from(&query.name);
        self.cursor = Some(index);
        self.unsaved = None;
        self.leave_query();
    }

    /// Opens the dialog for a new report with no criteria and no name.
    pub fn begin_new(&mut self) {
        if self.busy {
            return;
        }
        self.cursor = None;
        self.name.clear();
        self.template_choice = 0;
        self.unsaved = Some(Draft {
            name: String::new(),
            spec: QuerySpec::default(),
        });
        self.leave_query();
        self.edit_focus = EditFocus::Name;
    }

    /// The entry of the template list that is chosen; 0 is no template.
    pub const fn template_choice(&self) -> usize {
        self.template_choice
    }

    /// Fills the name and the criteria of the new report from the template
    /// at `choice` of the list (0: no template, empty criteria and name).
    pub fn choose_template(&mut self, choice: usize, lang: Language) {
        let template = choice
            .checked_sub(1)
            .and_then(|position| self.templates().into_iter().nth(position));
        let Some(draft) = self.unsaved.as_mut() else {
            return;
        };
        let (name, spec) = template.map_or_else(
            || (String::new(), QuerySpec::default()),
            |found| (found.name(lang), found.spec(lang)),
        );
        self.name.clone_from(&name);
        *draft = Draft { name, spec };
        self.template_choice = choice;
        self.problem = None;
    }

    /// Opens the dialog of the report at `index`.
    pub fn begin_edit(&mut self, index: usize) {
        if self.busy || index >= self.rows.len() {
            return;
        }
        self.select(index);
        self.edit_open = true;
    }

    fn leave_query(&mut self) {
        self.export_when_ran = None;
        self.problem = None;
        self.results = None;
        self.remove_missing = false;
        self.marked.clear();
        self.hit_cursor = 0;
        self.edit_focus = EditFocus::Hits;
        self.confirming_delete = false;
        self.export = None;
        self.exported = None;
        self.run_serial = self.run_serial.wrapping_add(1);
    }

    pub fn set_name(&mut self, name: String) {
        self.name = name;
        self.problem = None;
    }

    /// The report as the name field holds it, to be saved: new, or a rename of
    /// the one under the cursor. A missing name is reported and nothing is
    /// returned.
    pub fn begin_save(&mut self) -> Option<SaveRequest> {
        if self.busy {
            return None;
        }
        let spec = self.selected_spec()?.clone();
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            self.problem = Some(Problem::NameMissing);
            return None;
        }
        self.busy = true;
        self.problem = None;
        let rename = self.unsaved.is_some() || self.name_is_changed();
        let forget = if self.remove_missing {
            self.counted_gone()
                .into_iter()
                .map(|hit| hit.path.clone())
                .collect()
        } else {
            Vec::new()
        };
        Some(SaveRequest {
            id: self.selected().map(|query| query.id),
            name,
            spec,
            rename,
            forget,
        })
    }

    /// The query is saved; the list is loaded again, with the cursor on it.
    pub fn saved(&mut self, id: SavedQueryId) {
        self.select_after_load = Some(id);
        self.edit_open = false;
        self.unsaved = None;
        self.template_choice = 0;
        self.hit_counts.remove(&id);
        self.results = None;
    }

    /// Asks "really delete?" for the query shown.
    pub fn ask_delete(&mut self) {
        if !self.busy && self.selected().is_some() {
            self.export = None;
            self.edit_open = false;
            self.confirming_delete = true;
        }
    }

    pub fn begin_delete(&mut self) -> Option<SavedQueryId> {
        if self.busy || !self.confirming_delete {
            return None;
        }
        let id = self.selected()?.id;
        self.confirming_delete = false;
        self.busy = true;
        self.problem = None;
        Some(id)
    }

    /// The query is gone; the list is loaded again with the cursor nowhere.
    pub fn deleted(&mut self, id: SavedQueryId) {
        self.hit_counts.remove(&id);
        self.cursor = None;
        self.name.clear();
        self.leave_query();
    }

    /// The selected criteria as a question to the index, with the number of
    /// the run its answer is for; nothing when no row is selected.
    pub fn begin_run(&mut self) -> Option<(u64, QuerySpec)> {
        let spec = self.selected_spec()?.clone();
        self.run_serial = self.run_serial.wrapping_add(1);
        self.problem = None;
        self.results = None;
        self.export = None;
        self.exported = None;
        Some((self.run_serial, spec))
    }

    /// The answer of run `serial`; one of an older run is dropped.
    pub fn ran(&mut self, serial: u64, hits: Vec<QueryHit>) {
        if serial != self.run_serial {
            return;
        }
        if let Some(id) = self.selected().map(|query| query.id) {
            self.hit_counts.insert(id, hits.len());
        }
        self.results = Some(Results { hits });
        if let Some(folder) = self.export_when_ran.take() {
            self.start_export(folder);
        }
    }

    /// The hits of the report shown are there, so the export can open now.
    pub fn export_when_ready(&mut self, folder: PathBuf) {
        if self.results.is_some() {
            self.start_export(folder);
        } else {
            self.export_when_ran = Some(folder);
        }
    }

    /// The hits counted for the list.
    pub fn counted(&mut self, counts: Vec<(SavedQueryId, usize)>) {
        self.hit_counts.extend(counts);
    }

    /// Opens the step that asks before anything is copied; with nothing to
    /// copy it shows that and the confirm button stays off.
    pub fn start_export(&mut self, folder: PathBuf) {
        if !self.busy {
            self.confirming_delete = false;
            self.edit_open = false;
            self.exported = None;
            self.export = Some(ExportStep { folder });
        }
    }

    pub fn set_export_folder(&mut self, folder: &Path) {
        if let Some(step) = self.export.as_mut() {
            folder.clone_into(&mut step.folder);
        }
    }

    /// What to copy and where, once the user said go.
    pub fn begin_export(&mut self) -> Option<ExportRequest> {
        if self.busy {
            return None;
        }
        let folder = self.export.take()?.folder;
        let hits = self.results.as_ref()?.hits.clone();
        self.busy = true;
        self.problem = None;
        Some(ExportRequest { hits, folder })
    }

    pub fn export_done(&mut self, summary: ExportSummary) {
        self.busy = false;
        self.exported = Some(summary);
    }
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
