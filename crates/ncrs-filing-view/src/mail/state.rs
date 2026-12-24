//! The state of the filing tab for a mailbox: what the rules make of its mails, what the user
//! changed, one run.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::SystemTime;

use ncrs_filing::sorting::{
    AttachmentRow, MailPlanRow, MailRunAttachment, MailRunEntry, NameAnswer, RowPlace, RowState,
    RunPlace, Taken, WaitReason,
};
use ncrs_i18n::Language;
use ncrs_index::{BatchId, DocumentId, RuleId, RuleStage, TargetId};
use ncrs_intake::{sanitise_value, MailSortSource, SortTarget};

use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::format::target_number;
use ncrs_ui_kit::page::question::Question;

use crate::list::PlanPage;
use crate::run::RunProgress;
use crate::scroll::LEFT_SCROLL_ID;
use crate::state::next_session_id;

/// Larger than most rows, which differ in height, so that PageDown skips none.
const MAIL_ROW: f32 = 96.0;

/// What the user decided for a mail in place of the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The mail stays where it is.
    Stay,
    /// Its attachments go to this target, below `folder` when one was picked.
    Target {
        target: TargetId,
        folder: Option<PathBuf>,
    },
    /// The name of the attachment is taken by another file: the mail is filed anyway.
    OnTaken(NameAnswer),
}

/// What the plan makes of a mail, before the user changes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Every attachment has one place, or the rule only moves the mail.
    Ready,
    /// Everything is there already.
    Present,
    /// A name is taken: the mail stays.
    Taken,
    /// Fits several targets.
    Several,
    /// No rule, or a rule that cannot name the file.
    Open,
}

/// What the user can do about a mail right there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Only(TargetId),
    PickTarget,
    MakeRule,
    Leave,
    /// A taken name: file the attachment as "Name (2).pdf".
    Suffix,
    /// A taken name: the old file goes to the trash.
    Replace,
    /// A mail the run did not file: read its attachments again.
    Reread,
}

/// Why the run filed nothing of a mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotFiledCause {
    MovedAway,
    GoneOnServer,
    AttachmentChanged,
}

/// Where the new reading of a mail that was not filed stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reread {
    Idle,
    Reading,
    Done(Result<usize, String>),
}

/// A mail the run did not file because it is no longer as the plan found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFiled {
    /// The row as the plan had it.
    pub row: MailPlanRow,
    pub cause: NotFiledCause,
    pub reread: Reread,
}

/// A mail the run filed, as the plan had it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiledMail {
    pub row: MailPlanRow,
    /// The name of the attachment that was taken: how the user answered.
    pub answer: Option<NameAnswer>,
    /// The name the file got with a suffix.
    pub suffixed: Option<String>,
}

/// What a run left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub filed: usize,
    pub changed: usize,
    pub server_failed: usize,
    pub move_failed: usize,
    /// One line per mail that was not filed completely, for what has no row of its own.
    pub problems: Vec<String>,
    pub done: Vec<FiledMail>,
    pub not_filed: Vec<NotFiled>,
}

/// An account the server does not let in: its mails stay where they are until it is connected again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedAccount {
    /// The id of the account.
    pub account: String,
    pub since: SystemTime,
}

/// A rule that was confirmed often enough: may it run by itself from now on?
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticQuestion {
    pub rule: RuleId,
    pub oks: u32,
    pub name: String,
    /// One sentence showing where the next mail of the rule would go.
    pub example: String,
}

