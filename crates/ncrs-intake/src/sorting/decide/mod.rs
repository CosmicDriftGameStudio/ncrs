//! Where a file goes: one pure function over the text, the fields and the
//! rules of the targets of a source. Nothing here reads a disk or the index;
//! what the disk says (place taken, target not mounted) is asked afterwards.

use std::path::{Path, PathBuf};

use ncrs_index::{
    DocumentFields, Field, FieldOrigin, FieldOrigins, Kinds, MailFacts, Rule, RuleId,
    SenderAliases, TargetId,
};

use super::model::SortTarget;
use crate::archive_profile::iso_date_in_file_stem;
use crate::conditions::SearchText;
use crate::date_detection::detect_letter_date;
use crate::filing_plan::{conditions_hold, filled_fields, render_strict, PlanInput, Unrenderable};

/// The words the conditions and the pattern use.
#[derive(Debug, Clone)]
pub struct Words {
    pub kinds: Kinds,
    pub sender_aliases: SenderAliases,
}

#[derive(Debug, Clone, Copy)]
pub struct Subject<'a> {
    /// Below the root of the source, as a folder condition sees it.
    pub relative: &'a Path,
    /// `None` while it is not read: wait, never take this for "no text".
    pub text: Option<&'a str>,
    pub fields: &'a DocumentFields,
    pub origins: &'a FieldOrigins,
    /// Every place the same content is known at.
    pub known_at: &'a [PathBuf],
    /// For an attachment: the mail conditions see it, and the folder and
    /// read-folder conditions, which belong to files, see nothing.
    pub mail: Option<&'a MailFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub target: TargetId,
    pub rule: RuleId,
    /// Below the target; the file name has the extension of the file.
    pub relative: PathBuf,
    pub fields: DocumentFields,
}

/// Why a file was not read; it is never taken for a file without text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadProblem {
    /// The index does not know the file, or not its text.
    Unknown,
    StillWriting,
    /// No file the text can be read of.
    Unsupported,
    LibraryMissing,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakenBy {
    OnDisk,
    /// By another file of the same plan.
    InPlan,
}

/// Where a file goes, or why it stays. `decide` gives all but `NameTaken` and
/// `SetAside`, which take a look at the disk and the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    Place(Place),
    Several(Vec<Place>),
    NameTaken {
        place: Place,
        by: TakenBy,
    },
    NoRule,
    NoText,
    /// The rule fits, but a value its pattern needs is missing, or is one a
    /// model gave and the pattern may not use there.
    MissingValue {
        target: TargetId,
        rule: RuleId,
        field: Field,
    },
    /// The rule fits, but the path it gives is not a name every system keeps
    /// (device name, over 255 bytes, on Windows a dot or space at the end).
    BadName {
        target: TargetId,
        rule: RuleId,
    },
    AlreadyThere {
        target: TargetId,
        path: PathBuf,
    },
    NotRead(ReadProblem),
    /// Only in plans of the watched sources: the user left it, took its run
    /// back, or it was copied from here.
    SetAside,
}

/// Order: not read, no text, then per target of the source the first rule that
/// fits. A fitting rule with the file already under its target is "already
/// there"; otherwise the pattern is filled completely. Any rule that fits but
/// cannot be filled decides the whole file, so it never goes quietly to the
/// other target.
pub fn decide<'t>(
    subject: &Subject<'_>,
    source: &Path,
    wanted: &[TargetId],
    targets: impl IntoIterator<Item = (&'t SortTarget, &'t [Rule])>,
    words: &Words,
) -> RowState {
    let text = match subject.text {
        None => return RowState::NotRead(ReadProblem::Unknown),
        Some(text) if text.trim().is_empty() => return RowState::NoText,
        Some(text) => text,
    };
    let search = SearchText::new(text);
    let seen_by_conditions = without_model_values(subject.fields, subject.origins);
    let manual = subject.origins.manual_fields();
    let condition_input = PlanInput {
        text,
        fields: &seen_by_conditions,
        path: subject.mail.is_none().then_some(subject.relative),
        location: subject.mail.is_none().then_some(source),
        mail: subject.mail,
        sender_aliases: &words.sender_aliases,
        manual_fields: &manual,
        kinds: &words.kinds,
    };
    let fill_input = PlanInput {
        fields: subject.fields,
        ..condition_input
    };
    let mut places = Vec::new();
    let mut there = None;
    for (target, rules) in targets {
        let Some(rule) = wanted
            .contains(&target.id)
            .then(|| first_that_fits(rules, &condition_input, &search))
            .flatten()
        else {
            continue;
        };
        let mut known = subject.known_at.iter();
        if let Some(path) = known.find(|path| path.starts_with(&target.path)) {
            there.get_or_insert_with(|| RowState::AlreadyThere {
                target: target.id.clone(),
                path: path.clone(),
            });
            continue;
        }
        match fill(subject, target, rule, &fill_input) {
            RowState::Place(place) => places.push(place),
            unfilled => return unfilled,
        }
    }
    match places.len() {
        0 => there.unwrap_or(RowState::NoRule),
        1 => RowState::Place(places.remove(0)),
        _ => RowState::Several(places),
    }
}

