//! The messages of the Hermes pages. A view sends [`Message`]; the app passes
//! each variant on as its own message of the same name.

use std::collections::HashMap;
use std::path::PathBuf;

use ncrs_config::file_list_tags::{TagExceptions, TagGroup};
use ncrs_core::PanelSide;
use ncrs_filing::filing::ActivityBatch;
use ncrs_filing::filing::FilingMessage;
use ncrs_filing::query_work::{ExportSummary, QueryHit};
use ncrs_filing::rules_work::{DocumentForRule, RulesLoad, SortTry};
use ncrs_filing::tags_work::{TagsFailure, TagsLoaded};
use ncrs_index::{
    HermesCounts, IncludeOutcome, RuleId, RuleMail, RuleStage, SavedQuery, SavedQueryId,
};
use ncrs_pipeline::Load;

use crate::condition_editor::ConditionEdit;
use crate::filing_status::SourceQuestions;
use crate::hermes_column::{ColumnReading, ColumnStage};
use crate::read_errors::ReadErrorGroup;
pub use crate::sorting_page::SortingMessage;
pub use crate::suggest::SuggestMessage;
pub use crate::target_dialog::TargetsMessage;
use crate::watching::SourceRun;

/// What the views of the Hermes pages send.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Filing(FilingMessage),
    FilingStatus(FilingStatusMessage),
    HermesOverview(HermesOverviewMessage),
    Rules(RulesMessage),
    Sorting(SortingMessage),
    Targets(TargetsMessage),
    Suggest(SuggestMessage),
    SavedQueries(SavedQueriesMessage),
    Tags(TagsMessage),
    Activity(ActivityMessage),
    /// The background filing of the watched sources is done: what each one
    /// came to.
    ContinuousFiled(Result<Vec<SourceRun>, String>),
    /// The automatic run of the watched mail source of this account folder is
    /// done: how many mails it filed.
    MailAutomaticDone {
        account: String,
        folder: String,
        result: Result<usize, String>,
    },
    HermesColumn(HermesColumnMessage),
    HermesFile(HermesFileMessage),
    /// The tags page offers to show the tags in the file list: the settings
    /// switch of the same name.
    ToggleFileListTags,
}

/// The keys of the read errors page that act on the cursor row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadErrorCursorKey {
    ProcessAgain,
    CopyReason,
}

/// Everything the filing status page sends.
#[derive(Debug, Clone, PartialEq)]
pub enum FilingStatusMessage {
    /// Shows the activity page.
    Open,
    /// Shows the questions that wait: the plan of their source, or the page of
    /// the sources when several have some.
    OpenWaiting,
    /// The key or the link of the status bar: the question of the file under the cursor. The
    /// app turns it into [`Self::OpenQuestionOf`], or into [`Self::Open`] where the cursor
    /// file has no question.
    OpenQuestion,
    /// The question of this file: the plan of the source it lies in, on its row.
    OpenQuestionOf(PathBuf),
    /// The once-a-second look at the pipeline.
    Tick,
    /// The module and runner of the previous settings are gone; the one of
    /// the generation starts now.
    Restarted(u64),
    TogglePause,
    /// The counts of Hermes and the open questions of the sources, read in the
    /// background.
    HermesCounts {
        counts: Result<HermesCounts, String>,
        questions: Result<Vec<SourceQuestions>, String>,
        mail_senders: std::collections::HashMap<PathBuf, String>,
        excluded: Result<Vec<PathBuf>, String>,
    },
    /// The "Zeigen" of an error row: show its file in the panel.
    ErrorActivated(PathBuf),
    /// The "Mail zeigen" of an error row whose file came with a mail.
    ErrorMailActivated(PathBuf),
    /// The button of the detail: these files are read again.
    ProcessFilesAgain(Vec<PathBuf>),
    /// The button under the list: every file of the list is read again.
    ProcessAllAgain,
    /// The button of a group: its files are read again.
    ProcessGroupAgain(ReadErrorGroup),
    /// The head of a group of the read errors was pressed: it opens or closes.
    ToggleGroup(ReadErrorGroup),
    OpenGroup(ReadErrorGroup),
    CloseGroup(ReadErrorGroup),
    /// Shift+Right: every group is open.
    OpenAllGroups,
    /// Space on a file: it is marked, or no longer.
    Mark(PathBuf),
    /// The head of the technical message in the pane was pressed: it folds or opens.
    ToggleTechnical,
    /// The files Hermes leaves alone from now on.
    ExcludeFiles(Vec<PathBuf>),
    /// The file is part of Hermes again.
    IncludeFile(PathBuf),
    /// The technical message of the file goes to the clipboard.
    CopyReason(PathBuf),
    /// The button that loads the second text recognition.
    LoadOcrModels,
    /// A key of the page that acts on the file under the cursor. The app turns it into the
    /// message of that file, since only it knows where the cursor is.
    CursorKey(ReadErrorCursorKey),
    /// The documents of locations removed from the settings left the index.
    LocationsForgotten(Result<(), String>),
    /// The folders saved after the start, looked up in the background; empty
    /// when that failed.
    LocationsResolved(Vec<ncrs_filing::filing::ResolvedLocation>),
}

