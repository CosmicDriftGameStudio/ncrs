//! What a run over a mail source would do. Nothing is fetched or moved here:
//! the index holds the headers, the text and the hash of every attachment.

use std::path::{Path, PathBuf};

use ncrs_fs::search::PathFilter;
use ncrs_index::{
    ContentHash, DocumentFields, DocumentId, FieldOrigins, Index, MailFacts, MailInFolder,
    ReviewReason, Rule, RuleId, RuleMail, RuleStage,
};
use ncrs_intake::{detect_fields, MailSortSource, PlanInput, Planning, Subject};

use super::{AttachmentRow, MailPlan, MailPlanRow, MailRunAttachment, MailRunEntry};
use crate::sorting::access::SortingAccess;
use crate::sorting::decider::{Candidate, Decider};
use crate::sorting::error::SortError;
use crate::sorting::run::RunPlace;
use crate::sorting::{ReadProblem, RowPlace, RowState};

/// The folder the attachment names are compared below: the globs of a source
/// are written for paths.
const NAMES_ROOT: &str = "attachments";

pub fn plan_mail(access: &SortingAccess, source: &MailSortSource) -> Result<MailPlan, SortError> {
    plan_mail_with(access, source, None).map(|(plan, _)| plan)
}

/// [`plan_mail`] with a rule that is not stored; the id it has in the plan,
/// when the source files into its target.
pub fn plan_mail_with(
    access: &SortingAccess,
    source: &MailSortSource,
    candidate: Option<Candidate<'_>>,
) -> Result<(MailPlan, Option<RuleId>), SortError> {
    let _work = access.index_work.begin();
    let root = PathBuf::from(NAMES_ROOT);
    let filter = PathFilter::new(root, &source.include, &source.exclude, false)?;
    let (decider, candidate_id) =
        Decider::new(access, (PathBuf::new(), false), &source.targets, candidate)?;
    let mut mails =
        access.with_index(|index| Ok(index.mails_in(&source.account, &source.folder)?))?;
    mails.retain(|mail| mail.header.gone_since.is_none());
    mails.sort_by_key(|mail| std::cmp::Reverse((mail.header.sent_at, mail.place.uid)));
    let mut rows = mails
        .into_iter()
        .map(|mail| row_of(access, source, &decider, &filter, mail))
        .collect::<Result<Vec<_>, _>>()?;
    let attachments = rows.iter_mut().flat_map(|row| &mut row.attachments);
    decider.settle_names(attachments.map(|found| (&mut found.state, Some(found.hash))));
    let plan = MailPlan {
        source: source.clone(),
        waiting: access.waiting(&source.targets),
        rows,
    };
    Ok((plan, candidate_id))
}

/// The rows the user need not look at: the rule runs by itself, and every
/// attachment is filed to one place (or is there already), or the mail has none
/// and the rule only moves it. What is uncertain stays for the plan.
pub fn automatic_entries(plan: &MailPlan) -> Vec<MailRunEntry> {
    let entry_of = |row: &MailPlanRow| {
        let rule = row.rule?;
        if row.rule_mail.stage != RuleStage::Automatic {
            return None;
        }
        let mut attachments = Vec::new();
        for attachment in &row.attachments {
            match &attachment.state {
                // The stage checked above is the stage of this rule only.
                RowState::Place(place) if place.rule == rule => {
                    attachments.push(MailRunAttachment::new(attachment, RunPlace::from(place)));
                }
                RowState::AlreadyThere { .. } => {}
                _ => return None,
            }
        }
        let move_to_folder = row.rule_mail.move_to_folder.clone();
        (!attachments.is_empty() || move_to_folder.is_some()).then(|| MailRunEntry {
            mail: row.mail,
            place: row.place.clone(),
            rule: Some(rule),
            changed: false,
            attachments,
            move_to_folder,
        })
    };
    plan.rows.iter().filter_map(entry_of).collect()
}

/// The place below its target that a move writes the attachment to.
pub(in crate::sorting::mail_sorting) fn written_place(state: &RowState) -> Option<&RowPlace> {
    match state {
        RowState::Place(place) | RowState::NameTaken { place, .. } => Some(place),
        _ => None,
    }
}

/// A file a move of the mail would write, or finds in the target already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    /// On disk, with the target folder in front.
    pub file: PathBuf,
    /// The same bytes lie there already; nothing is written.
    pub already_there: bool,
    /// The target the file lies in: its name and its folder.
    pub target_name: String,
    pub target_folder: PathBuf,
}

/// The files the move of a mail writes by its plan, in the order of its attachments.
pub fn planned_files<'r>(
    access: &SortingAccess,
    attachments: impl IntoIterator<Item = &'r AttachmentRow>,
) -> Vec<PlannedFile> {
    let planned = |attachment: &AttachmentRow| {
        let (target, there) = match &attachment.state {
            RowState::AlreadyThere { target, path } => (access.target(target)?, Some(path)),
            state => (access.target(&written_place(state)?.target)?, None),
        };
        Some(PlannedFile {
            file: match there {
                Some(path) => path.clone(),
                None => target
                    .path
                    .join(&written_place(&attachment.state)?.relative),
            },
            already_there: there.is_some(),
            target_name: target.name,
            target_folder: target.path,
        })
    };
    attachments.into_iter().filter_map(planned).collect()
}