#[derive(Debug)]
pub struct MailSession {
    pub id: u64,
    pub source: MailSortSource,
    /// `(id, name)` of the mail accounts.
    pub accounts: Vec<(String, String)>,
    /// All configured targets in their order: the first one is T1.
    pub targets: Vec<SortTarget>,
    pub rule_names: HashMap<RuleId, String>,
    /// The folder each rule moves its mail to.
    pub moves: HashMap<RuleId, Option<String>>,
    pub rows: Vec<MailPlanRow>,
    pub waiting: Vec<(TargetId, WaitReason)>,
    pub planned: bool,
    pub planning: bool,
    /// The rules changed while a plan was made.
    pub stale: bool,
    pub changes: HashMap<DocumentId, Change>,
    pub page: PlanPage,
    /// The link of the selected row the keyboard is on.
    pub marked_link: Option<usize>,
    /// The mail the folder dialog was opened for.
    pub asked_for: Option<DocumentId>,
    pub running: Option<Arc<RunProgress>>,
    /// The attachments of a mail are being read again.
    pub rereading: bool,
    pub outcome: Option<Outcome>,
    /// The last run of this tab, for the undo.
    pub last_run: Option<BatchId>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub stop: Arc<AtomicBool>,
    pub blocked: Vec<BlockedAccount>,
    /// The first one is on screen; the answer drops it.
    pub questions: Vec<AutomaticQuestion>,
    /// Which button of the question on screen has the keys.
    pub ask: Question,
    /// Only the folders of the targets that get something are listed.
    pub only_new: bool,
    /// The files that lie in the folders of the targets already, by folder below the target.
    pub existing: BTreeMap<(TargetId, PathBuf), Vec<String>>,
    /// Every folder of the targets, for the full tree.
    pub target_folders: BTreeSet<(TargetId, PathBuf)>,
    /// Targets the user opened or closed against what the tree shows by itself.
    pub flipped_targets: BTreeSet<TargetId>,
    /// What the dates of the rows are counted from.
    pub today: SystemTime,
    /// Mails whose answer did not go out and lies in the draft folder named here.
    pub unsent_drafts: HashMap<DocumentId, String>,
}

impl MailSession {
    pub fn new(source: MailSortSource, accounts: Vec<(String, String)>) -> Self {
        Self {
            id: next_session_id(),
            source,
            accounts,
            targets: Vec::new(),
            rule_names: HashMap::new(),
            moves: HashMap::new(),
            rows: Vec::new(),
            waiting: Vec::new(),
            planned: false,
            planning: false,
            stale: false,
            changes: HashMap::new(),
            page: PlanPage::new(LEFT_SCROLL_ID, MAIL_ROW),
            marked_link: None,
            asked_for: None,
            running: None,
            rereading: false,
            outcome: None,
            last_run: None,
            error: None,
            notice: None,
            stop: Arc::default(),
            blocked: Vec::new(),
            questions: Vec::new(),
            ask: Question::starting_on(ConfirmFocus::Cancel),
            only_new: true,
            existing: BTreeMap::new(),
            target_folders: BTreeSet::new(),
            flipped_targets: BTreeSet::new(),
            today: SystemTime::now(),
            unsent_drafts: HashMap::new(),
        }
    }

    pub fn account_label<'a>(&'a self, id: &'a str) -> &'a str {
        self.accounts
            .iter()
            .find(|(known, _)| known == id)
            .map_or(id, |(_, name)| name.as_str())
    }

    pub fn blocked_since(&self, row: &MailPlanRow) -> Option<SystemTime> {
        self.blocked
            .iter()
            .find(|blocked| blocked.account == row.facts.account)
            .map(|blocked| blocked.since)
    }

