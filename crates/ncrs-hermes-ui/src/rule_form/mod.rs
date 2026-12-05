//! The form of a rule: a new one, or an existing one being changed. Nothing is
//! stored before Save. No widgets, the view is `ui::rules`.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ncrs_index::{
    tag_name, Condition, ConditionKind, Kinds, Rule, RuleConditions, RuleId, RuleMail, RuleOrigin,
    RuleSpec, RuleStage, TargetId, UNCHANGED_OKS_FOR_AUTOMATIC,
};

use crate::condition_editor::{ConditionEditor, ConditionProblem, NEW_CONDITION_KINDS};
use crate::ctx::MailFolderChoice;
use crate::message::RuleFormMessage;
pub use ncrs_filing::rules_work::RuleSave;
use ncrs_filing::rules_work::{RuleTry, SortTry};
use ncrs_filing::sorting::MailTry;
use ncrs_intake::unknown_placeholder;

pub mod subfolder;

/// A pattern block chip adds `{name}` to the end of the pattern.
pub fn chip_text(name: &str) -> String {
    format!("{{{name}}}")
}

/// How long the form rests after an edit before the try runs.
pub const TRY_DEBOUNCE: Duration = Duration::from_millis(300);

/// Taken from one counter for all forms, so that the late answer of a form
/// that was closed never fits the generation of the next one.
static LAST_TRY_GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq)]
pub enum TryStatus {
    Idle,
    Waiting,
    Running,
    Ready(SortTry),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TryState {
    pub generation: u64,
    pub status: TryStatus,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RuleFormTarget {
    New,
    /// Made from a document the user filed by hand.
    FromDocument,
    Edit(Rule),
    /// A suggestion the user looks over before it becomes a rule.
    FromSuggestion(Rule),
}

/// What a form made from a document starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulePrefill {
    pub sender: String,
    pub kind: String,
    pub tags: BTreeSet<String>,
    pub pattern: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuleForm {
    pub target: RuleFormTarget,
    pub name: String,
    pub conditions: ConditionEditor,
    /// The kind the rule sets; the form does not show it, so a stored one
    /// stays.
    pub kept_kind: Option<String>,
    /// The tags the rule sets.
    pub tags: BTreeSet<String>,
    pub tag_input: String,
    /// The field for a tag of its own is shown.
    pub tag_input_open: bool,
    /// The pattern as typed: folders and the file name, blocks in braces.
    pub pattern: String,
    /// The folder below the target as typed; the filing pattern follows it.
    pub subfolder: String,
    /// The target the rule belongs to.
    pub destination: TargetId,
    pub saving: bool,
    /// What the form described when it was opened; set by `started`.
    pub initial: Option<RuleSpec>,
    /// The target the form was opened with; set by `started`.
    pub initial_destination: Option<TargetId>,
    /// The index refused the rule; the technical detail stays English.
    pub failure: Option<String>,
    /// The folder the mail is moved to after it was filed; empty leaves it.
    pub mail_move_to: String,
    /// The mail is moved after filing; the folder text is kept while this is off.
    pub mail_move_on: bool,
    pub stage: RuleStage,
    /// OKs in a row that left the plan of the rule as it was.
    pub unchanged_oks: u32,
    /// "Trotzdem automatisch" is asked: automatic with too few OKs behind it.
    pub confirming_automatic: bool,
    /// The mail part the form was opened with; set by `with_mail`.
    pub initial_mail: (String, RuleStage),
    /// The documents the rule as it stands in the form would match.
    pub live_try: TryState,
    /// Set when the form confirms a rule proposed from mail.
    pub mail_proposal: Option<MailProposal>,
    /// The dry run over the mails of `mail_proposal`; `None` while it is not answered.
    pub mail_try: Option<Result<MailTry, String>>,
    /// The block whose chip the pointer is over, or that was added last.
    pub focused_block: Option<&'static str>,
    /// "Für Mails" is unfolded.
    pub mail_open: bool,
    /// The folders of the mail account of the rule; empty when none is known, then the folder is typed.
    pub mail_folders: Vec<MailFolderChoice>,
    /// The red place the last refused save pointed to.
    pub last_red_spot: Option<RedSpot>,
}

/// The first place of the form that is marked red.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedSpot {
    /// The value field of the condition row.
    Condition(usize),
    Pattern,
}

/// Conditions that are about a mail and not about a document.
fn asks_about_mail(kind: ConditionKind) -> bool {
    matches!(
        kind,
        ConditionKind::MailFrom
            | ConditionKind::Subject
            | ConditionKind::AttachmentName
            | ConditionKind::Account
            | ConditionKind::MailFolder
    )
}

/// The mail rule a form was opened for: who it is for and the rule as it was proposed, to count
/// what the user's changes make of it.
#[derive(Debug, Clone, PartialEq)]
pub struct MailProposal {
    pub account: String,
    pub account_label: String,
    pub sender_name: String,
    /// The proposal with the conditions of the sender and the account only.
    pub before: RuleSpec,
}

/// The changes of the mail part: `None` leaves a part as it is. A rule never
/// deletes mail, so this is all the form can ask for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailWrite {
    /// `Some(None)` leaves the mail where it is from now on.
    pub move_to: Option<Option<String>>,
    pub stage: Option<RuleStage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleFormProblems {
    /// One entry per condition row.
    pub conditions: Vec<Option<ConditionProblem>>,
    /// A rule without a condition would match every document.
    pub no_condition: bool,
    /// The pattern is empty.
    pub no_target: bool,
    /// The first `{block}` the pattern does not know.
    pub unknown_placeholder: Option<String>,
}

/// What a trial run needs: the rule as the form has it, tried within the
/// target it is set to.
#[derive(Debug, Clone, PartialEq)]
pub struct FormTry {
    pub target: TargetId,
    pub rule: RuleTry,
}

impl Default for RuleForm {
    fn default() -> Self {
        Self::new()
    }
}

impl RuleForm {
    /// A new rule of the main target, with no pattern yet.
    pub fn new() -> Self {
        Self::new_in(TargetId::main())
    }

