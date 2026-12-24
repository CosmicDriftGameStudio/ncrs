//! The reads that feed the status page and the title and status bar.

use std::time::SystemTime;

use iced::Task;
use ncrs_config::config::SourceSetting;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::FilingModule;
use ncrs_filing::sorting::{question_count, SortingAccess};
use ncrs_pipeline::{Load, Runner, RunnerState, Snapshot};

use super::column::{refresh_hermes_column, settle_reading_again};
use super::{watching, Outcome};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::filing_status::SourceQuestions;
use crate::message::{FilingStatusMessage, HermesPage, Message};
use crate::read_errors::ReadErrorGroup;
use crate::state::Hermes;
use crate::ui::filing_status::marked_files;

/// Reads the counts of Hermes and the questions of the sources on the blocking
/// pool: the intake may hold the index for as long as it hashes a large file.
pub fn request_hermes_counts(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(reader) = hermes
        .filing
        .as_ref()
        .and_then(FilingModule::hermes_counts_reader)
    else {
        return Task::none();
    };
    let access = hermes.sorting_access(&ctx.trash.0);
    let sources = hermes.filing_config.sources.clone();
    let failed: Vec<_> = hermes
        .filing_status
        .errors_newest_first()
        .map(|error| error.file.clone())
        .collect();
    hermes.filing_status.counts_requested();
    Task::perform(
        tokio::task::spawn_blocking(move || {
            let questions = access
                .ok_or_else(|| INDEX_NOT_OPEN.to_owned())
                .and_then(|sorting_access| questions_of(&sources, &sorting_access));
            let senders = reader.mail_senders(&failed);
            let excluded = reader.excluded_paths();
            (reader.read(), questions, senders, excluded)
        }),
        |joined| {
            let (counts, questions, mail_senders, excluded) = joined.unwrap_or_else(|err| {
                let reason = err.to_string();
                (
                    Err(reason.clone()),
                    Err(reason.clone()),
                    Default::default(),
                    Err(reason),
                )
            });
            Message::FilingStatus(FilingStatusMessage::HermesCounts {
                counts,
                questions,
                mail_senders,
                excluded,
            })
        },
    )
}

/// The open questions of the sources that are not paused.
fn questions_of(
    sources: &[SourceSetting],
    access: &SortingAccess,
) -> Result<Vec<SourceQuestions>, String> {
    sources
        .iter()
        .filter(|setting| setting.paused.is_none())
        .map(|setting| {
            Ok(SourceQuestions {
                source: setting.source.path.clone(),
                count: question_count(access, &setting.source)?,
            })
        })
        .collect()
}

/// The plan of the source the file lies in, on the row of the file; where no source holds it,
/// the same as [`open_waiting`].
fn open_question_of(hermes: &Hermes, file: std::path::PathBuf, actions: &mut Vec<Action>) {
    let holding = hermes
        .filing_config
        .sources
        .iter()
        .find(|setting| file.starts_with(&setting.source.path));
    match holding {
        Some(setting) => actions.push(Action::OpenPlanAt {
            source: setting.source.clone(),
            file,
        }),
        None => open_waiting(hermes, actions),
    }
}

/// The questions that wait for the user: the plan of the source that has them,
/// the page of the sources when there are several, the activity when nothing
/// waits any more.
pub fn open_waiting(hermes: &Hermes, actions: &mut Vec<Action>) {
    let asking: Vec<&SourceSetting> = hermes
        .filing_config
        .sources
        .iter()
        .filter(|setting| {
            let questions = hermes.filing_status.questions();
            questions
                .iter()
                .any(|asked| asked.source == setting.source.path)
        })
        .collect();
    actions.push(match asking.as_slice() {
        [] => Action::ShowPage(HermesPage::Activity),
        [only] => Action::OpenPlan {
            source: only.source.clone(),
            once: false,
        },
        _ => Action::ShowPage(HermesPage::Sorting),
    });
}

impl Hermes {
    /// Takes in the latest snapshot of the pipeline and of the module.
    pub fn refresh_filing_snapshot(&mut self, now: SystemTime) {
        let snapshot = self
            .pipeline
            .as_ref()
            .map_or_else(Snapshot::off, Runner::snapshot);
        self.filing_status.set_snapshot(snapshot, now);
    }

    /// The pipeline, unless it is stopped.
    pub fn live_pipeline(&self) -> Option<&Runner> {
        self.pipeline
            .as_ref()
            .filter(|runner| runner.state() != RunnerState::Off)
    }

    /// The pause button: a paused runner is not resumed while the Hermes
    /// switch is off, because resuming would call the model again.
    pub fn toggle_pause(&mut self) {
        let hermes_on = self.filing_config.hermes_on();
        let Some(runner) = self.live_pipeline() else {
            return;
        };
        match runner.snapshot().state {
            RunnerState::Paused if hermes_on => runner.resume(),
            RunnerState::Running | RunnerState::Idle => runner.pause(),
            RunnerState::Paused | RunnerState::Off => return,
        }
        self.paused_by_switch_off = false;
    }

