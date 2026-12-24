use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ncrs_config::config::Filing;
use ncrs_filing::filing::{FilingModule, Phase};
use ncrs_filing::sorting::SortingAccess;
use ncrs_index::KeyStore;

use crate::activity_page::ActivityPage;
use crate::automatic_ask::AutomaticQueue;
use crate::filing_status::FilingStatus;
use crate::hermes_column::{ColumnStage, HermesColumn};
use crate::index_setup::IndexSetup;
use crate::mail_watching::MailWatching;
use crate::message::HermesPage;
use crate::page_list::{Line, PageList};
use crate::question::OpenQuestion;
use crate::reading_again::ReadingAgain;
use crate::rules_page::RulesPage;
use crate::saved_queries::SavedQueries;
use crate::sorting_page::SortingPage;
use crate::source_dialog::SourceDialog;
use crate::suggest::Suggest;
use crate::tags_page::TagsPage;
use crate::target_dialog::{TargetDialog, TargetQuestion};
use crate::watching::Watching;

/// Why the question about many files was asked, which decides what a yes does
/// and which text the dialog shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAgainKind {
    /// "Process again" found files in the watched sources, which Hermes may move.
    ProcessAgain,
    /// The documents without text, found after the OCR models arrived.
    ReadTextless,
}

/// The files a pending question is about, with the kind of the question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmAgain {
    pub paths: Vec<PathBuf>,
    pub kind: ConfirmAgainKind,
    /// The question came from the button that searches for documents without text, so a yes that
    /// queues nothing is answered with a notice instead of silence.
    pub asked_by_button: bool,
}

/// What only the Hermes pages use: the pages that are up. Each page has a
/// generation, so the answer of work that was started for a page that was
/// closed and opened again is not taken for the answer of the new one.
#[derive(Debug, Default)]
pub struct Hermes {
    /// The keyboard in the rows of the open page.
    pub list: PageList,
    /// The question that is up, with the button that has the keyboard.
    pub question: Option<OpenQuestion>,
    /// The line the open page, or the one about to open, is to show; kept until the page has
    /// read its lines.
    pub reveal: Option<Line>,
    /// The files found, held while the question about many files is up. The dialog shows the
    /// front; a question that arrives while one is open waits behind it, so an answer meant for
    /// the open one never lands on another.
    pub confirm_again: VecDeque<ConfirmAgain>,
    /// The documents without text are not all read yet: the question about them was put off,
    /// or their reading was queued and has not finished. The next start asks again. Kept in the
    /// session state.
    pub textless_postponed: bool,
    /// Documents without text were queued in this run; once `reading_again` is empty again,
    /// `textless_postponed` is cleared. Not kept: after a restart nothing is queued any more.
    pub textless_reading: bool,
    /// The start check has run in this run, so a restarted pipeline never asks a second time.
    pub textless_checked_this_start: bool,
    pub sorting: Option<SortingPage>,
    pub source_dialog: Option<SourceDialog>,
    /// The questions whether a rule of mail may run by itself.
    pub automatic: AutomaticQueue,
    /// Which look at the folder of the source dialog is the last one.
    pub source_check: u64,
    pub target_dialog: Option<TargetDialog>,
    pub target_removal: Option<TargetQuestion>,
    pub suggest: Option<Suggest>,
    pub rules: Option<RulesPage>,
    pub rules_generation: u64,
    pub saved_queries: Option<SavedQueries>,
    pub saved_queries_generation: u64,
    pub tags: Option<TagsPage>,
    pub tags_generation: u64,
    pub activity: Option<ActivityPage>,
    pub activity_generation: u64,
    /// The run whose undo question is to open as soon as the activity page has read its runs;
    /// the filing tab asks while the page is still being opened.
    pub undo_to_ask: Option<ncrs_index::BatchId>,
    /// The rule the activity page asked to change: its form opens when the
    /// rules are read.
    pub rule_to_edit: Option<ncrs_index::RuleId>,
    /// The tag the tags page asked the rules of: the rules page shows only
    /// those, from when it opens.
    pub rules_tag_filter: Option<String>,
    /// What the filing status page and the status bar show of the pipeline.
    pub filing_status: FilingStatus,
    /// What the index says about the files and folders the panels show.
    pub hermes_column: HermesColumn,
    /// Reads of the column that are under way. An invalidation does not
    /// remove them: their answer is judged when it arrives, and a stale one is
    /// asked for again then, so no second read runs next to a first.
    pub hermes_reads: HashSet<(PathBuf, ColumnStage)>,
    /// Reads of the column that gave up, until something is invalidated.
    pub hermes_failed_reads: HashSet<(PathBuf, ColumnStage)>,
    /// How far the spinner of a file being read has turned, in radians.
    pub hermes_spinner_angle: f32,
    /// The folder the PDF library is missing from, as of the last pipeline start.
    pub pdf_library_missing: Option<PathBuf>,
    /// Files the user asked to read again and whose end is not yet reported.
    pub reading_again: ReadingAgain,
    /// The dialog that sets up the index.
    pub index_setup: Option<IndexSetup>,
    /// The dialog was offered at this start: leaving it with "Not now" keeps
    /// it from coming back until the next start.
    pub index_setup_offered: bool,
    /// The filing settings of the config file, as last loaded or written.
    pub filing_config: Filing,
    /// The filing module, when the config switches it on.
    pub filing: Option<FilingModule>,
    /// Started once the filing module is ready; dropping it stops the workers.
    pub pipeline: Option<ncrs_pipeline::Runner>,
    /// What the watched sources are to be filed from next.
    pub watching: Watching,
    /// The watched mail sources that are being filed by themselves.
    pub mail_watching: MailWatching,
    /// The module is being rebuilt after an AI setting changed: its
    /// generation and the filing config it starts with.
    pub filing_restart: Option<(u64, Filing)>,
    pub filing_restart_generation: u64,
    /// The runner was paused because the Hermes switch went off while the
    /// module could not be rebuilt; switching on resumes it. A pause the user
    /// set stays.
    pub paused_by_switch_off: bool,
    /// Where the index lives; `None` without a data directory.
    pub index_path: Option<PathBuf>,
    /// Opens the key of the index; the module cannot start without it.
    pub key_store: Option<KeyStoreHandle>,
}