    pub fn new_in(destination: TargetId) -> Self {
        Self::of(
            RuleFormTarget::New,
            RuleConditions::all_of(vec![Condition::new(ConditionKind::Word, "")]),
            "",
            destination,
        )
        .started()
    }

    pub fn edit(rule: &Rule) -> Self {
        Self::of_rule(rule, RuleFormTarget::Edit(rule.clone()))
    }

    pub fn from_suggestion(rule: &Rule) -> Self {
        Self::of_rule(rule, RuleFormTarget::FromSuggestion(rule.clone()))
    }

    /// With the text of the document the conditions are words the document
    /// really has, the sender and the kind as it is written there; without
    /// it they are the tags the kind and the sender give. The pattern is the
    /// one given, or empty.
    pub fn from_document(prefill: RulePrefill, kinds: &Kinds, text: Option<&str>) -> Self {
        let found: Vec<Condition> = match text {
            Some(document_text) => {
                let lowered = document_text.to_lowercase();
                [prefill.sender.trim(), prefill.kind.trim()]
                    .into_iter()
                    .filter(|word| !word.is_empty() && lowered.contains(&word.to_lowercase()))
                    .map(|word| Condition::new(ConditionKind::Word, word))
                    .collect()
            }
            None => [
                kinds.kind_tag_word(&tag_name(&prefill.kind)),
                tag_name(&prefill.sender),
            ]
            .into_iter()
            .filter(|tag| !tag.is_empty())
            .map(|tag| Condition::new(ConditionKind::Tag, tag))
            .collect(),
        };
        let conditions = if found.is_empty() {
            vec![Condition::new(ConditionKind::Word, "")]
        } else {
            found
        };
        let mut form = Self::of(
            RuleFormTarget::FromDocument,
            RuleConditions::all_of(conditions),
            prefill.pattern.trim(),
            TargetId::main(),
        );
        form.name = prefill.sender.trim().to_owned();
        form.kept_kind =
            Some(kinds.catalog.stored_kind(&prefill.kind)).filter(|kind| !kind.is_empty());
        form.tags = prefill.tags;
        form.started()
    }

    /// The target the rule starts in; what the form describes is not changed.
    pub fn in_target(mut self, destination: TargetId) -> Self {
        self.destination = destination;
        self.started()
    }

    fn of(
        target: RuleFormTarget,
        conditions: RuleConditions,
        pattern: &str,
        destination: TargetId,
    ) -> Self {
        let mail_open = conditions
            .list
            .iter()
            .any(|condition| asks_about_mail(condition.kind));
        Self {
            target,
            name: String::new(),
            conditions: ConditionEditor::new(conditions, &NEW_CONDITION_KINDS, true),
            focused_block: None,
            mail_folders: Vec::new(),
            last_red_spot: None,
            mail_open,
            kept_kind: None,
            tags: BTreeSet::new(),
            tag_input: String::new(),
            tag_input_open: false,
            pattern: pattern.to_owned(),
            subfolder: String::new(),
            destination,
            saving: false,
            initial: None,
            initial_destination: None,
            failure: None,
            mail_move_to: String::new(),
            mail_move_on: false,
            stage: RuleStage::WithOk,
            unchanged_oks: 0,
            confirming_automatic: false,
            initial_mail: (String::new(), RuleStage::WithOk),
            live_try: TryState {
                generation: 0,
                status: TryStatus::Idle,
            },
            mail_proposal: None,
            mail_try: None,
        }
    }

