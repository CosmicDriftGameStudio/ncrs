//! What a run over a mail source would do. Nothing is fetched or moved here:
//! the index holds the headers, the text and the hash of every attachment.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ncrs_fs::search::PathFilter;
use ncrs_index::{
    ContentHash, DocumentFields, DocumentId, FieldOrigins, Index, KindCatalog, Kinds, MailFacts,
    MailInFolder, ReviewReason, Rule, RuleId, RuleMail, RuleSpec, RuleStage, SenderAliases,
    TargetId,
};
use ncrs_intake::{
    decide_mail, detect_fields, hash_path, Decision, LocationTransfer, MailSortSource, OnNoText,
    OnSeveralTargets, OwnNames, PlanInput, Planning, SortSource, SortTarget, Subject, TargetRules,
    TextState, Words,
};

use super::{AttachmentRow, MailPlan, MailPlanRow, MailRunAttachment, MailRunEntry};
use crate::sorting::access::{text, SortingAccess};
use crate::sorting::plan_run::{PlanError, RowPlace, RowState, Taken};
use crate::sorting::read_unknown::ReadProblem;
use crate::sorting::run::RunPlace;

/// The folder the attachment names are compared below: the globs of a source
/// are written for paths.
const NAMES_ROOT: &str = "attachments";

pub fn plan_mail(access: &SortingAccess, source: &MailSortSource) -> Result<MailPlan, PlanError> {
    plan_mail_with(access, source, None).map(|(plan, _)| plan)
}

/// A rule that is not stored: planned in the place of `replaces`, or appended to the rules of
/// `target`, enabled and confirmed.
#[derive(Debug, Clone, PartialEq)]
pub struct MailCandidate {
    pub target: TargetId,
    pub replaces: Option<RuleId>,
    pub spec: RuleSpec,
}

/// [`plan_mail`] with a candidate rule among the stored ones; the id it has in the plan, when
/// the source files into its target.
pub fn plan_mail_with(
    access: &SortingAccess,
    source: &MailSortSource,
    candidate: Option<&MailCandidate>,
) -> Result<(MailPlan, Option<RuleId>), PlanError> {
    let _work = access.index_work.begin();
    let filter = PathFilter::new(
        PathBuf::from(NAMES_ROOT),
        &source.include,
        &source.exclude,
        false,
    )
    .map_err(|err| PlanError::Filter(text(err)))?;
    let mut decider = Decider::new(access, source)?;
    let candidate_id = candidate.and_then(|tried| decider.put_candidate(tried));
    let mails = access
        .with_index(|index| {
            let mut found = index
                .mails_in(&source.account, &source.folder)
                .map_err(text)?;
            found.retain(|mail| mail.header.gone_since.is_none());
            found.sort_by(newest_first);
            Ok(found)
        })
        .map_err(PlanError::Index)?;
    let mut rows = Vec::with_capacity(mails.len());
    for mail in mails {
        rows.push(decider.row(mail, &filter).map_err(PlanError::Index)?);
    }
    decider.settle_names(&mut rows);
    let plan = MailPlan {
        source: source.clone(),
        waiting: access.waiting(&source.targets),
        rows,
    };
    Ok((plan, candidate_id))
}

fn has_flag(flags: &str, flag: &str) -> bool {
    flags.split_whitespace().any(|set| set == flag)
}

fn newest_first(left: &MailInFolder, right: &MailInFolder) -> Ordering {
    right
        .header
        .sent_at
        .cmp(&left.header.sent_at)
        .then(right.place.uid.cmp(&left.place.uid))
}

/// The rows the user need not look at: the rule runs by itself, and every
/// attachment is filed to one place (or is there already), or the mail has none
/// and the rule only moves it. What is uncertain stays for the plan.
pub fn automatic_entries(plan: &MailPlan) -> Vec<MailRunEntry> {
    plan.rows
        .iter()
        .filter_map(|row| {
            let rule = row.rule?;
            if row.rule_mail.stage != RuleStage::Automatic {
                return None;
            }
            let mut attachments = Vec::new();
            for attachment in &row.attachments {
                match &attachment.state {
                    // The stage checked above is the stage of this rule only.
                    RowState::Place(place) if place.rule != rule => return None,
                    RowState::Place(place) => attachments.push(MailRunAttachment {
                        document: attachment.document,
                        part: attachment.part.clone(),
                        hash: attachment.hash,
                        places: vec![RunPlace::from(place)],
                        on_taken: None,
                    }),
                    RowState::AlreadyThere { .. } => {}
                    _ => return None,
                }
            }
            let moves = row.rule_mail.move_to_folder.is_some();
            if attachments.is_empty() && !moves {
                return None;
            }
            Some(MailRunEntry {
                mail: row.mail,
                place: row.place.clone(),
                rule: Some(rule),
                changed: false,
                attachments,
                move_to_folder: row.rule_mail.move_to_folder.clone(),
            })
        })
        .collect()
}

