//! Rules suggested from past mail: of the senders whose attachments were
//! filed into a target before, the ones nearly all of whose mails ended up in
//! the same target become a rule "mail from this sender in this account goes
//! there". The model writes the pattern from the paths of the filed
//! attachments; there is no stage without it. Nothing is saved before
//! `adopt_mail_suggestions`, and every rule starts "with OK".

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicBool;

use chrono::{DateTime, NaiveDate, Utc};
use ncrs_ai::{ChatModel, MailConditionRequest, MailSample};
use ncrs_index::{
    Condition, ConditionKind, ContentHash, DocumentId, MailAttachmentHash, MailFacts,
    MailSuggestionKey, MailSuggestionRecord, MailSuggestionState, Rule, RuleConditions, RuleSpec,
    SuggestionMail, TargetId,
};
use ncrs_intake::{rule_of_mail, MailSortSource};

use super::access::SortingAccess;
use super::error::SortError;
use super::suggest::{Asked, ModelNote};
use super::suggest_material::{
    candidate, go_on, load, slashed, Doc, Home, Material, MIN_SHARE_IN_GROUP_PERCENT,
};
use super::suggest_scheme::{count_of, model_pattern};
use super::RowState;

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

#[derive(Debug, Clone, PartialEq)]
pub struct MailSuggestions {
    pub fresh: Vec<MailSuggestion>,
    pub taken: Vec<MailSuggestionRecord>,
    pub dismissed: Vec<MailSuggestionRecord>,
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

impl Filed<'_> {
    fn is_in(&self, target: usize) -> bool {
        self.documents.iter().any(|(at, ..)| *at == target)
    }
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
) -> Result<MailSuggestions, SortError> {
    let mut accounts: Vec<String> = Vec::new();
    let mut materials: Vec<Material> = Vec::new();
    for source in all_sources {
        if learning_off.contains(&source.account) {
            continue;
        }
        if !accounts.contains(&source.account) {
            accounts.push(source.account.clone());
        }
        for id in &source.targets {
            let is_loaded = materials.iter().any(|material| material.target.id == *id);
            if !is_loaded && access.target(id).is_some() {
                materials.push(load(access, id, stop)?);
            }
        }
    }
    let (read, rules, mut records) = access.with_index(|index| {
        let mut read = Vec::new();
        for account in &accounts {
            let mails = index.suggestion_mails(account)?;
            read.push((mails, index.suggestion_attachments(account)?));
        }
        let mut rules = index.rules()?;
        rules.retain(|rule| rule.spec.enabled && rule.spec.confirmed);
        Ok((read, rules, index.mail_suggestion_records()?))
    })?;

    let mut filed_hashes: HashMap<ContentHash, (usize, usize)> = HashMap::new();
    for (at, material) in materials.iter().enumerate() {
        for (doc_at, doc) in material.docs.iter().enumerate() {
            if doc.home == Home::Target {
                filed_hashes.entry(doc.hash).or_insert((at, doc_at));
            }
        }
    }
    let mut asked = Asked::new(model);
    let mut fresh = Vec::new();
    for (account, (mails, attachments)) in accounts.iter().zip(&read) {
        let mut by_mail: HashMap<DocumentId, Vec<&MailAttachmentHash>> = HashMap::new();
        for attachment in attachments {
            by_mail.entry(attachment.mail).or_default().push(attachment);
        }
        let look = Look {
            access,
            materials: &materials,
            rules: &rules,
            filed_hashes: &filed_hashes,
            by_mail,
            source_folders: all_sources
                .iter()
                .filter(|source| source.account == *account)
                .map(|source| source.folder.as_str())
                .collect(),
        };
        for group in sender_groups(account, mails) {
            go_on(stop)?;
            if !records.iter().any(|record| record.key == group.key) {
                fresh.extend(look.suggestion_of(group, &mut asked));
            }
        }
    }
    fresh.sort_by(|left, right| {
        left.key
            .account
            .cmp(&right.key.account)
            .then_with(|| (left.matching * right.total).cmp(&(right.matching * left.total)))
            .then_with(|| left.name.cmp(&right.name))
    });
    // How many suggestions wait, for the Accounts page.
    let _work = access.index_work.begin();
    access.with_index(|index| {
        for account in &accounts {
            let of_account = fresh.iter().filter(|found| found.key.account == *account);
            index.note_mail_learning(account, count_of(of_account.count()), now)?;
        }
        Ok(())
    })?;
    records.retain(|record| accounts.contains(&record.key.account));
    let decided = |state| {
        let decided = records.iter().filter(|record| record.state == state);
        decided.cloned().collect()
    };
    let all_mails = read.iter().flat_map(|(mails, _)| mails);
    Ok(MailSuggestions {
        fresh,
        taken: decided(MailSuggestionState::Taken),
        dismissed: decided(MailSuggestionState::Dismissed),
        accounts: accounts.len(),
        mails_read: all_mails.clone().count(),
        learned_since: all_mails
            .filter_map(|mail| mail.sent_at)
            .min()
            .map(|oldest| oldest.date_naive()),
        rules_existing: rules.len(),
        model: asked.note,
    })
}