    fn of_rule(rule: &Rule, target: RuleFormTarget) -> Self {
        let spec = &rule.spec;
        let mut form = Self::of(
            target,
            spec.conditions.clone(),
            &spec.filing_pattern,
            rule.target.clone(),
        );
        let (subfolder, pattern) = subfolder::split(&spec.filing_pattern);
        form.subfolder = subfolder;
        form.pattern = pattern;
        form.name = spec.name.clone().unwrap_or_default();
        form.kept_kind = spec.kind.clone();
        form.tags = spec.tags.clone();
        form.started()
    }

    /// The mail part of the rule the form opened for.
    pub fn with_mail(mut self, mail: &RuleMail) -> Self {
        self.mail_move_to = mail.move_to_folder.clone().unwrap_or_default();
        self.mail_move_on = !self.mail_move_to.is_empty();
        self.mail_open |= self.mail_move_on;
        self.stage = mail.stage;
        self.unchanged_oks = mail.unchanged_oks;
        self.initial_mail = (self.mail_move_to.clone(), self.stage);
        self
    }

    /// What of the mail part changed since the form opened; written after the
    /// rule is.
    pub fn mail_write(&self) -> MailWrite {
        let (first_folder, first_stage) = &self.initial_mail;
        let folder = if self.mail_move_on {
            self.mail_move_to.trim()
        } else {
            ""
        };
        MailWrite {
            move_to: (folder != first_folder.trim())
                .then(|| Some(folder.to_owned()).filter(|name| !name.is_empty())),
            stage: (self.stage != *first_stage).then_some(self.stage),
        }
    }

    fn mail_is_edited(&self) -> bool {
        self.mail_write() != MailWrite::default()
    }

    /// Remembers what the form describes now, to tell later whether it was edited.
    fn started(mut self) -> Self {
        self.initial = Some(self.form_spec());
        self.initial_destination = Some(self.destination.clone());
        self
    }

    /// Applies the messages that change a field; the others are the page's.
    pub fn update(&mut self, message: RuleFormMessage) {
        match message {
            RuleFormMessage::Name(name) => self.name = name,
            RuleFormMessage::Condition(edit) => self.conditions.apply(edit),
            RuleFormMessage::Pattern(text) => self.pattern = text,
            RuleFormMessage::Subfolder(text) => self.subfolder = text,
            RuleFormMessage::PatternChip(name) => {
                self.pattern.push_str(&chip_text(name));
                self.focused_block = Some(name);
            }
            RuleFormMessage::FocusBlock(block) => {
                self.focused_block = block;
                return;
            }
            RuleFormMessage::ToggleMailSection => {
                self.mail_open = !self.mail_open;
                return;
            }
            RuleFormMessage::FixUnknownBlock(name) => {
                if let Some(unknown) = unknown_placeholder(&self.pattern) {
                    self.pattern = self
                        .pattern
                        .replacen(&chip_text(&unknown), &chip_text(name), 1);
                }
            }
            RuleFormMessage::Destination(target) => self.destination = target,
            RuleFormMessage::TagInput(typed) => self.tag_input = typed,
            RuleFormMessage::OpenTagInput => self.tag_input_open = true,
            RuleFormMessage::MailMoveTo(folder) => {
                self.mail_move_on |= !folder.trim().is_empty();
                self.mail_move_to = folder;
            }
            RuleFormMessage::MailMoveOn(on) => self.mail_move_on = on,
            RuleFormMessage::SetStage(stage) => {
                if self.stage != RuleStage::Automatic
                    && stage == RuleStage::Automatic
                    && self.unchanged_oks < UNCHANGED_OKS_FOR_AUTOMATIC
                {
                    self.confirming_automatic = true;
                    return;
                }
                self.stage = stage;
            }
            RuleFormMessage::ConfirmAutomatic => {
                self.confirming_automatic = false;
                self.stage = RuleStage::Automatic;
            }
            RuleFormMessage::CancelAutomatic => {
                self.confirming_automatic = false;
                return;
            }
            RuleFormMessage::AddTag => {
                self.tag_input_open = false;
                let tag = tag_name(&self.tag_input);
                self.tag_input.clear();
                if !tag.is_empty() {
                    self.tags.insert(tag);
                }
            }
            RuleFormMessage::RemoveTag(tag) => {
                self.tags.remove(&tag);
            }
            RuleFormMessage::Save
            | RuleFormMessage::Cancel
            | RuleFormMessage::ChooseSubfolder
            | RuleFormMessage::SubfolderPicked(_)
            | RuleFormMessage::Saved { .. } => {
                return;
            }
        }
        self.failure = None;
    }