    /// The switch went off and the module stays: stop its runner now.
    pub fn pause_for_switch_off(&mut self) {
        let Some(runner) = self.live_pipeline() else {
            return;
        };
        if runner.snapshot().state != RunnerState::Paused {
            runner.pause();
            self.paused_by_switch_off = true;
        }
    }

    /// The switch went on and the module stays: resume what the switch paused.
    pub fn resume_after_switch_on(&mut self) {
        if !std::mem::take(&mut self.paused_by_switch_off) {
            return;
        }
        if let Some(runner) = self.live_pipeline() {
            runner.resume();
        }
    }

    pub fn set_pipeline_load(&mut self, load: Load, now: SystemTime) {
        let Some(runner) = self.live_pipeline() else {
            return;
        };
        runner.set_load(load);
        if let Some(module) = self.filing.as_mut() {
            module.set_load(load);
        }
        self.refresh_filing_snapshot(now);
    }
}

/// The Read errors page is shown: the snapshot is taken at once.
pub fn open_filing_status_page(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Outcome {
    hermes.filing_status.open_page();
    hermes.refresh_filing_snapshot(ctx.now);
    (Task::none(), vec![Action::CloseContextMenu])
}

pub fn update_filing_status(
    hermes: &mut Hermes,
    message: FilingStatusMessage,
    ctx: &Ctx<'_>,
) -> Outcome {
    let mut actions = Vec::new();
    let task = filing_status_step(hermes, message, ctx, &mut actions);
    (task, actions)
}

fn filing_status_step(
    hermes: &mut Hermes,
    message: FilingStatusMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        FilingStatusMessage::Open | FilingStatusMessage::OpenQuestion => {
            actions.push(Action::ShowPage(HermesPage::Activity))
        }
        FilingStatusMessage::OpenWaiting => open_waiting(hermes, actions),
        FilingStatusMessage::OpenQuestionOf(file) => open_question_of(hermes, file, actions),
        FilingStatusMessage::Restarted(generation) => {
            actions.push(Action::FilingRestarted(generation))
        }
        FilingStatusMessage::Tick => return tick(hermes, ctx, actions),
        FilingStatusMessage::TogglePause => {
            hermes.toggle_pause();
            hermes.refresh_filing_snapshot(ctx.now);
        }
        FilingStatusMessage::HermesCounts {
            counts,
            questions,
            mail_senders,
            excluded,
        } => {
            hermes.filing_status.set_mail_senders(mail_senders);
            hermes.filing_status.excluded_arrived(excluded);
            hermes.filing_status.counts_arrived(counts);
            hermes.filing_status.questions_arrived(questions);
        }
        FilingStatusMessage::ErrorActivated(path) => actions.push(Action::RevealFile(path)),
        FilingStatusMessage::ErrorMailActivated(path) => actions.push(Action::ShowMailOfFile(path)),
        FilingStatusMessage::ProcessFilesAgain(files) => {
            actions.push(Action::ReadPathsAgain(files))
        }
        FilingStatusMessage::ProcessMarkedAgain => {
            let listed = hermes.filing_status.read_error_files();
            let files = marked_files(&listed, &hermes.list);
            actions.push(Action::ReadPathsAgain(files));
        }
        FilingStatusMessage::ProcessAllAgain => {
            read_errors_again(hermes, |group| group.is_in_read_all(), actions)
        }
        FilingStatusMessage::ProcessGroupAgain(group) => {
            read_errors_again(hermes, |found| found == group, actions)
        }
        FilingStatusMessage::ToggleTechnical => {
            hermes.filing_status.read_errors_mut().toggle_technical()
        }
        FilingStatusMessage::ExcludeFiles(files) => {
            return super::hermes_file::exclude_from_hermes(hermes, files, actions);
        }
        FilingStatusMessage::ExcludeMarked => {
            let listed = hermes.filing_status.read_error_files();
            let files = marked_files(&listed, &hermes.list);
            return super::hermes_file::exclude_from_hermes(hermes, files, actions);
        }
        FilingStatusMessage::IncludeFile(file) => {
            return super::hermes_file::toggle_hermes_exclusion(hermes, file, true, actions);
        }
        FilingStatusMessage::CopyReason(file) => {
            let technical = hermes
                .filing_status
                .read_error_files()
                .into_iter()
                .find(|listed| listed.file == file)
                .and_then(|listed| {
                    listed
                        .message
                        .map(|reason| format!("{}: {reason}", file.display()))
                });
            actions.extend(technical.map(Action::CopyText));
        }
        FilingStatusMessage::LoadOcrModels => actions.push(Action::OpenOcrModels),
        FilingStatusMessage::LocationsResolved(resolved) => {
            super::lifecycle::take_up_resolved_locations(hermes, resolved)
        }
        FilingStatusMessage::LocationsForgotten(result) => {
            actions.extend(result.err().map(Action::ShowError))
        }
    }
    Task::none()
}