/// What is known about the mail of one account.
struct Look<'a> {
    access: &'a SortingAccess,
    materials: &'a [Material],
    rules: &'a [Rule],
    /// Target and document of every content that is filed.
    filed_hashes: &'a HashMap<ContentHash, (usize, usize)>,
    by_mail: HashMap<DocumentId, Vec<&'a MailAttachmentHash>>,
    source_folders: Vec<&'a str>,
}

impl Look<'_> {
    fn suggestion_of(
        &self,
        group: SenderGroup<'_>,
        asked: &mut Asked<'_>,
    ) -> Option<MailSuggestion> {
        let entries = group.mails.iter().map(|&mail| Filed {
            mail,
            documents: self
                .by_mail
                .get(&mail.id)
                .into_iter()
                .flatten()
                .filter_map(|attachment| {
                    let (target, doc) = self.filed_hashes.get(&attachment.hash)?;
                    Some((*target, *doc, attachment.file_name.clone()))
                })
                .collect(),
        });
        let filed: Vec<Filed<'_>> = entries.collect();
        let total = filed.len();
        let best = best_target(&filed, self.materials.len())?;
        let material = self.materials.get(best)?;
        let (matching, others): (Vec<_>, Vec<_>) =
            filed.into_iter().partition(|entry| entry.is_in(best));
        let facts = facts_of(&group.key, matching.first()?, &self.source_folders);
        // A rule that exists already takes this sender's mail.
        if rule_of_mail(self.rules, &facts, "", &material.words).is_some() {
            return None;
        }
        let docs = docs_of(&matching, best);
        let pattern = asked.ask(|model| model_pattern(model, material, &docs))?;
        let name = rule_name(&group.display, material, &docs);
        let conditions = RuleConditions::all_of(vec![
            Condition::new(ConditionKind::MailFrom, &group.key.sender),
            Condition::new(ConditionKind::Account, &group.key.account),
        ]);
        let rule = candidate(&material.target.id, &name, conditions, &pattern);
        let example = first_rendered(material, &rule, &docs, &facts)?;
        let mut spec = RuleSpec {
            confirmed: false,
            ..rule.spec
        };
        // The word is of the mail, not of the filed documents the example is rendered from.
        if matching.len() * 100 < total * MIN_SHARE_IN_GROUP_PERCENT {
            let proposed = text_word(
                self.access,
                asked.model?,
                &group.display,
                &matching,
                &others,
            );
            let condition = proposed.map(|word| Condition::new(ConditionKind::Substring, &word));
            spec.conditions.list.extend(condition);
        }
        Some(MailSuggestion {
            sender_name: group.display,
            name,
            target: material.target.id.clone(),
            spec,
            move_to_folder: move_target(&matching, &self.source_folders),
            example: Some(example),
            filed_in: folders_of(material, &docs),
            matching: count_of(matching.len()),
            total: count_of(total),
            examples: matching
                .iter()
                .take(EXAMPLES_SHOWN)
                .map(|entry| example_of(entry.mail))
                .collect(),
            misfits: others
                .iter()
                .take(MISFITS_SHOWN)
                .map(|entry| MailMisfit {
                    mail: example_of(entry.mail),
                    reason: if self.by_mail.contains_key(&entry.mail.id) {
                        MisfitReason::NotFiled
                    } else {
                        MisfitReason::NoAttachment
                    },
                })
                .collect(),
            key: group.key,
        })
    }
}

