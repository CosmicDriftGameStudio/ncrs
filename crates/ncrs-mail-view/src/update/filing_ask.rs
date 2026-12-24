//! "Einsortieren…": the rules of the filing that would move the marked mails, each with its
//! reason and how far it is trusted, and the way out to a place of the user's own choice.

use iced::Task;
use ncrs_filing::sorting::PlannedFile;
use ncrs_index::{DocumentId, RuleId, RuleStage};
use ncrs_ui_kit::page::keys::PageKey;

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
    /// "liegen lassen": the mail stays where it is, the default of a mail no rule fits.
    Leave,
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
    /// The tree of targets under the mails is open.
    pub tree_open: bool,
    /// The mail no rule fits that the choice stands under; 1 to 3 answer for this mail only.
    pub bar: Option<DocumentId>,
}

impl FilingAsk {
    /// The lines in the order the view shows them.
    pub fn rows(&self) -> Vec<FilingRow> {
        (0..self.options.len())
            .map(FilingRow::Suggestion)
            .chain([FilingRow::Choose, FilingRow::RuleFromMail, FilingRow::Leave])
            .collect()
    }

    /// The line that stands for this mail: its rule, or "liegen lassen" when none fits.
    pub fn row_of_mail(&self, mail: ncrs_index::DocumentId) -> usize {
        self.options
            .iter()
            .position(|option| option.mails.iter().any(|fitted| fitted.id == mail))
            .unwrap_or(self.options.len() + 2)
    }

    pub fn has_rule(&self, mail: DocumentId) -> bool {
        self.options
            .iter()
            .any(|option| option.mails.iter().any(|fitted| fitted.id == mail))
    }

    fn is_choice_row(&self) -> bool {
        matches!(
            self.current_row(),
            FilingRow::Choose | FilingRow::RuleFromMail | FilingRow::Leave
        )
    }

    /// The mail the choice stands under: the one at the bar when no rule fits it.
    pub fn mail_at_the_bar(&self) -> Option<DocumentId> {
        self.bar.filter(|_| self.is_choice_row()).filter(|mail| {
            self.mails.iter().any(|listed| listed.id == *mail) && !self.has_rule(*mail)
        })
    }

    /// The bar goes to the mail; a mail no rule fits gets its own choice.
    pub fn focus(&mut self, mail: DocumentId) {
        self.cursor = self.row_of_mail(mail);
        if !self.has_rule(mail) {
            self.bar = Some(mail);
        }
    }

    /// What the arrows stop at: once for each rule and once for each mail no rule fits, with the
    /// line of the cursor.
    fn stops(&self) -> Vec<(usize, Option<DocumentId>)> {
        let mut stops: Vec<(usize, Option<DocumentId>)> = Vec::new();
        for mail in &self.mails {
            let stop = (
                self.row_of_mail(mail.id),
                (!self.has_rule(mail.id)).then_some(mail.id),
            );
            if !stops.contains(&stop) {
                stops.push(stop);
            }
        }
        stops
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

/// "Einsortieren…" for `targets`, across all accounts.
pub fn open(state: &mut State, targets: &[MailItem], ctx: &Ctx) -> Outcome {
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
        tree_open: true,
        bar: Some(first.id),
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
    let under_cursor = state.current().map(|item| item.id);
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
            open_ask.bar = open_ask
                .mails
                .iter()
                .map(|mail| mail.id)
                .find(|mail| !open_ask.has_rule(*mail));
            match under_cursor.filter(|mail| open_ask.mails.iter().any(|listed| listed.id == *mail))
            {
                Some(mail) => open_ask.focus(mail),
                None => open_ask.cursor = 0,
            }
        }
        Err(error) => note_error(state, account.as_deref(), error, ctx),
    }
    nothing()
}

/// A key of every page while the question is open.
pub fn key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    match key {
        PageKey::Move(way) => step(state, way.rows(isize::MAX)),
        PageKey::Enter => return enter(state, ctx),
        PageKey::Escape | PageKey::Menu => state.filing = None,
        _ => {}
    }
    nothing()
}

/// The pointer and the digits of the open question.
pub fn menu_key(state: &mut State, message: &Message, ctx: &Ctx) -> Outcome {
    match message {
        Message::MenuCursor(index) => hover(state, *index),
        Message::MenuRow(index) => {
            hover(state, *index);
            return enter(state, ctx);
        }
        Message::PlanMail(mail) => focus(state, *mail),
        Message::MenuChoice(digit) => return choose(state, *digit, ctx),
        Message::ToggleTree => toggle_tree(state),
        _ => {}
    }
    nothing()
}

fn step(state: &mut State, delta: isize) {
    let Some(ask) = state.filing.as_mut() else {
        return;
    };
    let stops = ask.stops();
    let here = stops
        .iter()
        .position(|(row, bare)| *row == ask.cursor && (bare.is_none() || *bare == ask.bar))
        .unwrap_or(0);
    let next = here
        .saturating_add_signed(delta)
        .min(stops.len().saturating_sub(1));
    if let Some((row, bare)) = stops.get(next) {
        ask.cursor = *row;
        ask.bar = bare.or(ask.bar);
    }
}

/// The pointer on a mail of the plan: the bar goes there.
pub fn focus(state: &mut State, mail: DocumentId) {
    if let Some(ask) = state.filing.as_mut() {
        ask.focus(mail);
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
        FilingRow::Choose => {
            let alone = alone_at_the_bar(state, ask);
            super::target_pick::open(state, alone, ctx)
        }
        FilingRow::RuleFromMail => match ask
            .bar
            .and_then(|bar| ask.mails.iter().find(|mail| mail.id == bar))
            .or(ask.mails.first())
        {
            Some(mail) => ask_action(Action::RuleFromMail(mail.clone())),
            None => nothing(),
        },
        FilingRow::Leave => {
            // Other mails of the plan still wait for their answer; the one left alone
            // only closes the plan when nothing else is in it.
            if !ask.options.is_empty() {
                state.filing = Some(ask);
            }
            nothing()
        }
    }
}

/// The plan with only the mail at the bar: the folder that is picked is for this mail alone.
fn alone_at_the_bar(state: &State, mut ask: FilingAsk) -> FilingAsk {
    let Some(bar) = ask.bar else {
        return ask;
    };
    ask.mails.retain(|mail| mail.id == bar);
    if let Some(item) = state.items().iter().find(|item| item.id == bar) {
        ask.subject.clone_from(&item.subject);
    }
    ask
}

/// A digit key of the choice under the mail at the bar: 1 the folder, 2 the rule, 3 leave.
pub fn choose(state: &mut State, digit: usize, ctx: &Ctx) -> Outcome {
    let Some(ask) = state.filing.as_ref() else {
        return nothing();
    };
    if ask.mail_at_the_bar().is_none() || !(1..=3).contains(&digit) {
        return nothing();
    }
    let row = ask.options.len() + digit - 1;
    hover(state, row);
    enter(state, ctx)
}

pub fn toggle_tree(state: &mut State) {
    if let Some(ask) = state.filing.as_mut() {
        ask.tree_open = !ask.tree_open;
    }
}

fn ask_action(action: Action) -> Outcome {
    (Task::none(), vec![action])
}