fn first_that_fits<'r>(
    rules: &'r [Rule],
    input: &PlanInput<'_>,
    search: &SearchText,
) -> Option<&'r Rule> {
    rules.iter().find(|rule| {
        rule.spec.enabled
            && rule.spec.confirmed
            && conditions_hold(&rule.spec.conditions, input, search)
    })
}

/// The first rule that takes a mail by its facts and its own text, which has
/// no place on disk.
pub fn rule_of_mail<'r>(
    rules: &'r [Rule],
    mail: &MailFacts,
    text: &str,
    words: &Words,
) -> Option<&'r Rule> {
    let input = PlanInput {
        text,
        fields: &DocumentFields::default(),
        path: None,
        location: None,
        mail: Some(mail),
        sender_aliases: &words.sender_aliases,
        manual_fields: &[],
        kinds: &words.kinds,
    };
    first_that_fits(rules, &input, &SearchText::new(text))
}

fn fill(
    subject: &Subject<'_>,
    target: &SortTarget,
    rule: &Rule,
    input: &PlanInput<'_>,
) -> RowState {
    let mut fields = filled_fields(&rule.spec, input);
    let stem = subject.relative.file_stem().and_then(|stem| stem.to_str());
    let mut model_fields = model_fields(subject, &fields);
    // The date in the name, else the one the detector finds in the text: both
    // are read by rule like a text condition, so they may name a folder where
    // the model's date may not. Only a date the model read gives way, or a
    // missing one: a date the user set or a rule filled stays.
    let own_date = (model_fields.contains(&Field::Date) || fields.date.is_none())
        .then(|| {
            stem.and_then(iso_date_in_file_stem)
                .or_else(|| detect_letter_date(input.text))
        })
        .flatten();
    if let Some(date) = own_date {
        fields.date = Some(date);
        model_fields.retain(|&field| field != Field::Date);
    }
    let mut usable = fields.clone();
    clear_fields(&mut usable, |field| {
        model_fields.contains(&field) && is_unsure(subject.origins, field)
    });
    let rendered = render_strict(
        &rule.spec.filing_pattern,
        &usable,
        &model_fields,
        input.kinds,
        subject.relative.extension().and_then(|ext| ext.to_str()),
        stem,
    );
    let (target_id, rule_id) = (target.id.clone(), rule.id);
    match rendered {
        Ok(relative) => RowState::Place(Place {
            target: target_id,
            rule: rule_id,
            relative,
            fields,
        }),
        Err(Unrenderable::MissingValue(field)) => RowState::MissingValue {
            target: target_id,
            rule: rule_id,
            field,
        },
        Err(Unrenderable::BadName) => RowState::BadName {
            target: target_id,
            rule: rule_id,
        },
    }
}

fn is_model_value(origins: &FieldOrigins, field: Field) -> bool {
    matches!(origins.of(field), FieldOrigin::Ai { .. })
}

/// A model value below this is not even put into a file name.
const SURE_PERCENT: u8 = 80;

fn is_unsure(origins: &FieldOrigins, field: Field) -> bool {
    matches!(origins.of(field), FieldOrigin::Ai { confidence_percent } if confidence_percent < SURE_PERCENT)
}

/// The fields as a condition may see them: what a model read is cleared, so
/// text in a document can never choose the target through a model.
fn without_model_values(fields: &DocumentFields, origins: &FieldOrigins) -> DocumentFields {
    let mut visible = fields.clone();
    clear_fields(&mut visible, |field| is_model_value(origins, field));
    visible
}

fn clear_fields(fields: &mut DocumentFields, cleared: impl Fn(Field) -> bool) {
    for field in Field::ALL.into_iter().filter(|&field| cleared(field)) {
        match field {
            Field::Sender => fields.sender = None,
            Field::Recipient => fields.recipient = None,
            Field::Kind => fields.kind = None,
            Field::Date => fields.date = None,
            Field::Number => fields.number = None,
            Field::Amount => fields.amount = None,
        }
    }
}

/// The fields of `filled` that still hold what the model read; a value the
/// rule set or extracted is the rule's.
fn model_fields(subject: &Subject<'_>, filled: &DocumentFields) -> Vec<Field> {
    let stored = subject.fields;
    Field::ALL
        .into_iter()
        .filter(|&field| is_model_value(subject.origins, field))
        .filter(|&field| match field {
            Field::Sender => filled.sender == stored.sender,
            Field::Recipient => filled.recipient == stored.recipient,
            Field::Kind => filled.kind == stored.kind,
            Field::Date => filled.date == stored.date,
            Field::Number => filled.number == stored.number,
            Field::Amount => filled.amount == stored.amount,
        })
        .collect()
}

#[cfg(test)]
mod tests;