/// What the background reads for the Hermes column answer with.
#[derive(Debug, Clone, PartialEq)]
pub enum HermesColumnMessage {
    /// One stage of the reading for `directory` of a panel.
    Read {
        side: PanelSide,
        directory: PathBuf,
        stage: ColumnStage,
        result: Result<ColumnReading, String>,
    },
    /// Whether a file read again that finished now waits for the user.
    ReadAgainEnded {
        path: PathBuf,
        result: Result<bool, String>,
    },
    /// Hermes was told to leave these paths alone.
    Excluded {
        paths: Vec<PathBuf>,
        result: Result<(), String>,
    },
}

/// What the buttons for the protection of the index send.
#[derive(Debug, Clone, PartialEq)]
pub enum HermesOverviewMessage {
    SetLoad(Load),
    EncryptNow,
    TryAgain,
    EnterRecoveryKey,
    /// Opens the question whether to remove the index and begin again.
    AskStartOver,
    ConfirmStartOver,
    CancelStartOver,
    /// Opens the dialog that sets up the index.
    OpenIndexSetup,
    /// The dialog that sets up the index.
    IndexSetup(crate::index_setup::IndexSetupMessage),
}

/// The pages of the settings that the Hermes crate fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HermesPage {
    Sorting,
    SavedQueries,
    Tags,
    Inspection,
    Activity,
}

/// Everything the saved queries page sends.
#[derive(Debug, Clone, PartialEq)]
pub enum SavedQueriesMessage {
    /// The work of the generation is done, with the saved queries. Dropped
    /// when the page was closed or opened again meanwhile.
    Loaded {
        generation: u64,
        result: Result<Vec<SavedQuery>, String>,
    },
    /// The hits of every saved query, for the list.
    Counted {
        generation: u64,
        result: Result<Vec<(SavedQueryId, usize)>, String>,
    },
    /// "Ändern" on the report at this position: the dialog opens.
    Edit(usize),
    /// "+ Report": the dialog of a new report opens.
    New,
    /// An entry of the template list of the new report (0: none).
    Template(usize),
    /// The search opens on the criteria of the report, to change that one.
    EditInSearch,
    NameChanged(String),
    /// Enter in the name field or the button: saves the name and criteria.
    Save,
    Saved {
        generation: u64,
        result: Result<SavedQueryId, String>,
    },
    /// "Entfernen" on the report at this position: the question opens.
    AskDelete(usize),
    /// Closes the dialog that is up; a search that is not saved is dropped.
    CancelStep,
    ConfirmDelete,
    Deleted {
        generation: u64,
        result: Result<SavedQueryId, String>,
    },
    /// Asks the index for the hits of the selected report.
    Ran {
        generation: u64,
        serial: u64,
        result: Result<Vec<QueryHit>, String>,
    },
    /// The box that takes the missing hits out of the index with the save.
    ToggleRemoveMissing,
    /// ↑ and ↓ in the dialog: the cursor of the listed hits moves this far.
    StepHit(isize),
    /// ⇥ and ⇧⇥ in the dialog: the keys go to the next (previous) part of it.
    StepFocus {
        back: bool,
    },
    /// ⏎ in the dialog: acts on the part the keys are on.
    EnterKey,
    /// ␣ in the dialog: acts on the part the keys are on.
    SpaceKey,
    /// "Ordner zeigen" on a missing hit.
    ShowFolderOf(PathBuf),
    /// "Exportieren" on the report at this position: it runs, then the
    /// dialog asks where to and shows what would be copied.
    StartExport(usize),
    /// Opens the system folder dialog for the target folder.
    PickFolder,
    FolderPicked(Option<PathBuf>),
    /// Enter in the export step: copies.
    Export,
    Exported {
        generation: u64,
        result: Result<ExportSummary, String>,
    },
}