    /// An edit makes the answer to come stale: waits for the form to rest.
    /// The generation to hand to `try_request` once it did.
    pub fn restart_try(&mut self) -> u64 {
        let generation = LAST_TRY_GENERATION
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        self.live_try = TryState {
            generation,
            status: TryStatus::Waiting,
        };
        self.mail_try = None;
        generation
    }

    /// The rest is over: the try to run, unless the form was edited since or
    /// its conditions cannot be tried. Never marks a save attempt.
    pub fn try_request(&mut self, generation: u64) -> Option<FormTry> {
        if generation != self.live_try.generation {
            return None;
        }
        if !self.is_valid() {
            self.live_try.status = TryStatus::Idle;
            return None;
        }
        self.live_try.status = TryStatus::Running;
        Some(FormTry {
            target: self.destination.clone(),
            rule: RuleTry {
                replaces: self.replaced_rule(),
                spec: self.form_spec(),
            },
        })
    }

    /// The answer of the try; one of an older generation is dropped.
    pub fn try_answered(&mut self, generation: u64, result: Result<SortTry, String>) {
        if generation != self.live_try.generation {
            return;
        }
        self.live_try.status = match result {
            Ok(found) => TryStatus::Ready(found),
            Err(detail) => TryStatus::Failed(detail),
        };
    }

    /// The answer of the dry run over the mails; one of an older generation is dropped.
    pub fn mail_try_answered(&mut self, generation: u64, result: Result<MailTry, String>) {
        if generation != self.live_try.generation {
            return;
        }
        self.live_try.status = TryStatus::Idle;
        self.mail_try = Some(result);
    }

    fn replaced_rule(&self) -> Option<RuleId> {
        match &self.target {
            RuleFormTarget::Edit(rule) | RuleFormTarget::FromSuggestion(rule) => Some(rule.id),
            RuleFormTarget::New | RuleFormTarget::FromDocument => None,
        }
    }

    /// What the form describes; an existing rule keeps what the form does not
    /// show.
    fn form_spec(&self) -> RuleSpec {
        let kept = match &self.target {
            RuleFormTarget::Edit(rule) | RuleFormTarget::FromSuggestion(rule) => Some(&rule.spec),
            RuleFormTarget::New | RuleFormTarget::FromDocument => None,
        };
        RuleSpec {
            name: Some(self.name.trim().to_owned()).filter(|name| !name.is_empty()),
            conditions: self.conditions.conditions(),
            extract_number: kept.and_then(|spec| spec.extract_number.clone()),
            extract_date: kept.and_then(|spec| spec.extract_date.clone()),
            extract_amount: kept.and_then(|spec| spec.extract_amount.clone()),
            kind: self.kept_kind.clone(),
            tags: self.tags.clone(),
            filing_pattern: self.full_pattern(),
            confirmed: kept.is_none_or(|spec| spec.confirmed),
            enabled: kept.is_none_or(|spec| spec.enabled),
        }
    }

    /// The pattern as stored: the subfolder, then the pattern.
    pub fn full_pattern(&self) -> String {
        subfolder::join(&self.subfolder, self.pattern.trim())
    }

    /// The subfolder as it is stored, without what a path cannot hold.
    pub fn subfolder_cleaned(&self) -> String {
        subfolder::clean(&self.subfolder)
    }

    /// Takes the folder the chooser gave; `false` when it lies outside the target.
    pub fn subfolder_picked(&mut self, root: &std::path::Path, picked: &std::path::Path) -> bool {
        let Some(relative) = subfolder::below(root, picked) else {
            return false;
        };
        self.subfolder = relative;
        self.failure = None;
        true
    }

    fn save_was_tried(&self) -> bool {
        self.conditions.show_empty_problems
    }

    pub fn problems(&self) -> RuleFormProblems {
        RuleFormProblems {
            conditions: self.conditions.problems(),
            no_condition: self.save_was_tried() && self.conditions.rows.is_empty(),
            no_target: self.save_was_tried() && self.pattern.trim().is_empty(),
            unknown_placeholder: unknown_placeholder(&self.pattern),
        }
    }