fn row_of(
    access: &SortingAccess,
    source: &MailSortSource,
    decider: &Decider,
    filter: &PathFilter,
    mail: MailInFolder,
) -> Result<MailPlanRow, SortError> {
    let MailInFolder { header, place } = mail;
    let (mail_text, materials) = access.with_index(|index| {
        let text = index.document_text(header.id)?.unwrap_or_default();
        Ok((text, load_material(index, header.id)?))
    })?;
    let facts = MailFacts {
        account: source.account.clone(),
        folder: source.folder.clone(),
        from: header.sender,
        subject: header.subject,
        attachment_name: None,
    };
    let attachments: Vec<AttachmentRow> = materials
        .into_iter()
        .filter(|material| admits(filter, &material.row.file_name))
        .map(|material| decided(access, decider, &facts, material))
        .collect();
    let rule_of_text = |(_, rules): &(_, Vec<Rule>)| {
        let input = PlanInput {
            text: &mail_text,
            fields: &DocumentFields::default(),
            path: None,
            location: None,
            mail: Some(&facts),
            sender_aliases: &decider.words.sender_aliases,
            manual_fields: &[],
            kinds: &decider.words.kinds,
        };
        match ncrs_intake::plan(rules, &input) {
            Planning::Plan(filing) => Some(filing.rule),
            Planning::Review {
                reason: ReviewReason::UnconfirmedRule | ReviewReason::NoMatchingRule,
                ..
            } => None,
            Planning::Review { rule, .. } => rule,
        }
    };
    let rule = attachments
        .iter()
        .find_map(|row| match &row.state {
            RowState::Place(planned) => Some(planned.rule),
            _ => None,
        })
        .or_else(|| decider.targets.iter().find_map(rule_of_text));
    let rule_mail = match rule {
        Some(id) => access.with_index(|index| Ok(index.rule_mail(id)?))?,
        None => RuleMail::default(),
    };
    let has_flag = |flag| header.flags.split_whitespace().any(|set| set == flag);
    Ok(MailPlanRow {
        mail: header.id,
        place,
        facts,
        sent_at: header.sent_at,
        unread: !has_flag("\\Seen"),
        answered: has_flag("\\Answered"),
        rule,
        rule_mail,
        attachments,
    })
}

/// An attachment that is not decided yet, and what the index knows about it.
struct Material {
    row: AttachmentRow,
    text: Option<String>,
    origins: FieldOrigins,
    /// Where the same bytes lie already.
    known_at: Vec<PathBuf>,
}

fn load_material(index: &Index, mail: DocumentId) -> Result<Vec<Material>, SortError> {
    let mut materials = Vec::new();
    for info in index.attachments_of(mail)? {
        let hash = index.attachment_hash(info.document)?;
        let mut known_at = index.duplicate_paths(info.document)?;
        if let Some(file) = match &hash {
            Some(found) => index.document_by_hash(found)?,
            None => None,
        } {
            known_at.extend(index.duplicate_paths(file.id)?);
            known_at.push(file.path);
        }
        known_at.retain(|place| place.exists());
        materials.push(Material {
            // Without a hash the attachment was never read, whatever text there is.
            text: match hash {
                Some(_) => index.document_text(info.document)?,
                None => None,
            },
            origins: index.field_origins(info.document)?,
            known_at,
            row: AttachmentRow {
                document: info.document,
                part: info.part,
                file_name: info.file_name,
                hash: hash.unwrap_or(ContentHash([0; 32])),
                state: RowState::NotRead(ReadProblem::Unknown),
            },
        });
    }
    Ok(materials)
}

fn decided(
    access: &SortingAccess,
    decider: &Decider,
    mail: &MailFacts,
    material: Material,
) -> AttachmentRow {
    let Material { mut row, .. } = material;
    let Some(body) = material.text.as_deref() else {
        return row;
    };
    let facts = MailFacts {
        attachment_name: Some(row.file_name.clone()),
        ..mail.clone()
    };
    let (none, words) = (DocumentFields::default(), &decider.words);
    let (aliases, catalog) = (&words.sender_aliases, &words.kinds.catalog);
    let fields = detect_fields(body, &none, aliases, &access.own_names(), catalog).fill(&none);
    let subject = Subject {
        relative: Path::new(&row.file_name),
        text: Some(body),
        fields: &fields,
        origins: &material.origins,
        known_at: &material.known_at,
        mail: Some(&facts),
    };
    (row.state, _) = decider.state(&subject, None, row.hash);
    row
}

fn admits(filter: &PathFilter, file_name: &str) -> bool {
    let name = file_name.replace(['/', '\\'], "_");
    filter.admits_file(&Path::new(NAMES_ROOT).join(name))
}