/// What the index knows about one attachment of a mail.
struct Material {
    document: DocumentId,
    part: String,
    file_name: String,
    hash: Option<ContentHash>,
    text: Option<String>,
    origins: FieldOrigins,
    /// Where the same bytes lie already.
    known_at: Vec<PathBuf>,
}

struct Decider<'a> {
    access: &'a SortingAccess,
    source: &'a MailSortSource,
    /// What `decide_mail` takes of a source: only its targets count.
    decided_source: SortSource,
    targets: Vec<SortTarget>,
    /// One list per target.
    rules: Vec<Vec<Rule>>,
    kinds: Kinds,
    catalog: Arc<KindCatalog>,
    sender_aliases: SenderAliases,
}

impl<'a> Decider<'a> {
    fn new(access: &'a SortingAccess, source: &'a MailSortSource) -> Result<Self, PlanError> {
        let targets: Vec<SortTarget> = source
            .targets
            .iter()
            .filter_map(|id| access.target(id))
            .collect();
        let (rules, kinds, catalog, sender_aliases) = access
            .with_index(|index| {
                let rules = targets
                    .iter()
                    .map(|target| index.rules_of(&target.id).map_err(text))
                    .collect::<Result<Vec<_>, _>>()?;
                let aliases = index.confirmed_sender_aliases().map_err(text)?;
                Ok((
                    rules,
                    access.kinds(index),
                    Arc::clone(index.kinds()),
                    aliases,
                ))
            })
            .map_err(PlanError::Index)?;
        Ok(Self {
            access,
            source,
            decided_source: SortSource {
                path: PathBuf::new(),
                include: String::new(),
                exclude: String::new(),
                targets: source.targets.clone(),
                watch: source.watch,
                transfer: LocationTransfer::Copy,
                no_text: OnNoText::Ask,
                several: OnSeveralTargets::Ask,
                own_volume: None,
            },
            targets,
            rules,
            kinds,
            catalog,
            sender_aliases,
        })
    }

    fn put_candidate(&mut self, candidate: &MailCandidate) -> Option<RuleId> {
        let at = self
            .targets
            .iter()
            .position(|target| target.id == candidate.target)?;
        let stored = self.rules.get_mut(at)?;
        let spec = RuleSpec {
            confirmed: true,
            enabled: true,
            ..candidate.spec.clone()
        };
        let (mut rules, id) = crate::rules_work::with_candidate(stored, candidate.replaces, spec);
        for rule in &mut rules {
            if rule.id == id {
                rule.target = candidate.target.clone();
            }
        }
        *stored = rules;
        Some(id)
    }

    fn row(&self, mail: MailInFolder, filter: &PathFilter) -> Result<MailPlanRow, String> {
        let (mail_text, materials) = self
            .access
            .with_index(|index| load_material(index, mail.header.id))?;
        let facts = MailFacts {
            account: self.source.account.clone(),
            folder: self.source.folder.clone(),
            from: mail.header.sender.clone(),
            subject: mail.header.subject.clone(),
            attachment_name: None,
        };
        let attachments: Vec<AttachmentRow> = materials
            .into_iter()
            .filter(|material| admits(filter, &material.file_name))
            .map(|material| self.attachment(&facts, material))
            .collect();
        let rule = match attachments.iter().find_map(|row| match &row.state {
            RowState::Place(place) => Some(place.rule),
            _ => None,
        }) {
            Some(found) => Some(found),
            None => self.rule_of_text(&facts, mail_text.as_deref().unwrap_or_default()),
        };
        let rule_mail = match rule {
            Some(id) => self
                .access
                .with_index(|index| index.rule_mail(id).map_err(text))?,
            None => RuleMail::default(),
        };
        Ok(MailPlanRow {
            mail: mail.header.id,
            place: mail.place,
            facts,
            sent_at: mail.header.sent_at,
            unread: !has_flag(&mail.header.flags, "\\Seen"),
            answered: has_flag(&mail.header.flags, "\\Answered"),
            rule,
            rule_mail,
            attachments,
        })
    }

