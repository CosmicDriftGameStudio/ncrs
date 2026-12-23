//! A list of conditions being edited: the state, and its rows in the rule form and the mail
//! rule dialog. A row is the kind, has / has not, the value and a cross; the host lays the rows
//! out in its own row type.

use iced::widget::row;
use iced::{alignment, Element, Length};
use ncrs_i18n::Msg;
use ncrs_index::{Combinator, Condition, ConditionKind, RuleConditions};
use ncrs_intake::{condition_problem, regex_fault, RegexCause};
use ncrs_ui_kit::hermes_kit as page_kit;
use ncrs_ui_kit::kit::{self, condition_kind_name, ErrorBlock, ErrorMark, Tone};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::ui::Ui;

use crate::message::{Message, RuleFormMessage, RulesMessage};

pub use ncrs_intake::ConditionProblem;

pub const MAX_CONDITION_ROWS: usize = 12;

/// The kinds a new row offers. A stored kind the list does not hold (sender, recipient, text
/// part, regular expression) stays in the dropdown of its row.
pub const NEW_CONDITION_KINDS: [ConditionKind; 11] = [
    ConditionKind::Tag,
    ConditionKind::Word,
    ConditionKind::SenderAddress,
    ConditionKind::Iban,
    ConditionKind::TaxId,
    ConditionKind::Folder,
    ConditionKind::Subject,
    ConditionKind::MailFrom,
    ConditionKind::AttachmentName,
    ConditionKind::Account,
    ConditionKind::MailFolder,
];

/// The room of the kind dropdown in a row, in pixels.
const KIND_WIDTH: f32 = 200.0;

/// The room of the has / has not dropdown in a row, in pixels.
const NEGATION_WIDTH: f32 = 104.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionEditor {
    pub combinator: Combinator,
    /// Edited in place: kind, value and negation.
    pub rows: Vec<Condition>,
    /// Set by the first save attempt: a blank value is no problem before.
    pub show_empty_problems: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionEdit {
    Kind(usize, ConditionKind),
    Value(usize, String),
    Negated(usize, bool),
    Remove(usize),
    Add,
    Combinator(Combinator),
}

impl From<ConditionEdit> for Message {
    fn from(edit: ConditionEdit) -> Self {
        Self::Rules(RulesMessage::Form(RuleFormMessage::Condition(edit)))
    }
}

impl ConditionEditor {
    pub fn new(conditions: RuleConditions) -> Self {
        Self {
            combinator: conditions.combinator,
            rows: conditions.list,
            show_empty_problems: false,
        }
    }

    /// Out-of-range positions are ignored, and so is an `Add` at the cap.
    pub fn apply(&mut self, edit: ConditionEdit) {
        match edit {
            ConditionEdit::Kind(at, kind) => self.change(at, |row| row.kind = kind),
            ConditionEdit::Value(at, value) => self.change(at, |row| row.value = value),
            ConditionEdit::Negated(at, negated) => self.change(at, |row| row.negated = negated),
            ConditionEdit::Remove(at) if at < self.rows.len() => drop(self.rows.remove(at)),
            ConditionEdit::Add if self.can_add() => {
                let [kind, ..] = NEW_CONDITION_KINDS;
                self.rows.push(Condition::new(kind, ""));
            }
            ConditionEdit::Remove(_) | ConditionEdit::Add => {}
            ConditionEdit::Combinator(combinator) => self.combinator = combinator,
        }
    }

    fn change(&mut self, at: usize, change: impl FnOnce(&mut Condition)) {
        if let Some(row) = self.rows.get_mut(at) {
            change(row);
        }
    }

    pub fn can_add(&self) -> bool {
        self.rows.len() < MAX_CONDITION_ROWS
    }

    /// The kinds the dropdown of the row at `position` offers: the editor's
    /// own plus the row's kind, so a stored condition keeps it.
    pub fn kind_choices(&self, position: usize) -> Vec<ConditionKind> {
        let stored = self.rows.get(position).map(|row| row.kind);
        let stored = stored.filter(|kind| !NEW_CONDITION_KINDS.contains(kind));
        NEW_CONDITION_KINDS.into_iter().chain(stored).collect()
    }

    /// One entry per row. The empty value is reported only once a save was tried.
    pub fn problems(&self) -> Vec<Option<ConditionProblem>> {
        let counts = |found: &ConditionProblem| {
            self.show_empty_problems || *found != ConditionProblem::Empty
        };
        let found = self.rows.iter().map(condition_problem);
        found.map(|problem| problem.filter(counts)).collect()
    }

    /// The conditions as stored: values trimmed.
    pub fn conditions(&self) -> RuleConditions {
        let trimmed = self.rows.iter().map(|row| Condition {
            value: row.value.trim().to_owned(),
            ..row.clone()
        });
        RuleConditions {
            combinator: self.combinator,
            list: trimmed.collect(),
        }
    }
}

pub fn value_field_id(row: usize) -> String {
    format!("condition-value-{row}")
}

/// What is wrong with each row, and its control.
pub fn condition_editor_rows<'a>(
    editor: &ConditionEditor,
    ui: Ui<'_>,
) -> Vec<(Option<ErrorBlock<Message>>, Element<'a, Message>)> {
    let rows = editor.rows.iter().zip(editor.problems()).enumerate();
    rows.map(|(at, (condition, problem))| {
        let kinds = editor.kind_choices(at);
        (
            problem.map(|found| problem_block(at, condition, &found, ui)),
            condition_row(at, condition, &kinds, ui),
        )
    })
    .collect()
}