    /// The plan holds mails of more than one account: it is the plan of all inboxes.
    pub fn spans_accounts(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.facts.account != self.source.account)
    }

    pub fn account_name(&self) -> &str {
        self.accounts
            .iter()
            .find(|(id, _)| *id == self.source.account)
            .map_or(self.source.account.as_str(), |(_, name)| name.as_str())
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || self.rereading
    }

    pub fn source_targets(&self) -> impl Iterator<Item = (usize, &SortTarget)> {
        self.targets
            .iter()
            .enumerate()
            .filter(|(_, target)| self.source.targets.contains(&target.id))
    }

    /// "T1" in English, "Z1" in German.
    pub fn target_number(&self, id: &TargetId, lang: Language) -> String {
        self.targets
            .iter()
            .position(|target| target.id == *id)
            .map_or_else(|| id.to_string(), |index| target_number(index, lang))
    }

    pub fn rule_name(&self, id: RuleId) -> &str {
        self.rule_names.get(&id).map_or("", String::as_str)
    }

    pub fn row(&self, mail: DocumentId) -> Option<&MailPlanRow> {
        self.rows.iter().find(|row| row.mail == mail)
    }

    /// A mail of the plan; one the last run reports is not in it any more.
    pub fn planned_row(&self, mail: DocumentId) -> Option<&MailPlanRow> {
        self.row(mail).filter(|_| !self.reported(mail))
    }

    pub fn selected_row(&self) -> Option<&MailPlanRow> {
        self.planned_row(self.selected()?)
    }

    /// The mail under the cursor with its answers, also one the run did not file.
    pub fn answers(&self) -> Option<(&MailPlanRow, Vec<Link>)> {
        let mail = self.selected()?;
        let row = match self.held(mail) {
            Some(held) => &held.row,
            None => self.row(mail)?,
        };
        Some((row, self.links(row)))
    }

    /// The rule of the mail runs by itself, and nothing about the mail is uncertain.
    fn is_hidden(row: &MailPlanRow) -> bool {
        row.rule.is_some()
            && row.rule_mail.stage == RuleStage::Automatic
            && matches!(kind_of(row), Kind::Ready | Kind::Present)
    }

    /// The rows of the plan, then the rows that wait for the user.
    pub fn listed(&self) -> (Vec<&MailPlanRow>, Vec<&MailPlanRow>) {
        let mut plan = Vec::new();
        let mut waits = Vec::new();
        for row in self
            .rows
            .iter()
            .filter(|row| !Self::is_hidden(row) && !self.reported(row.mail))
        {
            if self.waits(row) {
                waits.push(row);
            } else {
                plan.push(row);
            }
        }
        (plan, waits)
    }

    /// The mail waits for the user: no rule fits, several do, its account is locked out, or a name
    /// is taken and nobody has answered.
    pub fn waits(&self, row: &MailPlanRow) -> bool {
        self.blocked_since(row).is_some() || self.asks(row)
    }

    /// The mail needs an answer of the user, whether or not its account is reachable.
    pub fn asks(&self, row: &MailPlanRow) -> bool {
        match kind_of(row) {
            Kind::Several | Kind::Open => true,
            Kind::Taken => !self.changes.contains_key(&row.mail),
            Kind::Ready | Kind::Present => false,
        }
    }

    /// Every row the tab shows.
    pub fn listed_rows(&self) -> Vec<&MailPlanRow> {
        let (plan, waits) = self.listed();
        waits.into_iter().chain(plan).collect()
    }

    /// The last run reports the mail in a group of its own: it is not in the plan any more.
    fn reported(&self, mail: DocumentId) -> bool {
        self.outcome.as_ref().is_some_and(|outcome| {
            outcome.done.iter().any(|done| done.row.mail == mail)
                || outcome.not_filed.iter().any(|held| held.row.mail == mail)
        })
    }

    /// The mails the last run did not file, which stay on screen with their cause.
    pub fn not_filed(&self) -> &[NotFiled] {
        self.outcome
            .as_ref()
            .map_or(&[][..], |outcome| outcome.not_filed.as_slice())
    }

    /// The mails the last run filed.
    pub fn filed_mails(&self) -> &[FiledMail] {
        self.outcome
            .as_ref()
            .map_or(&[][..], |outcome| outcome.done.as_slice())
    }

    pub fn held(&self, mail: DocumentId) -> Option<&NotFiled> {
        self.not_filed().iter().find(|held| held.row.mail == mail)
    }

    /// The mails F8 acts on: the marked ones, or else the one under the cursor.
    pub fn mails_to_leave(&self) -> Vec<DocumentId> {
        let marked = self.marked();
        if marked.is_empty() {
            self.selected_row()
                .map(|row| row.mail)
                .into_iter()
                .collect()
        } else {
            marked
        }
    }

    /// The mail under the cursor can be given another folder.
    pub fn can_pick_folder(&self) -> bool {
        !self.is_busy() && self.source_targets().next().is_some() && self.selected_row().is_some()
    }

    /// The user left every one of `mails` where it is.
    pub fn all_stay(&self, mails: &[DocumentId]) -> bool {
        !mails.is_empty()
            && mails
                .iter()
                .all(|mail| self.changes.get(mail) == Some(&Change::Stay))
    }

    /// The rules that run by themselves for mails of this source, by name.
    pub fn automatic_names(&self) -> Vec<String> {
        let names: BTreeSet<String> = self
            .rows
            .iter()
            .filter(|row| Self::is_hidden(row))
            .filter_map(|row| row.rule)
            .map(|rule| self.rule_name(rule).to_owned())
            .collect();
        names.into_iter().collect()
    }

    /// What a run does with the mail, with the user's change on top; `None` when it stays.
    pub fn effective(&self, row: &MailPlanRow) -> Option<Kind> {
        if self.blocked_since(row).is_some() {
            return None;
        }
        match self.changes.get(&row.mail) {
            Some(Change::Stay) => None,
            Some(Change::Target { .. } | Change::OnTaken(_)) => Some(Kind::Ready),
            None => Some(kind_of(row)),
        }
    }

    pub fn places_of(
        &self,
        row: &MailPlanRow,
        attachment: &AttachmentRow,
    ) -> Vec<(TargetId, PathBuf)> {
        let change = self.changes.get(&row.mail);
        match (change, &attachment.state) {
            (Some(Change::Stay), _) => Vec::new(),
            (_, RowState::Place(place)) => vec![place_of(place)],
            (Some(Change::OnTaken(_)), RowState::NameTaken { place, .. }) => vec![place_of(place)],
            (Some(Change::Target { target, folder }), state) => match (state, folder) {
                (RowState::Several(places), None) => places
                    .iter()
                    .filter(|place| place.target == *target)
                    .map(place_of)
                    .take(1)
                    .collect(),
                (RowState::AlreadyThere { .. }, _) | (_, None) => Vec::new(),
                (_, Some(below)) => {
                    vec![(
                        target.clone(),
                        below.join(clean_name(&attachment.file_name)),
                    )]
                }
            },
            _ => Vec::new(),
        }
    }

    /// The rule the mail is filed by: for a pick between targets, the rule of that target.
    fn rule_of(&self, row: &MailPlanRow) -> Option<RuleId> {
        match self.changes.get(&row.mail) {
            Some(Change::Target {
                target,
                folder: None,
            }) => row
                .attachments
                .iter()
                .find_map(|attachment| match &attachment.state {
                    RowState::Several(places) => places
                        .iter()
                        .find(|place| place.target == *target)
                        .map(|place| place.rule),
                    _ => None,
                })
                .or(row.rule),
            Some(Change::Target { .. }) => None,
            _ => row.rule,
        }
    }

    fn move_after(&self, row: &MailPlanRow) -> Option<String> {
        match self.changes.get(&row.mail) {
            Some(Change::Target { .. }) => {
                let rule = self.rule_of(row)?;
                self.moves.get(&rule).cloned().flatten()
            }
            _ => row.rule_mail.move_to_folder.clone(),
        }
    }

    /// What a run would carry out.
    pub fn entries(&self) -> Vec<MailRunEntry> {
        let (plan, waits) = self.listed();
        plan.into_iter()
            .chain(waits)
            .filter(|row| self.effective(row) == Some(Kind::Ready))
            .filter_map(|row| {
                let attachments: Vec<MailRunAttachment> = row
                    .attachments
                    .iter()
                    .filter_map(|attachment| {
                        let places = self.places_of(row, attachment);
                        (!places.is_empty()).then(|| MailRunAttachment {
                            document: attachment.document,
                            part: attachment.part.clone(),
                            hash: attachment.hash,
                            places: places
                                .into_iter()
                                .map(|(target, relative)| {
                                    RunPlace::chosen(target, relative, &attachment.state)
                                })
                                .collect(),
                            on_taken: match self.changes.get(&row.mail) {
                                Some(Change::OnTaken(answer)) => Some(*answer),
                                _ => None,
                            },
                        })
                    })
                    .collect();
                let move_to_folder = self.move_after(row);
                if attachments.is_empty() && move_to_folder.is_none() {
                    return None;
                }
                Some(MailRunEntry {
                    mail: row.mail,
                    place: row.place.clone(),
                    rule: self.rule_of(row),
                    changed: self.changes.contains_key(&row.mail),
                    attachments,
                    move_to_folder,
                })
            })
            .collect()
    }

    /// The answers of any mail on the screen.
    pub fn links(&self, row: &MailPlanRow) -> Vec<Link> {
        if self.is_busy() {
            return Vec::new();
        }
        if let Some(held) = self.held(row.mail) {
            return if held.reread == Reread::Reading {
                Vec::new()
            } else {
                vec![Link::Reread, Link::Leave]
            };
        }
        if self.reported(row.mail) || self.changes.contains_key(&row.mail) {
            return Vec::new();
        }
        match kind_of(row) {
            Kind::Several => {
                let mut targets: Vec<TargetId> = Vec::new();
                for place in row
                    .attachments
                    .iter()
                    .find_map(|attachment| match &attachment.state {
                        RowState::Several(places) => Some(places),
                        _ => None,
                    })
                    .into_iter()
                    .flatten()
                {
                    if !targets.contains(&place.target) {
                        targets.push(place.target.clone());
                    }
                }
                targets
                    .into_iter()
                    .map(Link::Only)
                    .chain([Link::Leave])
                    .collect()
            }
            Kind::Open => vec![Link::PickTarget, Link::MakeRule, Link::Leave],
            Kind::Taken => {
                let replace = self.replaceable(row).then_some(Link::Replace);
                [Link::Suffix]
                    .into_iter()
                    .chain(replace)
                    .chain([Link::Leave])
                    .collect()
            }
            Kind::Ready | Kind::Present => Vec::new(),
        }
    }

    /// The attachment whose name is taken, with the place it would get and what holds the name.
    pub fn taken_attachment<'a>(
        &self,
        row: &'a MailPlanRow,
    ) -> Option<(&'a AttachmentRow, &'a RowPlace, Taken)> {
        row.attachments
            .iter()
            .find_map(|attachment| match &attachment.state {
                RowState::NameTaken { place, by } => Some((attachment, place, *by)),
                _ => None,
            })
    }

    /// "Name (2).pdf": the first of "(2)", "(3)", … no file of the folder has yet.
    pub fn free_name(&self, row: &MailPlanRow) -> Option<String> {
        let (attachment, place, _) = self.taken_attachment(row)?;
        let folder = place
            .relative
            .parent()
            .map(PathBuf::from)
            .unwrap_or_default();
        let none = Vec::new();
        let names = self
            .existing
            .get(&(place.target.clone(), folder))
            .unwrap_or(&none);
        let path = Path::new(&attachment.file_name);
        let stem = path.file_stem()?.to_string_lossy();
        let extension = path
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy()))
            .unwrap_or_default();
        (2..)
            .map(|number| format!("{stem} ({number}){extension}"))
            .find(|name| !names.contains(name))
    }

    /// Only a name that lies on the disk can be replaced; a name another mail of the plan takes
    /// has no file to put in the trash yet.
    pub fn replaceable(&self, row: &MailPlanRow) -> bool {
        self.taken_attachment(row)
            .is_some_and(|(_, _, by)| by == Taken::OnDisk)
    }

    /// The mail at the bar has a taken name nobody has answered yet.
    pub fn selected_asks_taken(&self) -> bool {
        self.selected_row()
            .is_some_and(|row| kind_of(row) == Kind::Taken && !self.changes.contains_key(&row.mail))
    }

    /// Nothing may be filed while one of the targets is not ready.
    pub fn can_file(&self) -> bool {
        self.planned
            && !self.planning
            && !self.is_busy()
            && self.waiting.is_empty()
            && !self.entries().is_empty()
    }

    /// The folder the rule of a chosen target moves the mail to, for the label of a button.
    pub fn move_folder_of(&self, row: &MailPlanRow, target: &TargetId) -> Option<String> {
        row.attachments
            .iter()
            .find_map(|attachment| match &attachment.state {
                RowState::Several(places) => places.iter().find(|place| place.target == *target),
                _ => None,
            })
            .and_then(|place| self.moves.get(&place.rule).cloned().flatten())
    }
}

