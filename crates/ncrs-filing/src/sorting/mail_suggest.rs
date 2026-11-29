//! Rules suggested from past mail: of the senders whose attachments were
//! filed into a target before, the ones nearly all of whose mails ended up in
//! the same target become a rule "mail from this sender in this account goes
//! there". The model writes the pattern from the paths of the filed
//! attachments; there is no stage without it. Nothing is saved before
//! `adopt_mail_suggestions`, and every rule starts "with OK".

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicBool;

use chrono::{DateTime, NaiveDate, Utc};
use ncrs_ai::{ChatModel, MailConditionRequest, MailSample};
use ncrs_index::{
    Condition, ConditionKind, ContentHash, DocumentFields, DocumentId, Kinds, MailAttachmentHash,
    MailFacts, MailSuggestionKey, MailSuggestionState, Rule, RuleConditions, RuleId, RuleSpec,
    SenderAliases, SuggestionMail, TargetId,
};
use ncrs_intake::{Decision, MailSortSource, PlanInput, Planning};

use super::access::{text, SortingAccess};
use super::suggest::{ModelNote, SuggestError};
use super::suggest_material::{
    candidate, load, slashed, Home, Material, MIN_SHARE_IN_GROUP_PERCENT,
};
use super::suggest_scheme::model_pattern;
use crate::reading_support::is_stopped;

/// Mails of one sender that must lie the same way before a rule is suggested.
const MIN_MAILS: usize = 3;
/// Below this share of its mails a sender is not listed at all; below `MIN_SHARE_IN_GROUP_PERCENT`
/// it is listed as too unsure to take as it is.
const MIN_SHARE_TO_LIST_PERCENT: usize = 50;
const EXAMPLES_SHOWN: usize = 4;
const MISFITS_SHOWN: usize = 3;
const FOLDERS_SHOWN: usize = 3;

/// Why a mail of a sender does not lie like the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MisfitReason {
    NoAttachment,
    /// Its attachments are in no target, or in another one.
    NotFiled,
}

/// A mail the Begründung shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailExample {
    pub sent_at: Option<NaiveDate>,
    pub subject: String,
    /// The first folder of the mail.
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailMisfit {
    pub mail: MailExample,
    pub reason: MisfitReason,
}

/// One proposed rule. Not stored anywhere.
#[derive(Debug, Clone, PartialEq)]
pub struct MailSuggestion {
    pub key: MailSuggestionKey,
    /// How the sender writes its name.
    pub sender_name: String,
    pub name: String,
    pub target: TargetId,
    /// Unconfirmed, as the rule form takes it; `adopt_mail_suggestions` confirms.
    pub spec: RuleSpec,
    /// The folder the mail goes to afterwards, in the account of the rule.
    pub move_to_folder: Option<String>,
    /// A path the rule gives one of the filed attachments.
    pub example: Option<String>,
    /// The folders of the target the attachments lie in, most used first.
    pub filed_in: Vec<String>,
    /// Mails of the sender that lie like the rule says.
    pub matching: u32,
    /// All mails of the sender in the account.
    pub total: u32,
    pub examples: Vec<MailExample>,
    pub misfits: Vec<MailMisfit>,
}

const TRASH_FOLDER_NAMES: [&str; 6] = [
    "trash",
    "papierkorb",
    "deleted items",
    "deleted messages",
    "gelöschte elemente",
    "bin",
];

impl MailSuggestion {
    /// The mail goes to the trash afterwards: taking the rule deletes mail.
    pub fn deletes_mail(&self) -> bool {
        self.move_to_folder.as_deref().is_some_and(|folder| {
            let last = folder.rsplit(['/', '.', '>']).next().unwrap_or(folder);
            TRASH_FOLDER_NAMES.contains(&last.trim().to_lowercase().as_str())
        })
    }
}

/// A suggestion the user took or turned down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailDecided {
    pub key: MailSuggestionKey,
    pub name: String,
    pub rule: Option<RuleId>,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MailSuggestions {
    pub fresh: Vec<MailSuggestion>,
    pub taken: Vec<MailDecided>,
    pub dismissed: Vec<MailDecided>,
    pub accounts: usize,
    pub mails_read: usize,
    /// The day of the oldest mail that was read.
    pub learned_since: Option<NaiveDate>,
    /// The rules that were there before.
    pub rules_existing: usize,
    pub model: ModelNote,
}

struct SenderGroup<'a> {
    key: MailSuggestionKey,
    display: String,
    mails: Vec<&'a SuggestionMail>,
}