/// The key store of the index, shared with the module that opens it.
#[derive(Clone)]
pub struct KeyStoreHandle(pub Arc<dyn KeyStore + Send + Sync>);

impl std::fmt::Debug for KeyStoreHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KeyStoreHandle")
    }
}

impl Hermes {
    /// `None` while there is no filing module or its index is not open.
    pub fn sorting_access(&self, trash: &Arc<dyn ncrs_fs::Trash>) -> Option<SortingAccess> {
        self.filing.as_ref()?.sorting_access(Arc::clone(trash))
    }

    /// Whether the postponed question is to be asked now: once per run, however often the
    /// pipeline starts.
    pub fn textless_question_due(&mut self) -> bool {
        let due = self.textless_postponed && !self.textless_checked_this_start;
        self.textless_checked_this_start = true;
        due
    }

    /// The pipeline was replaced: the files being read again are lost, and so is the queue of
    /// documents without text. The reminder stays, so the next start asks again.
    pub fn give_up_reading_again(&mut self) {
        drop(self.reading_again.give_up());
        self.textless_reading = false;
    }

    pub fn is_ready(&self) -> bool {
        self.filing
            .as_ref()
            .is_some_and(|module| matches!(module.phase(), Phase::Ready))
    }

    /// The module is ready and has places to look at.
    pub fn is_active(&self) -> bool {
        self.is_ready()
            && self
                .filing
                .as_ref()
                .is_some_and(FilingModule::has_configured_locations)
    }

    /// The module is rebuilt after a setting changed; it is not off then.
    pub fn is_restarting(&self) -> bool {
        self.filing_restart.is_some()
    }

    pub fn is_off(&self) -> bool {
        self.filing.is_none() && !self.is_restarting()
    }

    /// The column asks again for everything that depends on `path`.
    pub fn invalidate_hermes_path(&mut self, path: &Path) {
        self.hermes_column.invalidate_path(path);
        self.hermes_failed_reads.clear();
    }

    /// The page of this state that is loaded, if any.
    pub fn open_page(&self) -> Option<HermesPage> {
        if self.sorting.is_some() {
            Some(HermesPage::Sorting)
        } else if self.saved_queries.is_some() {
            Some(HermesPage::SavedQueries)
        } else if self.tags.is_some() {
            Some(HermesPage::Tags)
        } else if self.activity.is_some() {
            Some(HermesPage::Activity)
        } else if self.filing_status.page_open() {
            Some(HermesPage::Inspection)
        } else {
            None
        }
    }

    /// The line the cursor was put on; `None` while it follows the first row.
    pub fn line(&self) -> Option<&Line> {
        self.list.list().key()
    }

    pub fn go_to(&mut self, line: Line) {
        self.list.list_mut().move_to(line);
    }

    pub fn close_pages(&mut self) {
        self.list.start_over();
        self.question = None;
        self.sorting = None;
        self.suggest = None;
        self.rules = None;
        self.saved_queries = None;
        self.tags = None;
        self.activity = None;
        self.undo_to_ask = None;
        self.filing_status.close_page();
    }
}