pub fn place_of(place: &RowPlace) -> (TargetId, PathBuf) {
    (place.target.clone(), place.relative.clone())
}

fn clean_name(file_name: &str) -> String {
    Path::new(file_name)
        .file_name()
        .and_then(|part| sanitise_value(&part.to_string_lossy()))
        .unwrap_or_else(|| "attachment".to_owned())
}

pub fn kind_of(row: &MailPlanRow) -> Kind {
    if row.attachments.is_empty() {
        return match (row.rule, &row.rule_mail.move_to_folder) {
            (Some(_), Some(_)) => Kind::Ready,
            (Some(_), None) => Kind::Present,
            (None, _) => Kind::Open,
        };
    }
    let (mut placed, mut there, mut taken, mut several, mut other) =
        (false, false, false, false, false);
    for attachment in &row.attachments {
        match &attachment.state {
            RowState::Place(_) => placed = true,
            RowState::AlreadyThere { .. } => there = true,
            RowState::NameTaken { .. } => taken = true,
            RowState::Several(_) => several = true,
            _ => other = true,
        }
    }
    match (other, taken, several, placed, there) {
        (true, ..) => Kind::Open,
        // One taken name holds the whole mail: nothing of it is filed before the user answers.
        (false, true, ..) => Kind::Taken,
        (false, false, true, ..) => Kind::Several,
        (false, false, false, true, _) => Kind::Ready,
        _ if row.rule.is_some() && row.rule_mail.move_to_folder.is_some() => Kind::Ready,
        _ => Kind::Present,
    }
}