/// For a sender whose mails do not all lie the same way: a word of the text that the matching
/// mails have and the others mostly lack, as the model names it. The word is checked against the
/// mails here; one that does not make the rule sure enough is dropped, as is a failed answer
/// (the rule is then offered without it).
fn text_word(
    access: &SortingAccess,
    model: &dyn ChatModel,
    sender: &str,
    matching: &[Filed<'_>],
    others: &[Filed<'_>],
) -> Option<String> {
    let samples = |entries: &[Filed<'_>]| {
        access.with_index(|index| {
            let mut samples = Vec::new();
            for Filed { mail, .. } in entries {
                let body = index.document_text(mail.id)?.unwrap_or_default();
                samples.push(MailSample {
                    subject: mail.subject.clone(),
                    text: format!("{}\n{body}", mail.subject),
                });
            }
            Ok(samples)
        })
    };
    let request = MailConditionRequest {
        sender: sender.to_owned(),
        fitting: samples(matching).ok()?,
        others: samples(others).ok()?,
    };
    let word = model.propose_mail_condition(&request).ok()??;
    let needle = word.to_lowercase();
    let with_word = |searched: &[MailSample]| {
        let has = |sample: &&MailSample| sample.text.to_lowercase().contains(&needle);
        searched.iter().filter(has).count()
    };
    let (fitting, other) = (with_word(&request.fitting), with_word(&request.others));
    (fitting >= MIN_MAILS && fitting * 100 >= (fitting + other) * MIN_SHARE_IN_GROUP_PERCENT)
        .then_some(word)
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
    let in_target = |target: usize| filed.iter().filter(|entry| entry.is_in(target)).count();
    let (count, Reverse(best)) = (0..targets)
        .map(|target| (in_target(target), Reverse(target)))
        .max()?;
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

/// The documents of `target` the matching mails' attachments are, once each.
fn docs_of(matching: &[Filed<'_>], target: usize) -> Vec<usize> {
    let mut docs: Vec<usize> = Vec::new();
    for (at, doc, _) in matching.iter().flat_map(|entry| &entry.documents) {
        if *at == target && !docs.contains(doc) {
            docs.push(*doc);
        }
    }
    docs
}

fn counted<K: Ord>(found: impl Iterator<Item = K>) -> BTreeMap<K, usize> {
    let mut counts = BTreeMap::new();
    for key in found {
        *counts.entry(key).or_default() += 1;
    }
    counts
}

/// "Amazon.de Rechnung": the sender and, when the documents agree on one,
/// their kind.
fn rule_name(display: &str, material: &Material, docs: &[usize]) -> String {
    let kinds = material
        .docs_at(docs)
        .filter_map(|doc| doc.fields.kind.as_deref())
        .filter(|kind| !kind.is_empty());
    let most_used = counted(kinds).into_iter().max_by_key(|(_, count)| *count);
    let kind_word = most_used.map(|(kind, _)| material.words.kinds.kind_word(kind));
    match kind_word.filter(|word| !letters_of(display).contains(&letters_of(word))) {
        Some(word) => format!("{display} {word}"),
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
    let paths = material.docs_at(docs).filter_map(|doc| {
        let file_name = doc.relative.file_name();
        let mail = MailFacts {
            attachment_name: file_name.map(|name| name.to_string_lossy().into_owned()),
            ..facts.clone()
        };
        match material.decide(doc, std::slice::from_ref(rule), Some(&mail)) {
            RowState::Place(place) => Some(slashed(&place.relative)),
            _ => None,
        }
    });
    let rendered: Vec<String> = paths.collect();
    let is_enough = rendered.len() * 100 >= docs.len() * MIN_SHARE_IN_GROUP_PERCENT;
    rendered.into_iter().next().filter(|_| is_enough)
}

/// The folders below the target the documents lie in, most used first.
fn folders_of(material: &Material, docs: &[usize]) -> Vec<String> {
    let folder_of = |doc: &Doc| doc.relative.parent().map(slashed).unwrap_or_default();
    let counts = counted(material.docs_at(docs).map(folder_of));
    let mut folders: Vec<(String, usize)> = counts.into_iter().collect();
    // In name order where the count is the same.
    folders.sort_by_key(|(_, count)| Reverse(*count));
    folders.truncate(FOLDERS_SHOWN);
    folders.into_iter().map(|(folder, _)| folder).collect()
}

/// The folder nearly all matching mails lie in now, when it is not the folder
/// the sources read: the rule then moves the mail there.
fn move_target(matching: &[Filed<'_>], source_folders: &[&str]) -> Option<String> {
    let folders = matching.iter().flat_map(|entry| &entry.mail.folders);
    let (folder, count) = counted(folders)
        .into_iter()
        .max_by_key(|(folder, count)| (*count, Reverse(*folder)))?;
    (!source_folders.contains(&folder.as_str())
        && count * 100 >= matching.len() * MIN_SHARE_IN_GROUP_PERCENT)
        .then(|| folder.clone())
}

fn example_of(mail: &SuggestionMail) -> MailExample {
    MailExample {
        sent_at: mail.sent_at.map(|sent| sent.date_naive()),
        subject: mail.subject.clone(),
        folder: mail.folders.first().cloned().unwrap_or_default(),
    }
}