/// Everything the tags page sends.
#[derive(Debug, Clone, PartialEq)]
pub enum TagsMessage {
    /// The work of the generation is done, with what the page shows now.
    /// Dropped when the page was closed or opened again meanwhile.
    Done {
        generation: u64,
        result: Result<TagsLoaded, TagsFailure>,
    },
    /// The tags the file list shows against their group, read when the index
    /// opens.
    ExceptionsRead(Result<TagExceptions, String>),
    /// Folds a group shut or open.
    ToggleOpen(TagGroup),
    /// The link behind a long group.
    Unfold(TagGroup),
    /// Opens the rules page, from the message that rules hold a tag.
    /// The rules that ask for this tag open under Sorting, filtered to it.
    OpenRules(String),
    /// One rule that asks for the tag opens under Sorting, with its dialog.
    OpenRule(RuleId),
    ToggleTag {
        group: TagGroup,
        tag: String,
    },
    ToggleGroup(TagGroup),
    SearchChanged(String),
    StartRename(String),
    RenameChanged(String),
    /// Enter in the field of the new name, or the button of the dialog.
    ConfirmRename,
    AskDelete(String),
    ConfirmDelete,
    /// "Take out of the rules and remove …" in the box of a tag that rules use:
    /// the question with the rules before and after opens.
    AskRelease(String),
    ConfirmRelease,
    /// Closes the box of a tag that rules use.
    DismissProblem,
    /// Closes the dialog that is up.
    CancelStep,
    /// The menu of the row of an own tag opens: Option tapped on its row or a
    /// right click on its cells.
    OpenRowMenu(String),
    /// Up or Down in the menu of the row.
    RowMenuStep(isize),
    RowMenuHover(usize),
    /// Enter, or a click on the entry.
    RowMenuPick(Option<usize>),
    CloseRowMenu,
}

/// What the Hermes commands do with the file under the cursor of the active
/// panel.
#[derive(Debug, Clone, PartialEq)]
pub enum HermesFileMessage {
    ProcessAgain,
    /// Opens the filing tab for the folder under the cursor.
    FileOnce,
    /// Opens the dialog of the source at the folder under the cursor, a new
    /// one when the folder is no source yet.
    WatchSource,
    /// The same for the target at the folder under the cursor.
    AddTarget,
    /// Excludes the file, or includes it again when it is excluded.
    ToggleExclusion,
    ShowInInspection,
    /// The files "process again" stands for: folders resolved to their
    /// documents, excluded ones left out.
    ProcessAgainFound(Result<Vec<PathBuf>, String>),
    /// The documents without stored text, found after the OCR models arrived;
    /// they are read again without a question.
    TextlessFound(Result<Vec<PathBuf>, String>),
    /// The same search after the button in the settings: it also says when it found nothing, or
    /// could not queue anything.
    TextlessFoundOnRequest(Result<Vec<PathBuf>, String>),
    /// The question about many files of the watched sources: yes.
    ConfirmProcessAgain,
    /// The question about many files of the watched sources: no, or Escape.
    CancelProcessAgain,
    Included {
        path: PathBuf,
        result: Result<IncludeOutcome, String>,
    },
}

