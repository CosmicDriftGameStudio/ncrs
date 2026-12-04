//! The rows of a [`ConditionEditor`]: kind, has / has not, value and a cross,
//! and the button that adds a condition. The combinator is offered
//! apart by [`combinator_choice`]. The host (the
//! rule form) lays the rows out in its own row type.

use iced::widget::row;
use iced::{alignment, Element, Length};
use ncrs_index::{Combinator, Condition, ConditionKind};

use crate::condition_editor::{
    ConditionEdit, ConditionEditor, ConditionProblem, MAX_CONDITION_ROWS,
};
use crate::message::Message;
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_intake::{regex_fault, RegexCause};
use ncrs_ui_kit::hermes_kit::{self as page_kit, MenuItem};
use ncrs_ui_kit::kit::{self, ErrorBlock, ErrorMark, Tone};
use ncrs_ui_kit::theme::spacing;

pub const CONDITION_VALUE_FIELD_IDS: [&str; MAX_CONDITION_ROWS] = [
    "condition-value-0",
    "condition-value-1",
    "condition-value-2",
    "condition-value-3",
    "condition-value-4",
    "condition-value-5",
    "condition-value-6",
    "condition-value-7",
    "condition-value-8",
    "condition-value-9",
    "condition-value-10",
    "condition-value-11",
];

const REMOVE_ICON: &str = "×";

/// The room of the kind dropdown in a row, in pixels.
const KIND_WIDTH: f32 = 200.0;

/// The room of the has / has not dropdown in a row, in pixels.
const NEGATION_WIDTH: f32 = 104.0;

/// What is wrong with the row, and the control.
pub type ConditionRow<'a> = (Option<ErrorBlock<Message>>, Element<'a, Message>);

/// How the rows send their edits and what Enter in a value field does.
#[derive(Debug)]
pub struct ConditionHost<'p> {
    pub wrap: fn(ConditionEdit) -> Message,
    pub on_submit: &'p Message,
    pub lang: Language,
    pub palette: &'p Palette,
}

pub fn condition_editor_rows<'a>(
    editor: &ConditionEditor,
    host: &ConditionHost<'_>,
) -> Vec<ConditionRow<'a>> {
    editor
        .rows
        .iter()
        .zip(editor.problems())
        .zip(CONDITION_VALUE_FIELD_IDS)
        .enumerate()
        .map(|(index, ((condition, problem), id))| {
            (
                problem.map(|found| problem_block(editor, index, condition, &found, host)),
                condition_row(editor, index, condition, id, host),
            )
        })
        .collect()
}

/// The button under the rows that adds a condition.
pub fn add_condition_link<'a>(
    editor: &ConditionEditor,
    host: &ConditionHost<'_>,
) -> Element<'a, Message> {
    kit::button(
        host.lang.text(Msg::ConditionEditorAdd),
        editor.can_add().then(|| (host.wrap)(ConditionEdit::Add)),
        Tone::Secondary,
        host.palette,
    )
}

fn condition_row<'a>(
    editor: &ConditionEditor,
    index: usize,
    condition: &Condition,
    id: &'static str,
    host: &ConditionHost<'_>,
) -> Element<'a, Message> {
    let ConditionHost {
        wrap,
        on_submit,
        lang,
        palette,
    } = *host;
    let choices = editor.kind_choices(index);
    let kinds: Vec<MenuItem<Message>> = choices
        .iter()
        .map(|&kind| {
            MenuItem::new(
                lang.text(kit::condition_kind_name(kind)),
                wrap(ConditionEdit::Kind(index, kind)),
            )
        })
        .collect();
    let selected = choices
        .iter()
        .position(|&kind| kind == condition.kind)
        .unwrap_or_default();
    let on_input = move |typed| wrap(ConditionEdit::Value(index, typed));
    let value_field = if condition.kind == ConditionKind::Regex {
        page_kit::mono_text_field(
            "",
            &condition.value,
            id,
            Some(on_input),
            on_submit.clone(),
            palette,
        )
    } else {
        page_kit::text_field(
            "",
            &condition.value,
            id,
            Some(on_input),
            on_submit.clone(),
            palette,
        )
    };
    let mut cells = row![page_kit::dropdown(KIND_WIDTH, &kinds, selected, palette)]
        .width(Length::Fill)
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if editor.negation {
        let has = [
            (lang.text(Msg::ConditionEditorHas), false),
            (lang.text(Msg::ConditionEditorHasNot), true),
        ];
        let operators: Vec<MenuItem<Message>> = has
            .iter()
            .map(|&(label, negated)| {
                MenuItem::new(label, wrap(ConditionEdit::Negated(index, negated)))
            })
            .collect();
        let has_selected = has
            .iter()
            .position(|&(_, negated)| negated == condition.negated)
            .unwrap_or_default();
        cells = cells.push(page_kit::dropdown(
            NEGATION_WIDTH,
            &operators,
            has_selected,
            palette,
        ));
    }
    cells
        .push(value_field)
        .push(page_kit::icon_button(
            REMOVE_ICON,
            wrap(ConditionEdit::Remove(index)),
            palette,
        ))
        .into()
}

