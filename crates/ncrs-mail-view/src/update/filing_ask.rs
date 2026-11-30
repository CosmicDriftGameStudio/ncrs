//! "Einsortieren…": the rules of the filing that would move the marked mails, each with its
//! reason and how far it is trusted, and the way out to a place of the user's own choice.

use iced::Task;
use ncrs_filing::sorting::PlannedFile;
use ncrs_index::{DocumentId, RuleId, RuleStage};

use super::{can_act_on, job_task, move_mails, note_error, nothing, quiet, refusal, Job, Outcome};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::source::{FilingFacts, FilingSuggestion, MailItem, MailRef, SourceError};
use crate::state::State;

/// The same rule that moves to the same folder, for every mail it fits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingOption {
    pub rule: RuleId,
    pub rule_name: String,
    pub folder: String,
    pub stage: RuleStage,
    pub unchanged_oks: u32,
    pub mails: Vec<MailRef>,
    /// What the move writes, by the mail it belongs to.
    pub files: Vec<(DocumentId, PlannedFile)>,
}

impl FilingOption {
    /// The account the move happens in; the folder name belongs to it.
    pub fn account(&self) -> &str {
        self.mails.first().map_or("", |mail| mail.account.as_str())
    }
}

/// What a line of the view stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilingRow {
    Suggestion(usize),
    /// "Ziel wählen…": the folders of the account.
    Choose,
    /// "Regel daraus…": the rule form for a rule made from the mail.
    RuleFromMail,
}

/// The question over the list: where do the marked mails go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingAsk {
    pub mails: Vec<MailRef>,
    /// Subject of the first mail.
    pub subject: String,
    /// Which call the answer belongs to.
    pub round: u64,
    pub loading: bool,
    pub options: Vec<FilingOption>,
    pub cursor: usize,
}

impl FilingAsk {
    /// The lines in the order the view shows them.
    pub fn rows(&self) -> Vec<FilingRow> {
        (0..self.options.len())
            .map(FilingRow::Suggestion)
            .chain([FilingRow::Choose, FilingRow::RuleFromMail])
            .collect()
    }

    pub fn current_row(&self) -> FilingRow {
        self.rows()
            .get(self.cursor)
            .copied()
            .unwrap_or(FilingRow::Choose)
    }
}

/// The options of the suggestions: one per rule and folder, over the mails it fits.
fn options_of(suggestions: Vec<FilingSuggestion>, mails: &[MailRef]) -> Vec<FilingOption> {
    let mut options: Vec<FilingOption> = Vec::new();
    for suggestion in suggestions {
        let Some(mail) = mails.iter().find(|mail| mail.id == suggestion.mail) else {
            continue;
        };
        let files: Vec<(DocumentId, PlannedFile)> = suggestion
            .files
            .into_iter()
            .map(|file| (suggestion.mail, file))
            .collect();
        match options.iter_mut().find(|option| {
            option.rule == suggestion.rule
                && option.folder == suggestion.folder
                && option.account() == mail.account
        }) {
            Some(option) => {
                option.mails.push(mail.clone());
                option.files.extend(files);
            }
            None => options.push(FilingOption {
                rule: suggestion.rule,
                rule_name: suggestion.rule_name,
                folder: suggestion.folder,
                stage: suggestion.stage,
                unchanged_oks: suggestion.unchanged_oks,
                mails: vec![mail.clone()],
                files,
            }),
        }
    }
    options
}

fn facts_of(ctx: &Ctx) -> FilingFacts {
    FilingFacts {
        access: ctx.filing_access.clone(),
        sources: ctx.plan_sources.clone(),
    }
}

/// "Einsortieren…": the marked mails, or the one under the cursor, across all accounts.
pub fn open(state: &mut State, ctx: &Ctx) -> Outcome {
    let targets: Vec<MailItem> = state.targets().into_iter().cloned().collect();
    let Some(first) = targets.iter().find(|item| can_act_on(state, item)) else {
        state.failure = targets.first().map(|item| refusal(state, item));
        return nothing();
    };
    let mails: Vec<MailRef> = targets
        .iter()
        .filter(|item| can_act_on(state, item))
        .map(MailItem::reference)
        .collect();
    state.filing_round += 1;
    state.failure = None;
    state.filing = Some(FilingAsk {
        mails: mails.clone(),
        subject: first.subject.clone(),
        round: state.filing_round,
        loading: true,
        options: Vec::new(),
        cursor: 0,
    });
    let job = Job::Filing {
        round: state.filing_round,
        mails,
        facts: facts_of(ctx),
    };
    quiet(job_task(ctx, job))
}

/// The suggestions came; they are for the question that is open, or they are dropped.
pub fn suggested(
    state: &mut State,
    round: u64,
    result: Result<Vec<FilingSuggestion>, SourceError>,
    ctx: &Ctx,
) -> Outcome {
    let account = state
        .filing
        .as_ref()
        .and_then(|ask| ask.mails.first())
        .map(|mail| mail.account.clone());
    let Some(open_ask) = state.filing.as_mut().filter(|ask| ask.round == round) else {
        return nothing();
    };
    open_ask.loading = false;
    match result {
        Ok(suggestions) => {
            open_ask.options = options_of(suggestions, &open_ask.mails);
            open_ask.cursor = 0;
        }
        Err(error) => note_error(state, account.as_deref(), error, ctx),
    }
    nothing()
}

/// The arrows, the pointer and Enter of the open question.
pub fn menu_key(state: &mut State, message: &Message, ctx: &Ctx) -> Outcome {
    match message {
        Message::MenuUp => step(state, -1),
        Message::MenuDown => step(state, 1),
        Message::MenuCursor(index) => hover(state, *index),
        Message::MenuEnter => return enter(state, ctx),
        _ => {}
    }
    nothing()
}

fn step(state: &mut State, delta: isize) {
    if let Some(ask) = state.filing.as_mut() {
        let last = ask.rows().len().saturating_sub(1);
        ask.cursor = ask.cursor.saturating_add_signed(delta).min(last);
    }
}

pub fn hover(state: &mut State, index: usize) {
    if let Some(ask) = state.filing.as_mut() {
        ask.cursor = index.min(ask.rows().len().saturating_sub(1));
    }
}

/// Enter on the line under the cursor: moves by a rule, opens the folders, or opens the rule
/// form.
pub fn enter(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(ask) = state.filing.take() else {
        return nothing();
    };
    match ask.current_row() {
        FilingRow::Suggestion(index) => match ask.options.get(index) {
            Some(option) => move_mails(state, option.mails.clone(), option.folder.clone(), ctx),
            None => nothing(),
        },
        FilingRow::Choose => super::target_pick::open(state, ask, ctx),
        FilingRow::RuleFromMail => match ask.mails.first() {
            Some(mail) => ask_action(Action::RuleFromMail(mail.clone())),
            None => nothing(),
        },
    }
}

fn ask_action(action: Action) -> Outcome {
    (Task::none(), vec![action])
}

pub fn close(state: &mut State) -> bool {
    state.filing.take().is_some()
}