#[cfg(test)]
mod kind_tests {
    use ncrs_filing::sorting::Taken;
    use ncrs_index::{ContentHash, DocumentFields, MailFacts, MailPlace, RuleMail};

    use super::*;

    fn place() -> RowPlace {
        RowPlace {
            target: TargetId::new("t5").unwrap(),
            rule: RuleId::from_number(1),
            relative: PathBuf::from("2026/a.pdf"),
            fields: DocumentFields::default(),
        }
    }

    fn attachment(number: i64, state: RowState) -> AttachmentRow {
        AttachmentRow {
            document: DocumentId::from_number(number),
            part: number.to_string(),
            file_name: format!("{number}.pdf"),
            hash: ContentHash([1; 32]),
            state,
        }
    }

    fn mail(attachments: Vec<AttachmentRow>) -> MailPlanRow {
        MailPlanRow {
            mail: DocumentId::from_number(1),
            place: MailPlace {
                account: "gmail".to_owned(),
                folder: "INBOX".to_owned(),
                uidvalidity: 1,
                uid: 1,
            },
            facts: MailFacts {
                account: "gmail".to_owned(),
                folder: "INBOX".to_owned(),
                from: String::new(),
                subject: String::new(),
                attachment_name: None,
            },
            sent_at: None,
            unread: false,
            answered: false,
            rule: Some(RuleId::from_number(1)),
            rule_mail: RuleMail {
                move_to_folder: None,
                stage: RuleStage::WithOk,
                unchanged_oks: 0,
            },
            attachments,
        }
    }

    fn taken() -> RowState {
        RowState::NameTaken {
            place: place(),
            by: Taken::OnDisk,
        }
    }

    #[test]
    fn one_taken_name_next_to_a_free_attachment_holds_the_whole_mail() {
        let row = mail(vec![
            attachment(2, RowState::Place(place())),
            attachment(3, taken()),
        ]);

        assert_eq!(kind_of(&row), Kind::Taken);
    }

    #[test]
    fn a_mail_whose_every_name_is_taken_is_to_check() {
        assert_eq!(kind_of(&mail(vec![attachment(2, taken())])), Kind::Taken);
    }
}