/// A mail of a group and the documents of the targets its attachments are.
struct Filed<'a> {
    mail: &'a SuggestionMail,
    /// Target and document, and the name the attachment had in the mail.
    documents: Vec<(usize, usize, String)>,
}

/// `learning_off` holds the ids of the accounts whose setting forbids rules from their mail:
/// they are neither read nor listed.
pub fn suggest_mail_rules(
    access: &SortingAccess,
    model: Option<&dyn ChatModel>,
    all_sources: &[MailSortSource],
    learning_off: &[String],
    now: DateTime<Utc>,
    stop: Option<&AtomicBool>,
) -> Result<MailSuggestions, SuggestError> {
    let learning: Vec<MailSortSource> = all_sources
        .iter()
        .filter(|source| !learning_off.contains(&source.account))
        .cloned()
        .collect();
    let sources = learning.as_slice();
    let accounts = accounts_of(sources);
    let mut materials: Vec<(TargetId, Material)> = Vec::new();
    for id in sources.iter().flat_map(|source| &source.targets) {
        if access.target(id).is_none() || materials.iter().any(|(known, _)| known == id) {
            continue;
        }
        let Some(material) = load(access, id, stop)? else {
            return Err(SuggestError::Stopped);
        };
        materials.push((id.clone(), material));
    }
    let (read, rules, records) = access
        .with_index(|index| {
            let mut read = Vec::new();
            for account in &accounts {
                read.push((
                    index.suggestion_mails(account).map_err(text)?,
                    index.suggestion_attachments(account).map_err(text)?,
                ));
            }
            let rules: Vec<Rule> = index
                .rules()
                .map_err(text)?
                .into_iter()
                .filter(|rule| rule.spec.enabled && rule.spec.confirmed)
                .collect();
            Ok((read, rules, index.mail_suggestion_records().map_err(text)?))
        })
        .map_err(SuggestError::Index)?;

    let mut result = MailSuggestions {
        fresh: Vec::new(),
        taken: Vec::new(),
        dismissed: Vec::new(),
        accounts: accounts.len(),
        mails_read: read.iter().map(|(mails, _)| mails.len()).sum(),
        learned_since: read
            .iter()
            .flat_map(|(mails, _)| mails)
            .filter_map(|mail| mail.sent_at)
            .min()
            .map(|oldest| oldest.date_naive()),
        rules_existing: rules.len(),
        model: ModelNote::NotAvailable,
    };
    for record in &records {
        if !accounts.contains(&record.key.account) {
            continue;
        }
        let decided = MailDecided {
            key: record.key.clone(),
            name: record.name.clone(),
            rule: record.rule,
            decided_at: record.decided_at,
        };
        match record.state {
            MailSuggestionState::Taken => result.taken.push(decided),
            MailSuggestionState::Dismissed => result.dismissed.push(decided),
            MailSuggestionState::Never => {}
        }
    }
    let Some((_, first)) = materials.first() else {
        note_learning(access, &accounts, &result, now)?;
        return Ok(result);
    };
    let (kinds, aliases) = (first.kinds.clone(), first.aliases.clone());

    let mut filed_hashes: HashMap<ContentHash, (usize, usize)> = HashMap::new();
    for (at, (_, material)) in materials.iter().enumerate() {
        for (doc_at, doc) in material.docs.iter().enumerate() {
            if doc.home == Home::Target {
                filed_hashes.entry(doc.hash).or_insert((at, doc_at));
            }
        }
    }
    let mut model_state = model;
    for (account, (mails, attachments)) in accounts.iter().zip(&read) {
        let source_folders: Vec<&str> = sources
            .iter()
            .filter(|source| source.account == *account)
            .map(|source| source.folder.as_str())
            .collect();
        let mut by_mail: HashMap<_, Vec<&MailAttachmentHash>> = HashMap::new();
        for attachment in attachments {
            by_mail.entry(attachment.mail).or_default().push(attachment);
        }
        for group in sender_groups(account, mails) {
            if is_stopped(stop) {
                return Err(SuggestError::Stopped);
            }
            if records.iter().any(|record| record.key == group.key) {
                continue;
            }
            let filed: Vec<Filed<'_>> = group
                .mails
                .iter()
                .map(|mail| Filed {
                    mail,
                    documents: by_mail
                        .get(&mail.id)
                        .into_iter()
                        .flatten()
                        .filter_map(|attachment| {
                            let (target, doc) = filed_hashes.get(&attachment.hash)?;
                            Some((*target, *doc, attachment.file_name.clone()))
                        })
                        .collect(),
                })
                .collect();
            let Some(best) = best_target(&filed, materials.len()) else {
                continue;
            };
            let matching: Vec<&Filed<'_>> = filed
                .iter()
                .filter(|entry| entry.documents.iter().any(|(target, _, _)| *target == best))
                .collect();
            let Some(&first_match) = matching.first() else {
                continue;
            };
            let facts = facts_of(&group.key, first_match, &source_folders);
            if is_covered(&rules, &facts, &kinds, &aliases) {
                continue;
            }
            let Some(asked) = model_state else {
                continue;
            };
            let Some((target_id, material)) = materials.get(best) else {
                continue;
            };
            let docs = docs_of(&matching, best);
            let pattern = match model_pattern(asked, material, &docs) {
                Ok(Some(pattern)) => {
                    result.model = ModelNote::Used;
                    pattern
                }
                Ok(None) => {
                    result.model = ModelNote::Used;
                    continue;
                }
                Err(error) => {
                    result.model = ModelNote::Failed(error.to_string());
                    model_state = None;
                    continue;
                }
            };
            let name = rule_name(&group.display, material, &docs, &kinds);
            let conditions = RuleConditions::all_of(vec![
                Condition::new(ConditionKind::MailFrom, &group.key.sender),
                Condition::new(ConditionKind::Account, &group.key.account),
            ]);
            let rule = candidate(target_id, &name, conditions, &pattern);
            let Some(example) = first_rendered(material, &rule, &docs, &facts) else {
                continue;
            };
            let mut spec = RuleSpec {
                confirmed: false,
                ..rule.spec
            };
            // The word is of the mail, not of the filed documents the example is rendered from.
            if matching.len() * 100 < filed.len() * MIN_SHARE_IN_GROUP_PERCENT {
                if let Some(word) = text_word(access, asked, &group, &filed, &matching) {
                    spec.conditions
                        .list
                        .push(Condition::new(ConditionKind::Substring, &word));
                }
            }
            result.fresh.push(MailSuggestion {
                sender_name: group.display.clone(),
                name,
                target: target_id.clone(),
                spec,
                move_to_folder: move_target(&matching, &source_folders),
                example: Some(example),
                filed_in: folders_of(material, &docs),
                matching: count_of(matching.len()),
                total: count_of(filed.len()),
                examples: matching
                    .iter()
                    .take(EXAMPLES_SHOWN)
                    .map(|entry| example_of(entry.mail))
                    .collect(),
                misfits: filed
                    .iter()
                    .filter(|entry| !matching.iter().any(|hit| hit.mail.id == entry.mail.id))
                    .take(MISFITS_SHOWN)
                    .map(|entry| MailMisfit {
                        mail: example_of(entry.mail),
                        reason: if by_mail.contains_key(&entry.mail.id) {
                            MisfitReason::NotFiled
                        } else {
                            MisfitReason::NoAttachment
                        },
                    })
                    .collect(),
                key: group.key,
            });
        }
    }
    result.fresh.sort_by(|left, right| {
        left.key
            .account
            .cmp(&right.key.account)
            .then_with(|| (left.matching * right.total).cmp(&(right.matching * left.total)))
            .then_with(|| left.name.cmp(&right.name))
    });
    note_learning(access, &accounts, &result, now)?;
    Ok(result)
}

