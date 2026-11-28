//! The suggestions of the AI for the scheme of a target and for a rule: what
//! the dialogs show and which of it is ticked. Nothing here is saved before
//! the user takes it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ncrs_filing::sorting::{
    MailSuggestion, MailSuggestions, RuleForFile, SuggestError, Suggested, Suggestions,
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
    Failed(SuggestError),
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
        }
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

    pub fn failed(&mut self, error: SuggestError) {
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
        result: Result<Box<Found>, SuggestError>,
    },
    Toggle(usize),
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
        let (generation, stop) = (state.generation, Arc::clone(&state.stop));

        state.restart();

        assert_ne!(state.generation, generation);
        assert!(stop.load(Ordering::Relaxed));
        assert_eq!((state.again, &state.phase), (1, &SuggestPhase::Running));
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
}