/// The button under the rows that adds a condition.
pub fn add_condition_link<'a>(editor: &ConditionEditor, ui: Ui<'_>) -> Element<'a, Message> {
    let add = editor.can_add().then(|| ConditionEdit::Add.into());
    ui.button(Msg::ConditionEditorAdd, add, Tone::Secondary)
}

pub fn combinator_choice<'a>(chosen: Combinator, ui: Ui<'_>) -> Element<'a, Message> {
    let choices = [
        (Msg::ConditionEditorCombinatorAll, Combinator::AllOf),
        (Msg::ConditionEditorCombinatorAny, Combinator::AnyOf),
    ];
    ui.segmented(&choices, chosen, |combinator| {
        ConditionEdit::Combinator(combinator).into()
    })
}

fn condition_row<'a>(
    at: usize,
    condition: &Condition,
    kinds: &[ConditionKind],
    ui: Ui<'_>,
) -> Element<'a, Message> {
    let kinds = kinds.iter().map(|&kind| (condition_kind_name(kind), kind));
    let kinds: Vec<_> = kinds.collect();
    let kind = ui.dropdown(KIND_WIDTH, &kinds, condition.kind, |kind| {
        ConditionEdit::Kind(at, kind).into()
    });
    let has = [
        (Msg::ConditionEditorHas, false),
        (Msg::ConditionEditorHasNot, true),
    ];
    let negation = ui.dropdown(NEGATION_WIDTH, &has, condition.negated, |negated| {
        ConditionEdit::Negated(at, negated).into()
    });
    let field = if condition.kind == ConditionKind::Regex {
        kit::mono_text_field
    } else {
        kit::text_field
    };
    let value = field(
        "",
        &condition.value,
        value_field_id(at),
        Some(move |typed| ConditionEdit::Value(at, typed).into()),
        Message::Rules(RulesMessage::Form(RuleFormMessage::Save)),
        ui.palette,
    );
    let remove = page_kit::icon_button("×", ConditionEdit::Remove(at).into(), ui.palette);
    row![kind, negation, value, remove]
        .width(Length::Fill)
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn problem_block(
    at: usize,
    condition: &Condition,
    problem: &ConditionProblem,
    ui: Ui<'_>,
) -> ErrorBlock<Message> {
    let plain = |text| ErrorBlock::plain(ui.lang.text(text));
    match problem {
        ConditionProblem::Empty => plain(Msg::ConditionEditorProblemEmpty),
        ConditionProblem::InvalidIban => plain(Msg::ConditionEditorProblemIban),
        ConditionProblem::InvalidRegex(_) => regex_block(at, &condition.value, ui)
            .unwrap_or_else(|| plain(Msg::ConditionEditorProblemRegex)),
    }
}

