use std::path::PathBuf;

use ncrs_config::file_list_tags::{FileListTags, TagExceptions};
use ncrs_filing::filing::{FilingModule, Work};
use ncrs_index::{QuerySpec, SavedQueryId};
use ncrs_jobs::Job;
use ncrs_pipeline::Load;
use tokio::sync::mpsc::UnboundedSender;

use crate::message::{HermesPage, Message};

/// The step of the module that starts a change of the protection of the index.
pub type ProtectionStep = fn(&mut FilingModule) -> Option<Work>;

/// The task of a job that reports its progress, made only when the queue
/// starts the job. It gets the sender of the app's progress channel.
pub type ProgressJobBuilder =
    Box<dyn FnOnce(UnboundedSender<ncrs_fs::transfer::Tick>) -> iced::Task<Message>>;

/// A job for the queue and the work that runs it and reports progress.
pub struct StartProgressJob {
    pub job: Job,
    pub build: ProgressJobBuilder,
}

impl std::fmt::Debug for StartProgressJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartProgressJob")
            .field("job", &self.job)
            .finish()
    }
}

/// What the Hermes pages ask of the app, which they cannot do themselves. The
/// app runs the actions in order, right after `update`.
#[derive(Debug)]
pub enum Action {
    CloseContextMenu,
    /// The keyboard goes back to the list of the settings pages.
    LeaveList,
    /// The keyboard goes on to the area after the page, or before it.
    NextArea {
        back: bool,
    },
    /// The settings show this page of the Hermes crate.
    ShowPage(HermesPage),
    /// Shows the file in the active panel.
    RevealFile(PathBuf),
    /// Puts the text on the clipboard.
    CopyText(String),
    /// Opens the question that loads the models of the second text recognition.
    OpenOcrModels,
    /// Opens the mail the file came with.
    ShowMailOfFile(PathBuf),
    /// The module of the previous settings is gone: the one of this
    /// generation starts now.
    FilingRestarted(u64),
    /// The activity page took this run back.
    RunUndone(ncrs_index::BatchId),
    /// Both panels read their folder again, keeping the cursor.
    ReloadPanels,
    ShowNotice(String),
    ShowError(String),
    RequestHermesCounts,
    /// The settings page of the index reads its figures again, when they are due.
    RefreshDocumentsFacts,
    /// The field AI has the model of the current AI setting.
    EnsureAiModel,
    /// Hermes reads these files again.
    ReadPathsAgain(Vec<PathBuf>),
    /// Looks for the documents without text that text recognition can read; the answer is
    /// `HermesFileMessage::TextlessFound`.
    ReadTextlessAgain,
    /// Stops the pipeline and runs the job that encrypts or removes the index.
    ChangeProtection(ProtectionStep),
    /// Opens the question whether to begin again, with this button focused.
    OpenStartOverDialog(usize),
    CloseStartOverDialog,
    /// The setting of the load changes.
    SetLoad(Load),
    /// Builds the module again from the config it started with.
    RestartHermesModule,
    /// The tags the file list shows against their group, as the index has them.
    SetTagExceptions(TagExceptions),
    /// The setting of the tags in the file list changes.
    ChangeFileListTags(FileListTags),
    /// Opens the search on `spec`, in place of the reports page; with a
    /// report, the search changes that one.
    OpenSearchFor {
        spec: QuerySpec,
        report: Option<SavedQueryId>,
    },
    /// Asks for the folder the reports are exported to, starting at the path.
    PickExportFolder(PathBuf),
    /// Put the job into the queue and start it if nothing runs; the work
    /// sends its progress through the app's channel, which the app makes
    /// first.
    StartJobWithProgress(StartProgressJob),
    /// The running job is over: the next one may start.
    FinishJob,
    ClearJobProgress,
    /// Opens the plan of this source in the filing tab; `once` for a folder
    /// that is filed one time.
    OpenPlan {
        source: ncrs_intake::SortSource,
        once: bool,
    },
    /// Opens the plan of this source with the row of `file` (a full path) selected.
    OpenPlanAt {
        source: ncrs_intake::SortSource,
        file: PathBuf,
    },
    /// The mail opens in the mail tab.
    ShowMail(ncrs_index::DocumentId),
    /// Shows the Accounts page of the settings, from the activity page that
    /// names a mailbox with trouble.
    OpenAccounts,
    /// Opens the filing tab on this mail source.
    OpenMailPlan(ncrs_intake::MailSortSource),
    /// Asks for the folder of a source, starting at the path if there is one.
    PickSourceFolder(Option<PathBuf>),
    /// Asks for the folder of a target, starting at the path if there is one.
    PickTargetFolder(Option<PathBuf>),
    /// Asks for a folder inside the target of a rule form, starting at the path.
    PickRuleSubfolder(PathBuf),
    /// Rules, targets or sources changed: the plans decide again.
    RulesChanged,
}