/// Everything the rules page sends.
#[derive(Debug, Clone, PartialEq)]
pub enum RulesMessage {
    /// The work of the generation is done, with the rules. Dropped when the
    /// page was closed or opened again meanwhile.
    Loaded {
        generation: u64,
        result: Result<RulesLoad, String>,
    },
    /// What each rule has filed, read again after a run or an undo.
    Counted {
        generation: u64,
        result: Result<HashMap<RuleId, u64>, String>,
    },
    /// A rule of mail was confirmed `oks` times in a row without a change:
    /// asks whether it may run by itself from now on. Questions queue.
    AskAutomatic {
        rule: RuleId,
        oks: u32,
    },
    /// The answer of that question: yes sets the rule to automatic.
    AutomaticAnswer(bool),
    /// The write of a yes is done.
    AutomaticSet(Result<(), String>),
    /// The mail part of every rule (the same generation as `Loaded`).
    MailsLoaded {
        generation: u64,
        result: Result<Vec<(RuleId, RuleMail)>, String>,
    },
    /// The switch of the rule at this position.
    ToggleAt(usize),
    /// Moves the rule at this position up (`-1`) or down (`1`) in the order.
    ReorderAt {
        index: usize,
        delta: isize,
    },
    /// "Entfernen" on the rule at this position: the question opens.
    AskDelete(usize),
    CancelDelete,
    ConfirmDelete,
    Changed {
        generation: u64,
        result: Result<(), String>,
    },
    /// Shows all rules again after the page was opened for one tag.
    ClearTagFilter,
    /// "Ändern" on the rule at this position: its dialog opens.
    Edit(usize),
    Form(RuleFormMessage),
    /// The form has rested for the debounce time since the edit of this
    /// try generation.
    TryElapsed(u64),
    /// The try of the generation is done. Dropped when the form was edited
    /// meanwhile.
    Tried {
        generation: u64,
        result: Result<SortTry, String>,
    },
    /// The dry run over the mails of a proposed mail rule is done.
    MailTried {
        generation: u64,
        result: Result<ncrs_filing::sorting::MailTry, String>,
    },
    /// "+ Regel…" on a target: the form for a new rule of it.
    NewIn(ncrs_index::TargetId),
    /// What the index knows of the document a rule is made from; the form
    /// that waited for it fills in unless the user already typed.
    DocumentLoaded(Result<Option<DocumentForRule>, String>),
}

