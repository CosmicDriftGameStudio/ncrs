//! The suggestions of the AI for the scheme of a target and for a rule: what
//! the dialogs show and which of it is ticked. Nothing here is saved before
//! the user takes it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ncrs_filing::sorting::{
    MailSuggestion, MailSuggestions, RuleForFile, SortError, Suggested, Suggestions,
};
use ncrs_index::TargetId;
use ncrs_intake::SortSource;

/// What the dialog was opened for.
#[derive(Debug, Clone, PartialEq)]
pub enum SuggestFor {
    /// A scheme (the target has no rules) or the missing rules of a target.
    Target(TargetId),
    /// The one rule a file without a rule needs.
    File { source: SortSource, path: PathBuf },
    /// The rules of the senders whose mail was filed before.
    Mail,
}

/// The three lists of the dialog of the mail rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MailTab {
    #[default]
    New,
    Taken,
    Dismissed,
}

impl MailTab {
    pub fn next(self) -> Self {
        match self {
            Self::New => Self::Taken,
            Self::Taken => Self::Dismissed,
            Self::Dismissed => Self::New,
        }
    }
}

/// What the background work found.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Target(Suggestions),
    File(Box<RuleForFile>),
    Mail(Box<MailSuggestions>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuggestPhase {
    Running,
    Failed(SortError),
    Done,
}

/// A proposal that is in the rule form: the dialog waits for how it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editing {
    pub at: usize,
    /// The rules of the target when the form opened; known once the list is
    /// loaded.
    pub rules_before: Option<usize>,
}

#[derive(Debug)]
pub struct Suggest {
    pub subject: SuggestFor,
    /// The pattern the user asked for, tried before any other.
    pub wish: Option<String>,
    pub phase: SuggestPhase,
    pub found: Option<Found>,
    /// One tick per proposed rule.
    pub ticks: Vec<bool>,
    pub cursor: usize,
    /// The n-th other proposal is asked for.
    pub again: usize,
    /// Answers of an older run or of a closed dialog are dropped.
    pub generation: u64,
    pub stop: Arc<AtomicBool>,
    /// The index is being opened; the work starts once it is.
    pub waits_for_index: bool,
    /// The ticked rules are being saved.
    pub saving: bool,
    pub problem: Option<String>,
    pub editing: Option<Editing>,
    /// The list of the mail dialog that is shown.
    pub mail_tab: MailTab,
    /// The question whether rules that delete mail are really taken is up.
    pub confirming_delete: bool,
    /// Account id and the name the user gave it, for the chip of a proposal.
    pub account_names: Vec<(String, String)>,
}

/// The answer to the question about rules that delete mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteAnswer {
    Cancel,
    OthersOnly,
    All,
}

/// What "Regeln übernehmen" does with the ticked mail rules.
#[derive(Debug, Clone, PartialEq)]
pub enum MailTake {
    Nothing,
    /// A ticked rule deletes mail: the dialog asks first.
    AskFirst,
    Save(Vec<MailSuggestion>),
}

impl Default for Suggest {
    fn default() -> Self {
        Self::new(SuggestFor::Target(TargetId::main()), 0)
    }
}