/// A regular expression that does not compile: the cause in words, the place under the field
/// and the ways out with what they make of the value. `None` where the cause has no words.
fn regex_block(at: usize, value: &str, ui: Ui<'_>) -> Option<ErrorBlock<Message>> {
    let fault = regex_fault(value)?;
    let cause = match fault.cause {
        RegexCause::UnclosedGroup => Msg::ConditionEditorRegexUnclosedGroup,
        RegexCause::UnopenedGroup => Msg::ConditionEditorRegexUnopenedGroup,
        RegexCause::UnclosedClass => Msg::ConditionEditorRegexUnclosedClass,
        RegexCause::NothingToRepeat => Msg::ConditionEditorRegexNothingToRepeat,
        RegexCause::Other => return None,
    };
    let lang = ui.lang;
    let mut fixes = Vec::new();
    let mut preview = Vec::new();
    // The value with the brackets it lacks, when that makes it compile.
    let closed = (1..=3)
        .map(|missing| format!("{}{}", value.trim_end(), ")".repeat(missing)))
        .find(|closed| regex_fault(closed).is_none());
    if let Some(closed) = closed.filter(|_| fault.cause == RegexCause::UnclosedGroup) {
        let text = Msg::ConditionEditorRegexCloseGroupPreview;
        preview.push(lang.fill(text, &[("{value}", &closed)]));
        let close = lang.text(Msg::ConditionEditorRegexCloseGroup).to_owned();
        fixes.push((close, ConditionEdit::Value(at, closed).into()));
    }
    let as_text = ConditionKind::Substring;
    let kind = lang.text(condition_kind_name(as_text));
    preview.push(lang.fill(
        Msg::ConditionEditorRegexAsTextPreview,
        &[("{kind}", &kind), ("{value}", &value.trim())],
    ));
    fixes.push((
        lang.text(Msg::ConditionEditorRegexAsText).to_owned(),
        ConditionEdit::Kind(at, as_text).into(),
    ));
    let cause = lang.fill(cause, &[("{at}", &(fault.column + 1))]);
    Some(ErrorBlock {
        text: lang.fill(
            Msg::ConditionEditorProblemRegexCause,
            &[("{cause}", &cause)],
        ),
        fixes,
        preview: Some(preview.join(" ")),
        mark: Some(ErrorMark {
            indent: KIND_WIDTH + NEGATION_WIDTH + 2.0 * spacing::M,
            column: fault.column,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list can be stored: every value is there and fine, and there is a row unless the
    /// list may be empty.
    fn is_valid(editor: &ConditionEditor, allow_empty_list: bool) -> bool {
        (allow_empty_list || !editor.rows.is_empty())
            && editor
                .rows
                .iter()
                .all(|row| condition_problem(row).is_none())
    }

    fn editor_of(rows: Vec<Condition>) -> ConditionEditor {
        ConditionEditor::new(RuleConditions::all_of(rows))
    }

    #[test]
    fn edits_change_the_row_in_place_and_ignore_a_missing_position() {
        let mut editor = editor_of(vec![Condition::new(ConditionKind::Word, "rent")]);

        editor.apply(ConditionEdit::Kind(0, ConditionKind::Sender));
        editor.apply(ConditionEdit::Value(0, "Telekom".to_owned()));
        editor.apply(ConditionEdit::Negated(0, true));
        editor.apply(ConditionEdit::Combinator(Combinator::AnyOf));
        let before = editor.clone();
        editor.apply(ConditionEdit::Kind(5, ConditionKind::Iban));
        editor.apply(ConditionEdit::Value(5, "x".to_owned()));
        editor.apply(ConditionEdit::Negated(5, true));
        editor.apply(ConditionEdit::Remove(5));

        assert_eq!(editor, before);
        assert_eq!(
            editor.rows,
            vec![Condition::not(ConditionKind::Sender, "Telekom")]
        );
        assert_eq!(editor.combinator, Combinator::AnyOf);
    }

    #[test]
    fn add_appends_an_empty_row_of_the_first_kind_and_remove_drops_one() {
        let mut editor = editor_of(Vec::new());

        editor.apply(ConditionEdit::Add);
        editor.apply(ConditionEdit::Add);
        editor.apply(ConditionEdit::Remove(0));

        assert_eq!(editor.rows, vec![Condition::new(ConditionKind::Tag, "")]);
    }

    #[test]
    fn the_list_stops_growing_at_the_cap() {
        let mut editor = editor_of(Vec::new());

        for _ in 0..MAX_CONDITION_ROWS + 3 {
            editor.apply(ConditionEdit::Add);
        }

        assert_eq!(editor.rows.len(), MAX_CONDITION_ROWS);
        assert!(!editor.can_add());
    }

    #[test]
    fn a_blank_value_is_a_problem_only_after_the_first_save_attempt() {
        let mut editor = editor_of(vec![
            Condition::new(ConditionKind::Word, "  "),
            Condition::new(ConditionKind::Word, "rent"),
        ]);
        assert_eq!(editor.problems(), vec![None, None]);

        editor.show_empty_problems = true;

        assert_eq!(editor.problems(), vec![Some(ConditionProblem::Empty), None]);
    }

    #[test]
    fn a_broken_regex_is_a_problem_at_once_with_the_reason() {
        let editor = editor_of(vec![
            Condition::new(ConditionKind::Regex, "("),
            Condition::new(ConditionKind::Regex, r"No\. \d+"),
            Condition::new(ConditionKind::Word, "("),
        ]);

        let problems = editor.problems();

        let Some(ConditionProblem::InvalidRegex(reason)) = &problems[0] else {
            panic!("no regex problem: {problems:?}");
        };
        assert!(!reason.contains('\n') && !reason.is_empty(), "{reason}");
        assert_eq!(problems[1..], [None, None]);
    }

    #[test]
    fn a_wrong_iban_is_a_problem_and_blocks_validity() {
        let editor = editor_of(vec![
            Condition::new(ConditionKind::Iban, "DE89 3704 0044 0532 0130 01"),
            Condition::new(ConditionKind::Iban, "DE89 3704 0044 0532 0130 00"),
            Condition::new(ConditionKind::Word, "DE89"),
        ]);

        assert_eq!(
            editor.problems(),
            vec![Some(ConditionProblem::InvalidIban), None, None]
        );
        assert!(!is_valid(&editor, false));
    }

    #[test]
    fn validity_needs_values_good_regexes_and_a_row_unless_the_list_may_be_empty() {
        let empty = editor_of(Vec::new());
        assert!(is_valid(&empty, true));
        assert!(!is_valid(&empty, false));

        let blank = editor_of(vec![Condition::new(ConditionKind::Word, " ")]);
        assert!(!is_valid(&blank, true));

        let broken = editor_of(vec![Condition::new(ConditionKind::Regex, "[")]);
        assert!(!is_valid(&broken, false));

        let fine = editor_of(vec![Condition::new(ConditionKind::Word, "rent")]);
        assert!(is_valid(&fine, false));
    }

    #[test]
    fn the_stored_conditions_have_trimmed_values() {
        let mut editor = editor_of(vec![Condition::not(ConditionKind::Word, "  rent ")]);
        editor.apply(ConditionEdit::Combinator(Combinator::AnyOf));

        assert_eq!(
            editor.conditions(),
            RuleConditions::any_of(vec![Condition::not(ConditionKind::Word, "rent")])
        );
    }

    #[test]
    fn a_stored_kind_the_editor_does_not_offer_stays_in_its_dropdown() {
        let editor = editor_of(vec![
            Condition::new(ConditionKind::Word, "rent"),
            Condition::new(ConditionKind::Sender, "Telekom"),
        ]);

        assert_eq!(editor.kind_choices(0), NEW_CONDITION_KINDS);
        assert_eq!(
            editor.kind_choices(1),
            [&NEW_CONDITION_KINDS[..], &[ConditionKind::Sender]].concat()
        );
    }
}