/// For a sender whose mails do not all lie the same way: a word of the text that the matching
/// mails have and the others mostly lack, as the model names it. The word is checked against the
/// mails here; one that does not make the rule sure enough is dropped, as is a failed answer
/// (the rule is then offered without it).
fn text_word(
    access: &SortingAccess,
    model: &dyn ChatModel,
    group: &SenderGroup<'_>,
    filed: &[Filed<'_>],
    matching: &[&Filed<'_>],
) -> Option<String> {
    let texts: Vec<(DocumentId, String, bool)> = access
        .with_index(|index| {
            let mut found = Vec::new();
            for entry in filed {
                let body = index.document_text(entry.mail.id).map_err(text)?;
                let fits = matching.iter().any(|hit| hit.mail.id == entry.mail.id);
                found.push((
                    entry.mail.id,
                    format!("{}\n{}", entry.mail.subject, body.unwrap_or_default()),
                    fits,
                ));
            }
            Ok(found)
        })
        .ok()?;
    let sample = |fits: bool| -> Vec<MailSample> {
        texts
            .iter()
            .zip(filed)
            .filter(|((_, _, is_fitting), _)| *is_fitting == fits)
            .map(|((_, body, _), entry)| MailSample {
                subject: entry.mail.subject.clone(),
                text: body.clone(),
            })
            .collect()
    };
    let word = model
        .propose_mail_condition(&MailConditionRequest {
            sender: group.display.clone(),
            fitting: sample(true),
            others: sample(false),
        })
        .ok()??;
    let needle = word.to_lowercase();
    let has = |body: &str| body.to_lowercase().contains(&needle);
    let fitting_with = texts
        .iter()
        .filter(|(_, body, fits)| *fits && has(body))
        .count();
    let others_with = texts
        .iter()
        .filter(|(_, body, fits)| !*fits && has(body))
        .count();
    (fitting_with >= MIN_MAILS
        && fitting_with * 100 >= (fitting_with + others_with) * MIN_SHARE_IN_GROUP_PERCENT)
        .then_some(word)
}

/// Remembers for each account how many suggestions wait, for the Accounts page.
fn note_learning(
    access: &SortingAccess,
    accounts: &[String],
    result: &MailSuggestions,
    now: DateTime<Utc>,
) -> Result<(), SuggestError> {
    let _work = access.index_work.begin();
    access
        .with_index(|index| {
            for account in accounts {
                let fresh = result
                    .fresh
                    .iter()
                    .filter(|suggestion| suggestion.key.account == *account)
                    .count();
                index
                    .note_mail_learning(account, count_of(fresh), now)
                    .map_err(text)?;
            }
            Ok(())
        })
        .map_err(SuggestError::Index)
}

fn count_of(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn accounts_of(sources: &[MailSortSource]) -> Vec<String> {
    let mut accounts: Vec<String> = Vec::new();
    for source in sources {
        if !accounts.contains(&source.account) {
            accounts.push(source.account.clone());
        }
    }
    accounts
}

/// The lower-cased address of a sender header and the name it is written
/// with; the address stands for the name when there is none.
pub fn sender_parts(raw: &str) -> (String, String) {
    let header = raw.trim();
    let (written_name, written_address) = match (header.rfind('<'), header.rfind('>')) {
        (Some(open), Some(close)) if open < close => (
            header.get(..open).unwrap_or_default(),
            header.get(open + 1..close).unwrap_or_default(),
        ),
        _ => ("", header),
    };
    let address = written_address.trim().to_lowercase();
    let name = written_name.trim().trim_matches('"').trim();
    let display = if name.is_empty() {
        address.clone()
    } else {
        name.to_owned()
    };
    (address, display)
}

fn sender_groups<'a>(account: &str, mails: &'a [SuggestionMail]) -> Vec<SenderGroup<'a>> {
    let mut groups: BTreeMap<String, SenderGroup<'a>> = BTreeMap::new();
    for mail in mails {
        let (address, display) = sender_parts(&mail.sender);
        if address.is_empty() {
            continue;
        }
        groups
            .entry(address.clone())
            .or_insert_with(|| SenderGroup {
                key: MailSuggestionKey {
                    account: account.to_owned(),
                    sender: address,
                },
                display,
                mails: Vec::new(),
            })
            .mails
            .push(mail);
    }
    groups.into_values().collect()
}

/// The target most of the mails of the group are filed into, when that is
/// enough mails and at least half of the sender's.
fn best_target(filed: &[Filed<'_>], targets: usize) -> Option<usize> {
    let (best, count) = (0..targets)
        .map(|target| {
            let count = filed
                .iter()
                .filter(|entry| entry.documents.iter().any(|(at, _, _)| *at == target))
                .count();
            (target, count)
        })
        .max_by_key(|(target, count)| (*count, std::cmp::Reverse(*target)))?;
    (count >= MIN_MAILS && count * 100 >= filed.len() * MIN_SHARE_TO_LIST_PERCENT).then_some(best)
}

fn facts_of(key: &MailSuggestionKey, entry: &Filed<'_>, source_folders: &[&str]) -> MailFacts {
    MailFacts {
        account: key.account.clone(),
        folder: entry
            .mail
            .folders
            .iter()
            .find(|folder| source_folders.contains(&folder.as_str()))
            .or_else(|| entry.mail.folders.first())
            .cloned()
            .unwrap_or_default(),
        from: entry.mail.sender.clone(),
        subject: entry.mail.subject.clone(),
        attachment_name: entry.documents.first().map(|(_, _, name)| name.clone()),
    }
}

/// Whether a rule that exists already takes this sender's mail.
fn is_covered(rules: &[Rule], facts: &MailFacts, kinds: &Kinds, aliases: &SenderAliases) -> bool {
    let fields = DocumentFields::default();
    let input = PlanInput {
        text: "",
        fields: &fields,
        path: None,
        mail: Some(facts),
        location: None,
        sender_aliases: aliases,
        manual_fields: &[],
        kinds,
    };
    match ncrs_intake::plan(rules, &input) {
        Planning::Plan(_) => true,
        Planning::Review { rule, .. } => rule.is_some(),
    }
}

/// The documents of `target` the matching mails' attachments are, once each.
fn docs_of(matching: &[&Filed<'_>], target: usize) -> Vec<usize> {
    let mut docs: Vec<usize> = Vec::new();
    for (at, doc, _) in matching.iter().flat_map(|entry| &entry.documents) {
        if *at == target && !docs.contains(doc) {
            docs.push(*doc);
        }
    }
    docs
}

/// "Amazon.de Rechnung": the sender and, when the documents agree on one,
/// their kind.
fn rule_name(display: &str, material: &Material, docs: &[usize], kinds: &Kinds) -> String {
    let mut counted: BTreeMap<&str, usize> = BTreeMap::new();
    for doc in docs.iter().filter_map(|at| material.docs.get(*at)) {
        if let Some(kind) = doc.fields.kind.as_deref().filter(|kind| !kind.is_empty()) {
            *counted.entry(kind).or_default() += 1;
        }
    }
    match counted.into_iter().max_by_key(|(_, count)| *count) {
        Some((kind, _)) => {
            let word = kinds.kind_word(kind);
            if letters_of(display).contains(&letters_of(&word)) {
                display.to_owned()
            } else {
                format!("{display} {word}")
            }
        }
        None => display.to_owned(),
    }
}

/// Lower-cased letters and digits only, so "Amazon.de" and "Amazonde" compare equal.
fn letters_of(text: &str) -> String {
    text.chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The path the rule gives the first document it files, which every document
/// of the group must get a path from: otherwise the rule does not fit them.
fn first_rendered(
    material: &Material,
    rule: &Rule,
    docs: &[usize],
    facts: &MailFacts,
) -> Option<String> {
    let rules = std::slice::from_ref(rule);
    let mut example = None;
    let mut rendered: usize = 0;
    for doc in docs.iter().filter_map(|at| material.docs.get(*at)) {
        let mail = MailFacts {
            attachment_name: doc
                .relative
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            ..facts.clone()
        };
        if let Decision::File(place) = material.decide_of_mail(doc, rules, &mail) {
            rendered += 1;
            example.get_or_insert_with(|| slashed(&place.relative));
        }
    }
    (rendered * 100 >= docs.len() * MIN_SHARE_IN_GROUP_PERCENT)
        .then_some(example)
        .flatten()
}

/// The folders below the target the documents lie in, most used first.
fn folders_of(material: &Material, docs: &[usize]) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for doc in docs.iter().filter_map(|at| material.docs.get(*at)) {
        let folder = doc.relative.parent().map(slashed).unwrap_or_default();
        *counts.entry(folder).or_default() += 1;
    }
    let mut counted: Vec<(String, usize)> = counts.into_iter().collect();
    counted.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    counted
        .into_iter()
        .take(FOLDERS_SHOWN)
        .map(|(folder, _)| folder)
        .collect()
}

/// The folder nearly all matching mails lie in now, when it is not the folder
/// the sources read: the rule then moves the mail there.
fn move_target(matching: &[&Filed<'_>], source_folders: &[&str]) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in matching {
        for folder in &entry.mail.folders {
            *counts.entry(folder.as_str()).or_default() += 1;
        }
    }
    let (folder, count) = counts
        .into_iter()
        .max_by_key(|(folder, count)| (*count, std::cmp::Reverse(*folder)))?;
    (!source_folders.contains(&folder)
        && count * 100 >= matching.len() * MIN_SHARE_IN_GROUP_PERCENT)
        .then(|| folder.to_owned())
}

fn example_of(mail: &SuggestionMail) -> MailExample {
    MailExample {
        sent_at: mail.sent_at.map(|sent| sent.date_naive()),
        subject: mail.subject.clone(),
        folder: mail.folders.first().cloned().unwrap_or_default(),
    }
}