/// Taken from one counter, so the late answer of a dialog that was closed
/// never fits the generation of the next one.
static LAST_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Suggest {
    pub fn new(subject: SuggestFor, again: usize) -> Self {
        Self {
            subject,
            wish: None,
            phase: SuggestPhase::Running,
            found: None,
            ticks: Vec::new(),
            cursor: 0,
            again,
            generation: LAST_GENERATION.fetch_add(1, Ordering::Relaxed) + 1,
            stop: Arc::new(AtomicBool::new(false)),
            waits_for_index: false,
            saving: false,
            problem: None,
            editing: None,
            mail_tab: MailTab::New,
            confirming_delete: false,
            account_names: Vec::new(),
        }
    }

    /// The name of the account for its chip; the id when it is not known.
    pub fn account_name<'s>(&'s self, id: &'s str) -> &'s str {
        self.account_names
            .iter()
            .find(|(known, _)| known == id)
            .map_or(id, |(_, name)| name.as_str())
    }

    /// The ticked rules; those that delete mail are not given before the user
    /// confirmed them.
    pub fn mail_take(&mut self) -> MailTake {
        let ticked = self.mail_ticked();
        if ticked.is_empty() {
            return MailTake::Nothing;
        }
        if ticked.iter().any(MailSuggestion::deletes_mail) {
            self.confirming_delete = true;
            return MailTake::AskFirst;
        }
        MailTake::Save(ticked)
    }

    pub fn mail_take_after(&mut self, answer: DeleteAnswer) -> MailTake {
        if !self.confirming_delete {
            return MailTake::Nothing;
        }
        self.confirming_delete = false;
        let ticked = self.mail_ticked();
        match answer {
            DeleteAnswer::Cancel => MailTake::Nothing,
            DeleteAnswer::All => MailTake::Save(ticked),
            DeleteAnswer::OthersOnly => {
                let others: Vec<_> = ticked
                    .into_iter()
                    .filter(|rule| !rule.deletes_mail())
                    .collect();
                if others.is_empty() {
                    MailTake::Nothing
                } else {
                    MailTake::Save(others)
                }
            }
        }
    }

    /// The ticked rules that delete mail.
    pub fn deleting_ticked(&self) -> Vec<MailSuggestion> {
        self.mail_ticked()
            .into_iter()
            .filter(MailSuggestion::deletes_mail)
            .collect()
    }

    /// Ends the work in the background; its answer is dropped.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Starts over with another proposal: the old work ends, the new one has
    /// its own generation and stop flag.
    pub fn restart(&mut self) {
        self.stop();
        let again = self.again + 1;
        *self = Self {
            wish: self.wish.take(),
            mail_tab: self.mail_tab,
            account_names: std::mem::take(&mut self.account_names),
            ..Self::new(self.subject.clone(), again)
        };
    }

    pub fn loaded(&mut self, found: Found) {
        let count = match &found {
            Found::Target(suggestions) => suggestions.items.len(),
            Found::File(_) => 1,
            Found::Mail(mail) => mail.fresh.len(),
        };
        // Nothing is ticked beforehand: the user takes what she looked at.
        self.ticks = vec![false; count];
        self.cursor = 0;
        self.found = Some(found);
        self.phase = SuggestPhase::Done;
    }

    pub fn failed(&mut self, error: SortError) {
        self.phase = SuggestPhase::Failed(error);
    }

    pub fn items(&self) -> &[Suggested] {
        match &self.found {
            Some(Found::Target(suggestions)) => &suggestions.items,
            _ => &[],
        }
    }

    pub fn mail(&self) -> Option<&MailSuggestions> {
        match &self.found {
            Some(Found::Mail(found)) => Some(found),
            _ => None,
        }
    }

    pub fn mail_fresh(&self) -> &[MailSuggestion] {
        self.mail().map_or(&[], |found| &found.fresh)
    }

    /// The ticked rules of the mail dialog.
    pub fn mail_ticked(&self) -> Vec<MailSuggestion> {
        self.mail_fresh()
            .iter()
            .zip(&self.ticks)
            .filter(|(_, tick)| **tick)
            .map(|(item, _)| item.clone())
            .collect()
    }

    /// How many rows the list that is shown has.
    pub fn visible_len(&self) -> usize {
        match (&self.found, self.mail_tab) {
            (Some(Found::Mail(found)), MailTab::Taken) => found.taken.len(),
            (Some(Found::Mail(found)), MailTab::Dismissed) => found.dismissed.len(),
            _ => self.ticks.len(),
        }
    }

    /// The proposals for the rule dialog of a file: just its one rule.
    pub fn file_rule(&self) -> Option<&RuleForFile> {
        match &self.found {
            Some(Found::File(found)) => Some(found),
            _ => None,
        }
    }

    pub fn ticked(&self) -> Vec<Suggested> {
        self.items()
            .iter()
            .zip(&self.ticks)
            .filter(|(_, tick)| **tick)
            .map(|(item, _)| item.clone())
            .collect()
    }

    pub fn toggle(&mut self, at: usize) {
        if self.mail().is_some() && self.mail_tab != MailTab::New {
            return;
        }
        if self.mail_fresh().get(at).is_some_and(is_too_unsure) {
            return;
        }
        if let Some(tick) = self.ticks.get_mut(at) {
            *tick = !*tick;
            self.cursor = at;
        }
    }

    pub fn move_cursor(&mut self, delta: isize) {
        let last = self.visible_len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// The target the proposals are for; for a file it is known once the
    /// rule was found.
    pub fn target(&self) -> Option<TargetId> {
        match (&self.found, &self.subject) {
            (Some(Found::File(found)), _) => Some(found.target.clone()),
            (_, SuggestFor::Target(target)) => Some(target.clone()),
            (_, SuggestFor::Mail) => {
                let editing = self.editing.as_ref()?;
                Some(self.mail_fresh().get(editing.at)?.target.clone())
            }
            (_, SuggestFor::File { .. }) => None,
        }
    }

    /// Drops a proposal the user took into the rule form.
    pub fn remove(&mut self, at: usize) {
        if let Some(Found::Mail(found)) = self.found.as_mut() {
            if at < found.fresh.len() {
                found.fresh.remove(at);
                self.ticks.remove(at);
                self.move_cursor(0);
            }
            return;
        }
        if let Some(Found::Target(suggestions)) = self.found.as_mut() {
            if at < suggestions.items.len() {
                suggestions.items.remove(at);
                self.ticks.remove(at);
                self.move_cursor(0);
            }
        }
    }

    /// Whether the target had rules before: then the dialog asks for the
    /// ones that are missing instead of a whole scheme.
    pub fn has_rules(&self) -> bool {
        matches!(&self.found, Some(Found::Target(found)) if found.rules_existing > 0)
    }

    pub fn ticked_count(&self) -> usize {
        self.ticks.iter().filter(|tick| **tick).count()
    }
}

/// How far the mails of a sender back the proposed rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    Sure,
    Check,
    TooUnsure,
}