    fn attachment(&self, mail: &MailFacts, material: Material) -> AttachmentRow {
        let Some(hash) = material.hash else {
            return AttachmentRow {
                document: material.document,
                part: material.part,
                file_name: material.file_name,
                hash: ContentHash([0; 32]),
                state: RowState::NotRead(ReadProblem::Unknown),
            };
        };
        let state = self.state(mail, &material, hash);
        AttachmentRow {
            document: material.document,
            part: material.part,
            file_name: material.file_name,
            hash,
            state,
        }
    }

    fn state(&self, mail: &MailFacts, material: &Material, hash: ContentHash) -> RowState {
        let Some(body) = material.text.as_deref() else {
            return RowState::NotRead(ReadProblem::Unknown);
        };
        let facts = MailFacts {
            attachment_name: Some(material.file_name.clone()),
            ..mail.clone()
        };
        let detected = detect_fields(
            body,
            &DocumentFields::default(),
            &self.sender_aliases,
            &OwnNames {
                names: &self.access.own.names,
                ibans: &self.access.own.ibans,
                tax_ids: &self.access.own.tax_ids,
            },
            &self.catalog,
        );
        let fields = detected.fill(&DocumentFields::default());
        let name = Path::new(&material.file_name);
        let manual = material.origins.manual_fields();
        let subject = Subject {
            relative: name,
            extension: name.extension().and_then(std::ffi::OsStr::to_str),
            text: if body.trim().is_empty() {
                TextState::Empty
            } else {
                TextState::Text(body)
            },
            fields: &fields,
            origins: &material.origins,
            manual: &manual,
            known_at: &material.known_at,
        };
        let target_rules: Vec<TargetRules<'_>> = self
            .targets
            .iter()
            .zip(&self.rules)
            .map(|(target, rules)| TargetRules { target, rules })
            .collect();
        let words = Words {
            kinds: &self.kinds,
            sender_aliases: &self.sender_aliases,
        };
        match decide_mail(
            &subject,
            &self.decided_source,
            &target_rules,
            &words,
            &facts,
        ) {
            Decision::File(place) => self.placed(place, hash),
            Decision::Several(places) => self.several(places, hash),
            Decision::NoRule => RowState::NoRule,
            Decision::NoText => RowState::NoText,
            Decision::NotRead => RowState::NotRead(ReadProblem::Unknown),
            Decision::MissingValue {
                target,
                rule,
                field,
            } => RowState::MissingValue {
                target,
                rule,
                field,
            },
            Decision::BadName { target, rule } => RowState::BadName { target, rule },
            Decision::AlreadyThere { target, path } => RowState::AlreadyThere { target, path },
        }
    }

    /// The rule the text of the mail itself matches; it has no place on disk.
    fn rule_of_text(&self, facts: &MailFacts, body: &str) -> Option<RuleId> {
        let fields = DocumentFields::default();
        let input = PlanInput {
            text: body,
            fields: &fields,
            path: None,
            mail: Some(facts),
            location: None,
            sender_aliases: &self.sender_aliases,
            manual_fields: &[],
            kinds: &self.kinds,
        };
        self.rules
            .iter()
            .find_map(|rules| match ncrs_intake::plan(rules, &input) {
                Planning::Plan(filing) => Some(filing.rule),
                Planning::Review {
                    reason: ReviewReason::UnconfirmedRule | ReviewReason::NoMatchingRule,
                    ..
                } => None,
                Planning::Review { rule, .. } => rule,
            })
    }

    fn placed(&self, place: RowPlace, hash: ContentHash) -> RowState {
        let Some(to) = self.absolute(&place) else {
            return RowState::NoRule;
        };
        match spot(&to, hash) {
            Spot::Free => RowState::Place(place),
            Spot::Same => RowState::AlreadyThere {
                target: place.target,
                path: to,
            },
            Spot::Other => RowState::NameTaken {
                place,
                by: Taken::OnDisk,
            },
        }
    }