pub fn combinator_choice<'a>(chosen: Combinator, host: &ConditionHost<'_>) -> Element<'a, Message> {
    let choices = [
        (Msg::ConditionEditorCombinatorAll, Combinator::AllOf),
        (Msg::ConditionEditorCombinatorAny, Combinator::AnyOf),
    ];
    let options: Vec<(&str, Message)> = choices
        .iter()
        .map(|&(label, combinator)| {
            (
                host.lang.text(label),
                (host.wrap)(ConditionEdit::Combinator(combinator)),
            )
        })
        .collect();
    let selected = choices
        .iter()
        .position(|&(_, combinator)| combinator == chosen)
        .unwrap_or_default();
    page_kit::segmented(&options, selected, host.palette)
}

fn problem_block(
    editor: &ConditionEditor,
    index: usize,
    condition: &Condition,
    problem: &ConditionProblem,
    host: &ConditionHost<'_>,
) -> ErrorBlock<Message> {
    let lang = host.lang;
    match problem {
        ConditionProblem::Empty => ErrorBlock::plain(lang.text(Msg::ConditionEditorProblemEmpty)),
        ConditionProblem::InvalidRegex(_) => regex_block(editor, index, condition, host),
        ConditionProblem::InvalidIban => {
            ErrorBlock::plain(lang.text(Msg::ConditionEditorProblemIban))
        }
    }
}

/// The value with the brackets it lacks, when that makes it compile.
fn with_closed_groups(value: &str) -> Option<String> {
    (1..=3)
        .map(|missing| format!("{}{}", value.trim_end(), ")".repeat(missing)))
        .find(|closed| regex_fault(closed).is_none())
}

/// A regular expression that does not compile: the cause in words, the place under the field
/// and the ways out with what they make of the value.
fn regex_block(
    editor: &ConditionEditor,
    index: usize,
    condition: &Condition,
    host: &ConditionHost<'_>,
) -> ErrorBlock<Message> {
    let lang = host.lang;
    let Some(fault) = regex_fault(&condition.value) else {
        return ErrorBlock::plain(lang.text(Msg::ConditionEditorProblemRegex));
    };
    let at = (fault.column + 1).to_string();
    let cause = match fault.cause {
        RegexCause::UnclosedGroup => Msg::ConditionEditorRegexUnclosedGroup,
        RegexCause::UnopenedGroup => Msg::ConditionEditorRegexUnopenedGroup,
        RegexCause::UnclosedClass => Msg::ConditionEditorRegexUnclosedClass,
        RegexCause::NothingToRepeat => Msg::ConditionEditorRegexNothingToRepeat,
        RegexCause::Other => {
            return ErrorBlock::plain(lang.text(Msg::ConditionEditorProblemRegex));
        }
    };
    let mut fixes = Vec::new();
    let mut preview = Vec::new();
    let closable = (fault.cause == RegexCause::UnclosedGroup)
        .then(|| with_closed_groups(&condition.value))
        .flatten();
    if let Some(closed) = closable {
        preview.push(fill_template(
            lang.text(Msg::ConditionEditorRegexCloseGroupPreview),
            &[("{value}", &closed)],
        ));
        fixes.push((
            lang.text(Msg::ConditionEditorRegexCloseGroup).to_owned(),
            (host.wrap)(ConditionEdit::Value(index, closed)),
        ));
    }
    preview.push(fill_template(
        lang.text(Msg::ConditionEditorRegexAsTextPreview),
        &[
            (
                "{kind}",
                lang.text(kit::condition_kind_name(ConditionKind::Substring)),
            ),
            ("{value}", condition.value.trim()),
        ],
    ));
    fixes.push((
        lang.text(Msg::ConditionEditorRegexAsText).to_owned(),
        (host.wrap)(ConditionEdit::Kind(index, ConditionKind::Substring)),
    ));
    let before_field = KIND_WIDTH
        + spacing::M
        + if editor.negation {
            NEGATION_WIDTH + spacing::M
        } else {
            0.0
        };
    ErrorBlock {
        text: fill_template(
            lang.text(Msg::ConditionEditorProblemRegexCause),
            &[(
                "{cause}",
                &fill_template(lang.text(cause), &[("{at}", &at)]),
            )],
        ),
        fixes,
        preview: Some(preview.join(" ")),
        mark: Some(ErrorMark {
            indent: before_field,
            column: fault.column,
        }),
    }
}