fn read_errors_again(
    hermes: &Hermes,
    wanted: impl Fn(ReadErrorGroup) -> bool,
    actions: &mut Vec<Action>,
) {
    let listed = hermes.filing_status.read_error_files().into_iter();
    let files: Vec<_> = listed
        .filter(|error| wanted(error.group))
        .map(|error| error.file)
        .collect();
    if !files.is_empty() {
        actions.push(Action::ReadPathsAgain(files));
    }
}

/// The once-a-second look at the pipeline.
fn tick(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    actions.push(Action::RefreshDocumentsFacts);
    hermes.refresh_filing_snapshot(ctx.now);
    refresh_hermes_column(hermes, ctx);
    let settled = settle_reading_again(hermes, ctx, actions);
    actions.push(Action::EnsureAiModel);
    watching::run_watching(hermes, ctx, actions);
    let counts = if hermes.live_pipeline().is_some() && hermes.filing_status.tick_wants_counts() {
        request_hermes_counts(hermes, ctx)
    } else {
        Task::none()
    };
    Task::batch([counts, settled])
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::path::PathBuf;

    use ncrs_config::config::Filing;
    use ncrs_intake::{LocationTransfer, OnNoText, OnSeveralTargets, SortSource};
    use ncrs_pipeline::{Settings, SystemClock};

    use std::sync::Arc;

    use super::*;

    fn hermes_on_a_running_pipeline(switch_on: bool) -> Hermes {
        Hermes {
            filing_config: Filing {
                enabled: switch_on,
                first_run: false,
                ..Filing::default()
            },
            pipeline: Some(Runner::start(
                Settings::new(Load::Gentle, NonZeroUsize::new(2).unwrap()),
                Vec::new(),
                Vec::new(),
                Arc::new(SystemClock),
            )),
            ..Hermes::default()
        }
    }

    fn source(path: &str) -> SourceSetting {
        SourceSetting {
            source: SortSource {
                path: PathBuf::from(path),
                include: String::new(),
                exclude: String::new(),
                targets: Vec::new(),
                watch: true,
                transfer: LocationTransfer::Move,
                no_text: OnNoText::default(),
                several: OnSeveralTargets::default(),
                own_volume: None,
            },
            paused: None,
        }
    }

    /// What a press on the counter asks for, with the sources `/a` and `/b`
    /// set up and `questions` last read.
    fn asked_by_the_counter(questions: &[(&str, usize)]) -> Vec<Action> {
        let mut hermes = Hermes {
            filing_config: Filing {
                sources: vec![source("/a"), source("/b")],
                ..Filing::default()
            },
            ..Hermes::default()
        };
        hermes.filing_status.questions_arrived(Ok(questions
            .iter()
            .map(|&(path, count)| SourceQuestions {
                source: PathBuf::from(path),
                count,
            })
            .collect()));
        let mut actions = Vec::new();
        open_waiting(&hermes, &mut actions);
        actions
    }

    #[test]
    fn the_counter_opens_the_plan_of_the_only_source_that_asks() {
        let actions = asked_by_the_counter(&[("/a", 0), ("/b", 3)]);

        assert!(matches!(
            actions.as_slice(),
            [Action::OpenPlan { source, once: false }] if source.path.ends_with("b")
        ));
    }

    #[test]
    fn the_counter_opens_the_sources_when_several_ask() {
        let actions = asked_by_the_counter(&[("/a", 1), ("/b", 3)]);

        assert!(matches!(
            actions.as_slice(),
            [Action::ShowPage(HermesPage::Sorting)]
        ));
    }

    #[test]
    fn the_counter_opens_the_activity_when_no_set_up_source_asks() {
        for questions in [&[][..], &[("/removed", 2)][..]] {
            let actions = asked_by_the_counter(questions);

            assert!(matches!(
                actions.as_slice(),
                [Action::ShowPage(HermesPage::Activity)]
            ));
        }
    }

    fn state(hermes: &Hermes) -> RunnerState {
        hermes.pipeline.as_ref().unwrap().snapshot().state
    }

    #[test]
    fn a_paused_runner_stays_paused_while_the_switch_is_off() {
        let mut hermes = hermes_on_a_running_pipeline(false);
        hermes.pause_for_switch_off();
        assert_eq!(state(&hermes), RunnerState::Paused);

        hermes.toggle_pause();

        assert_eq!(state(&hermes), RunnerState::Paused);
    }

    #[test]
    fn switching_on_resumes_only_a_pause_the_switch_made() {
        let mut hermes = hermes_on_a_running_pipeline(false);
        hermes.pause_for_switch_off();
        hermes.filing_config.enabled = true;
        hermes.resume_after_switch_on();
        assert_ne!(state(&hermes), RunnerState::Paused);

        let mut by_user = hermes_on_a_running_pipeline(true);
        by_user.toggle_pause();
        by_user.filing_config.enabled = false;
        by_user.pause_for_switch_off();
        by_user.filing_config.enabled = true;
        by_user.resume_after_switch_on();
        assert_eq!(state(&by_user), RunnerState::Paused);
    }
}