    /// One taken place leaves the whole attachment to the user, as a run would
    /// only half file it.
    fn several(&self, places: Vec<RowPlace>, hash: ContentHash) -> RowState {
        let mut there = None;
        let mut open = Vec::new();
        for place in places {
            let Some(to) = self.absolute(&place) else {
                continue;
            };
            match spot(&to, hash) {
                Spot::Free => open.push(place),
                Spot::Same => there = Some((place.target, to)),
                Spot::Other => {
                    return RowState::NameTaken {
                        place,
                        by: Taken::OnDisk,
                    }
                }
            }
        }
        match (open.len(), there) {
            (0, Some((target, path))) => RowState::AlreadyThere { target, path },
            (0, None) => RowState::NoRule,
            (1, _) => open.pop().map_or(RowState::NoRule, RowState::Place),
            _ => RowState::Several(open),
        }
    }

    fn absolute(&self, place: &RowPlace) -> Option<PathBuf> {
        let target = self
            .targets
            .iter()
            .find(|target| target.id == place.target)?;
        Some(target.path.join(&place.relative))
    }

    /// The first attachment in the plan, newest mail first, gets a name two
    /// want; the same bytes under the same name are filed once.
    fn settle_names(&self, rows: &mut [MailPlanRow]) {
        let mut taken: HashMap<String, ContentHash> = HashMap::new();
        for attachment in rows.iter_mut().flat_map(|row| row.attachments.iter_mut()) {
            let places: Vec<RowPlace> = match &attachment.state {
                RowState::Place(place) => vec![place.clone()],
                RowState::Several(places) => places.clone(),
                _ => continue,
            };
            let keyed: Vec<(RowPlace, String, PathBuf)> = places
                .into_iter()
                .filter_map(|place| {
                    let to = self.absolute(&place)?;
                    let key = to.to_string_lossy().to_lowercase();
                    Some((place, key, to))
                })
                .collect();
            let clash = keyed
                .iter()
                .find(|(_, key, _)| taken.contains_key(key))
                .map(|(place, key, to)| (place.clone(), taken.get(key).copied(), to.clone()));
            match clash {
                Some((place, Some(held), to)) if held == attachment.hash => {
                    attachment.state = RowState::AlreadyThere {
                        target: place.target,
                        path: to,
                    };
                }
                Some((place, _, _)) => {
                    attachment.state = RowState::NameTaken {
                        place,
                        by: Taken::InPlan,
                    };
                }
                None => {
                    for (_, key, _) in keyed {
                        taken.insert(key, attachment.hash);
                    }
                }
            }
        }
    }
}

fn admits(filter: &PathFilter, file_name: &str) -> bool {
    let name = file_name.replace(['/', '\\'], "_");
    filter.admits_file(&Path::new(NAMES_ROOT).join(name))
}

fn load_material(
    index: &Index,
    mail: DocumentId,
) -> Result<(Option<String>, Vec<Material>), String> {
    let mail_text = index.document_text(mail).map_err(text)?;
    let mut materials = Vec::new();
    for info in index.attachments_of(mail).map_err(text)? {
        let hash = index.attachment_hash(info.document).map_err(text)?;
        let mut known_at = index.duplicate_paths(info.document).map_err(text)?;
        if let Some(file) = match &hash {
            Some(found) => index.document_by_hash(found).map_err(text)?,
            None => None,
        } {
            known_at.extend(index.duplicate_paths(file.id).map_err(text)?);
            known_at.push(file.path);
        }
        known_at.retain(|place| place.exists());
        materials.push(Material {
            document: info.document,
            part: info.part,
            file_name: info.file_name,
            hash,
            text: index.document_text(info.document).map_err(text)?,
            origins: index.field_origins(info.document).map_err(text)?,
            known_at,
        });
    }
    Ok((mail_text, materials))
}

/// What lies at the place an attachment would go to.
enum Spot {
    Free,
    /// A file with the same content.
    Same,
    Other,
}

fn spot(to: &Path, hash: ContentHash) -> Spot {
    match std::fs::symlink_metadata(to) {
        // Anything else than "not there" cannot be told free.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Spot::Free,
        Err(_) => Spot::Other,
        Ok(_) => match hash_path(to) {
            Ok(there) if there == hash => Spot::Same,
            _ => Spot::Other,
        },
    }
}