    /// How many places of the form are marked red at the moment.
    pub fn error_count(&self) -> usize {
        let problems = self.problems();
        problems.conditions.iter().flatten().count()
            + usize::from(problems.no_condition)
            + usize::from(problems.no_target)
            + usize::from(problems.unknown_placeholder.is_some())
    }

    /// Keeps the folders of the mail account this rule is about, if any.
    pub fn offer_mail_folders(&mut self, all: &[MailFolderChoice]) {
        let account = self
            .mail_proposal
            .as_ref()
            .map(|proposal| proposal.account.as_str())
            .or_else(|| {
                self.conditions
                    .rows
                    .iter()
                    .find(|condition| condition.kind == ConditionKind::Account)
                    .map(|condition| condition.value.trim())
            });
        self.mail_folders = all
            .iter()
            .filter(|choice| Some(choice.account.as_str()) == account)
            .cloned()
            .collect();
    }

    /// Some condition asks about the mail and not about the document.
    pub fn asks_about_mail(&self) -> bool {
        self.conditions
            .rows
            .iter()
            .any(|condition| asks_about_mail(condition.kind))
    }

    /// Every place of the form that is marked red, from the top.
    pub fn red_spots(&self) -> Vec<RedSpot> {
        let problems = self.problems();
        let mut spots: Vec<RedSpot> = problems
            .conditions
            .iter()
            .enumerate()
            .filter(|(_, problem)| problem.is_some())
            .map(|(row, _)| RedSpot::Condition(row))
            .collect();
        if problems.no_target || problems.unknown_placeholder.is_some() {
            spots.push(RedSpot::Pattern);
        }
        spots
    }

    /// Where a refused save points to: the first red place.
    pub fn first_red_spot(&self) -> Option<RedSpot> {
        self.red_spots().first().copied()
    }

    /// The red place after the one the last refused save pointed to; the first after the last.
    pub fn next_red_spot(&mut self) -> Option<RedSpot> {
        let spots = self.red_spots();
        let after = self
            .last_red_spot
            .and_then(|last| spots.iter().position(|spot| *spot == last));
        let next = spots
            .get(after.map_or(0, |at| at + 1))
            .or_else(|| spots.first())
            .copied();
        self.last_red_spot = next;
        next
    }

    /// Whether the form differs from the rule it shows. A form for a rule that
    /// does not exist yet always does.
    pub fn is_changed(&self) -> bool {
        match &self.target {
            RuleFormTarget::Edit(rule) => self.form_spec() != rule.spec || self.mail_is_edited(),
            RuleFormTarget::New
            | RuleFormTarget::FromDocument
            | RuleFormTarget::FromSuggestion(_) => true,
        }
    }

    /// Whether the form describes something else than when it was opened,
    /// also for a rule that does not exist yet.
    pub fn is_edited(&self) -> bool {
        self.initial
            .as_ref()
            .is_some_and(|initial| self.form_spec() != *initial)
            || self
                .initial_destination
                .as_ref()
                .is_some_and(|first| *first != self.destination)
            || self.mail_is_edited()
    }

    pub fn is_valid(&self) -> bool {
        unknown_placeholder(&self.pattern).is_none()
            && ncrs_intake::rule_problem(&self.form_spec()).is_none()
    }

    /// The write to make, once; the answer comes to the page's `saved`.
    pub fn save_request(&mut self) -> Option<RuleSave> {
        self.conditions.mark_save_attempt();
        if self.saving || !self.is_valid() {
            return None;
        }
        self.saving = true;
        self.failure = None;
        let spec = self.form_spec();
        let destination = self.destination.clone();
        Some(match &self.target {
            RuleFormTarget::New => RuleSave::Create {
                spec,
                origin: RuleOrigin::Hand,
                target: destination,
            },
            RuleFormTarget::FromDocument => RuleSave::Create {
                spec,
                origin: RuleOrigin::Filing,
                target: destination,
            },
            RuleFormTarget::Edit(rule) => {
                let moved = (rule.target != destination).then_some(destination);
                RuleSave::Update(rule.id, spec, moved)
            }
            RuleFormTarget::FromSuggestion(rule) => {
                let moved = (rule.target != destination).then_some(destination);
                RuleSave::ConfirmSuggestion(rule.id, spec, moved)
            }
        })
    }

    /// The write failed: the form stays open with the reason.
    pub fn save_failed(&mut self, detail: String) {
        self.saving = false;
        self.failure = Some(detail);
    }
}

#[cfg(test)]
mod tests;