/// Everything the form of a rule sends.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleFormMessage {
    Name(String),
    Condition(ConditionEdit),
    /// The text of the pattern field.
    Pattern(String),
    /// The text of the subfolder field.
    Subfolder(String),
    /// "Unterordner wählen…": the app asks for a folder inside the target.
    ChooseSubfolder,
    /// The folder the chooser gave, `None` when it was cancelled.
    SubfolderPicked(Option<PathBuf>),
    /// A block chip: adds `{name}` to the pattern.
    PatternChip(&'static str),
    /// "{block} einsetzen": the first block of the pattern that does not exist
    /// becomes `{name}`.
    FixUnknownBlock(&'static str),
    /// The pointer is over the block's chip, or left it: the line under the chips tells what it does.
    FocusBlock(Option<&'static str>),
    /// "Für Mails" folds open or shut.
    ToggleMailSection,
    /// The target dropdown.
    Destination(ncrs_index::TargetId),
    TagInput(String),
    /// The link that offers a tag of its own.
    OpenTagInput,
    AddTag,
    RemoveTag(String),
    /// The folder of the mail account the mail is moved to after filing.
    MailMoveTo(String),
    /// The checkbox in front of the folder: the mail is moved after filing, or left.
    MailMoveOn(bool),
    /// "Stufe": switching to automatic may ask first.
    SetStage(RuleStage),
    /// "Trotzdem automatisch" and its way back.
    ConfirmAutomatic,
    CancelAutomatic,
    Save,
    Cancel,
    /// The work of the generation is done. Dropped when the page was closed
    /// or opened again meanwhile.
    Saved {
        generation: u64,
        result: Result<RuleId, String>,
    },
}

/// Everything the activity page sends.
#[derive(Debug, Clone, PartialEq)]
pub enum ActivityMessage {
    Loaded {
        generation: u64,
        result: Result<Vec<ActivityBatch>, String>,
    },
    ShowFile(PathBuf),
    /// The mail of a row of a mail run is shown in the mail tab.
    ShowMail(ncrs_index::DocumentId),
    OpenWaiting,
    OpenReadErrors,
    /// "Konten öffnen" beside a mailbox with trouble.
    OpenAccounts,
    /// The head of a day folds it open or shut; the key at its right and the arrows do the same.
    ToggleDay(i64),
    FoldDay(i64),
    UnfoldDay(i64),
    /// Enter on a row: the detail beside the list already shows what the cursor stands on.
    Pick,
    /// Enter on a row with a button in the detail ("Frage ansehen"): the keyboard goes there.
    FocusDetail,
    /// The button of the detail the keyboard is on; `None` gives the keyboard back to the list.
    SetDetailFocus(Option<usize>),
    /// "/": the filter field takes the keyboard.
    FocusFilter,
    /// "im Verlauf zeigen": the journal opens with that run under the cursor.
    ShowRunInJournal(ncrs_index::BatchId),
    /// "im Verlauf beantworten": the journal opens with the question under the cursor.
    ShowQuestionInJournal,
    SwitchView(crate::activity_page::ActivityView),
    /// Typing in the filter field above the list.
    Filter(String),
    /// "Trotzdem zurücklegen…" on a file whose old place is taken: the question opens.
    AskPutBack {
        run: ncrs_index::BatchId,
        path: PathBuf,
    },
    CancelPutBack,
    /// The answer of the question: beside the other file, or replacing it.
    PutBack(ncrs_filing::filing::PutBack),
    /// "Trotzdem zurücklegen" on a file the user changed: no question follows.
    PutBackNow {
        run: ncrs_index::BatchId,
        path: PathBuf,
    },
    /// "So lassen" on one file that stayed.
    KeepStayed {
        run: ncrs_index::BatchId,
        path: PathBuf,
    },
    /// "Alle so lassen" on a run.
    KeepAllStayed(ncrs_index::BatchId),
    /// What settling files that stayed came to. Dropped when the page was closed meanwhile.
    StayDecided {
        generation: u64,
        result: Result<Option<String>, String>,
    },
    /// "Rückgängig" on a run: the question with the preview opens.
    AskUndo(ncrs_index::BatchId),
    /// "Rückgängig" on one mail of a run: the question with the preview opens.
    AskUndoMail {
        run: ncrs_index::BatchId,
        mail: ncrs_index::DocumentId,
    },
    /// The stage of each rule that works on mail, read with the runs.
    StagesLoaded {
        generation: u64,
        result: Result<Vec<ncrs_filing::filing::ActivityRuleStage>, String>,
    },
    /// When the oldest run happened, read with the runs.
    OldestRunLoaded {
        generation: u64,
        result: Result<Option<i64>, String>,
    },
    CancelUndo,
    ConfirmUndo,
    /// The undo of the generation is done. Dropped when the page was closed
    /// or opened again meanwhile.
    Undone {
        generation: u64,
        result: Result<ncrs_filing::filing::ActivityUndo, String>,
    },
    /// The question about the rule of an undone run: back to "with OK".
    ReturnRuleToOk,
    /// The question about the rule: change it in its form.
    ChangeRule,
    /// "Regel bearbeiten…" in the detail of a rule: its form opens.
    EditRule(ncrs_index::RuleId),
    /// The question about the rule: leave it as it is.
    LeaveRule,
    /// The "mit OK" side of the stage of a rule on the page.
    SetRuleWithOk(ncrs_index::RuleId),
    /// "Alles zeigen" under the journal: read the older runs too.
    ShowAll,
    RuleStageSet(Result<(), String>),
    /// Enter in the dialog that is up.
    Enter,
}