/// The mails of the sender back the rule too little to take it as it is: it is listed, but only
/// "Ändern" and "Verwerfen" work on it.
pub fn is_too_unsure(suggestion: &MailSuggestion) -> bool {
    Evidence::of(suggestion.matching, suggestion.total) == Evidence::TooUnsure
}

impl Evidence {
    /// At least nine of ten mails lie the way the rule says: sure; seven of
    /// ten: check it; less: too unsure to take as it is.
    pub fn of(matching: u32, total: u32) -> Self {
        if total == 0 || matching * 10 < total * 7 {
            Self::TooUnsure
        } else if matching * 10 < total * 9 {
            Self::Check
        } else {
            Self::Sure
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SuggestMessage {
    Loaded {
        generation: u64,
        result: Result<Box<Found>, SortError>,
    },
    Toggle(usize),
    /// A click on a row of the mail dialog: the cursor goes there.
    Select(usize),
    CursorUp,
    CursorDown,
    /// Space: ticks or unticks the proposal under the cursor.
    ToggleCursor,
    /// "Ändern": the proposal goes into the rule form, unsaved.
    Edit(usize),
    /// "Verwerfen": the user turns the proposal down for good.
    Reject(usize),
    Rejected {
        generation: u64,
        result: Result<(), String>,
    },
    /// "Anders vorschlagen".
    Again,
    /// "n Regeln übernehmen" and "Regel anlegen", also Enter.
    Adopt,
    /// A button of the question about rules that delete mail.
    DeleteAnswer(DeleteAnswer),
    Adopted {
        generation: u64,
        result: Result<(), String>,
    },
    /// Esc and "liegen lassen".
    Close,
    /// "Hermes: Regeln vorschlagen" for the mail.
    OpenMail,
    /// Tab: the next list of the mail dialog.
    NextTab,
    ShowTab(MailTab),
    /// "Wieder vorschlagen" on the n-th turned down sender.
    Restore(usize),
    /// "Nie mehr vorschlagen" on the n-th turned down sender.
    Never(usize),
    /// A turned down sender was restored or hidden for good.
    MailDecided {
        generation: u64,
        result: Result<(), String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggested(name: &str) -> Suggested {
        Suggested {
            name: name.to_owned(),
            spec: ncrs_index::RuleSpec {
                name: None,
                conditions: ncrs_index::RuleConditions::all_of(Vec::new()),
                extract_number: None,
                extract_date: None,
                extract_amount: None,
                kind: None,
                tags: std::collections::BTreeSet::new(),
                filing_pattern: String::new(),
                confirmed: false,
                enabled: true,
            },
            example: None,
            files: 3,
            group_documents: 3,
            elsewhere: 0,
        }
    }

    fn done(names: &[&str]) -> Suggest {
        let mut state = Suggest::new(SuggestFor::Target(TargetId::main()), 0);
        state.loaded(Found::Target(Suggestions {
            files_read: 9,
            sources_read: 1,
            rules_existing: 0,
            fit_suggested: 9,
            fit_none: 0,
            items: names.iter().map(|name| suggested(name)).collect(),
            model: ncrs_filing::sorting::ModelNote::NotAvailable,
        }));
        state
    }

    #[test]
    fn nothing_is_ticked_at_first_and_only_a_ticked_one_is_taken() {
        let mut state = done(&["a", "b", "c"]);
        assert_eq!(state.ticked_count(), 0);
        assert!(state.ticked().is_empty());

        state.toggle(1);

        let taken: Vec<_> = state.ticked().into_iter().map(|item| item.name).collect();
        assert_eq!(taken, ["b"]);
        assert_eq!(state.ticked_count(), 1);
    }

    #[test]
    fn the_evidence_reads_sure_check_or_too_unsure() {
        assert_eq!(Evidence::of(48, 50), Evidence::Sure);
        assert_eq!(Evidence::of(8, 10), Evidence::Check);
        assert_eq!(Evidence::of(5, 10), Evidence::TooUnsure);
        assert_eq!(Evidence::of(0, 0), Evidence::TooUnsure);
    }

    #[test]
    fn the_cursor_stays_inside_the_list_and_a_removed_row_keeps_it_valid() {
        let mut state = done(&["a", "b"]);
        state.move_cursor(5);
        assert_eq!(state.cursor, 1);
        state.move_cursor(-5);
        assert_eq!(state.cursor, 0);
        state.move_cursor(1);
        state.remove(1);
        assert_eq!(
            (state.cursor, state.items().len(), state.ticks.len()),
            (0, 1, 1)
        );
    }

    #[test]
    fn asking_again_gets_a_new_generation_and_ends_the_old_work() {
        let mut state = done(&["a"]);
        state.account_names = vec![("k1".to_owned(), "Privat".to_owned())];
        let (generation, stop) = (state.generation, Arc::clone(&state.stop));

        state.restart();

        assert_ne!(state.generation, generation);
        assert!(stop.load(Ordering::Relaxed));
        assert_eq!((state.again, &state.phase), (1, &SuggestPhase::Running));
        assert_eq!(state.account_name("k1"), "Privat");
    }
}

#[cfg(test)]
mod mail_tests {
    use super::*;

    #[test]
    fn tabs_walk_round_and_only_the_new_list_is_ticked() {
        assert_eq!(MailTab::New.next().next().next(), MailTab::New);
        let mut state = Suggest::new(SuggestFor::Mail, 0);
        state.loaded(Found::Mail(Box::new(MailSuggestions {
            fresh: Vec::new(),
            taken: Vec::new(),
            dismissed: Vec::new(),
            accounts: 0,
            mails_read: 0,
            learned_since: None,
            rules_existing: 0,
            model: ncrs_filing::sorting::ModelNote::Used,
        })));
        state.ticks = vec![true];
        state.mail_tab = MailTab::Dismissed;
        state.toggle(0);
        assert_eq!(state.ticks, [true]);
    }

    fn mail_rule(name: &str, move_to: &str) -> MailSuggestion {
        MailSuggestion {
            key: ncrs_index::MailSuggestionKey {
                account: "privat".to_owned(),
                sender: format!("{name}@example.org"),
            },
            sender_name: name.to_owned(),
            name: name.to_owned(),
            target: TargetId::main(),
            spec: ncrs_index::RuleSpec {
                name: None,
                conditions: ncrs_index::RuleConditions::all_of(Vec::new()),
                extract_number: None,
                extract_date: None,
                extract_amount: None,
                kind: None,
                tags: std::collections::BTreeSet::new(),
                filing_pattern: String::new(),
                confirmed: false,
                enabled: true,
            },
            move_to_folder: Some(move_to.to_owned()),
            example: None,
            filed_in: Vec::new(),
            matching: 10,
            total: 10,
            examples: Vec::new(),
            misfits: Vec::new(),
        }
    }

    fn with_ticked(rules: Vec<MailSuggestion>) -> Suggest {
        let mut state = Suggest::new(SuggestFor::Mail, 0);
        state.loaded(Found::Mail(Box::new(MailSuggestions {
            fresh: rules,
            taken: Vec::new(),
            dismissed: Vec::new(),
            accounts: 1,
            mails_read: 0,
            learned_since: None,
            rules_existing: 0,
            model: ncrs_filing::sorting::ModelNote::Used,
        })));
        state.ticks = vec![true; state.mail_fresh().len()];
        state
    }

    #[test]
    fn a_rule_too_unsure_to_take_cannot_be_ticked() {
        let unsure = MailSuggestion {
            matching: 5,
            total: 8,
            ..mail_rule("albers", "Arzt")
        };
        let mut state = Suggest::new(SuggestFor::Mail, 0);
        state.loaded(Found::Mail(Box::new(MailSuggestions {
            fresh: vec![unsure, mail_rule("amazon", "Belege")],
            taken: Vec::new(),
            dismissed: Vec::new(),
            accounts: 1,
            mails_read: 0,
            learned_since: None,
            rules_existing: 0,
            model: ncrs_filing::sorting::ModelNote::Used,
        })));

        state.toggle(0);
        state.toggle(1);

        assert_eq!(state.ticks, [false, true]);
    }

    #[test]
    fn a_rule_that_deletes_mail_is_not_taken_before_it_is_confirmed() {
        let mut state = with_ticked(vec![
            mail_rule("amazon", "Belege"),
            mail_rule("heise", "Papierkorb"),
        ]);

        assert_eq!(state.mail_take(), MailTake::AskFirst);
        assert!(state.confirming_delete);
        assert_eq!(
            state.mail_take_after(DeleteAnswer::Cancel),
            MailTake::Nothing
        );
        assert!(!state.confirming_delete);
        assert_eq!(state.mail_take_after(DeleteAnswer::All), MailTake::Nothing);
    }

    #[test]
    fn the_answer_decides_whether_the_deleting_rule_is_taken_with_the_others() {
        let mut state = with_ticked(vec![
            mail_rule("amazon", "Belege"),
            mail_rule("heise", "Papierkorb"),
        ]);

        state.mail_take();
        let MailTake::Save(others) = state.mail_take_after(DeleteAnswer::OthersOnly) else {
            panic!("the other rule is taken");
        };
        assert_eq!(others.len(), 1);
        assert!(!others[0].deletes_mail());

        state.mail_take();
        let MailTake::Save(all) = state.mail_take_after(DeleteAnswer::All) else {
            panic!("all rules are taken");
        };
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn rules_that_do_not_delete_are_taken_without_a_question() {
        let mut state = with_ticked(vec![mail_rule("amazon", "Belege")]);

        assert!(matches!(state.mail_take(), MailTake::Save(rules) if rules.len() == 1));
        assert!(!state.confirming_delete);
        state.ticks = vec![false];
        assert_eq!(state.mail_take(), MailTake::Nothing);
    }

    #[test]
    fn a_chip_shows_the_name_of_the_account_or_its_id() {
        let mut state = Suggest::new(SuggestFor::Mail, 0);
        state.account_names = vec![("privat".to_owned(), "Privat".to_owned())];

        assert_eq!(state.account_name("privat"), "Privat");
        assert_eq!(state.account_name("other"), "other");
    }
}
