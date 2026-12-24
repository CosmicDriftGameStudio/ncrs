//! The list on the left as the keyboard walks it: the files of a folder, or the groups of a mailbox
//! with their mails.

use std::path::PathBuf;

use ncrs_filing::sorting::MailPlanRow;
use ncrs_index::DocumentId;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::ListPage;

use crate::mail::MailSession;
use crate::message::Message;
use crate::state::Session;

/// A stop of the list, known by what it stands for, so that the cursor finds it in the next plan.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlanStop {
    /// Below the source.
    File(PathBuf),
    Mail(DocumentId),
    Group(Group),
    /// The line that stands for the rows of a long group.
    Rest(Group),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    NotFiled,
    Waits,
    /// The mails that wait, shut under the report of a run. A key of its own: a fold is remembered
    /// against how its group starts.
    WaitsAfterRun,
    Done,
    Plan,
}

pub type PlanPage = ListPage<PlanStop, Message>;

/// How many rows of the plan and of the filed mails show before the line that stands for the rest.
const PLAN_SHOWN: usize = 5;

impl Group {
    pub const fn starts_open(self) -> bool {
        !matches!(self, Self::WaitsAfterRun)
    }

    /// Only a mail that F8 can leave has a box.
    const fn starts_marked(self) -> Option<bool> {
        match self {
            Self::Waits | Self::WaitsAfterRun | Self::Plan => Some(false),
            Self::NotFiled | Self::Done => None,
        }
    }

    const fn shown_at_first(self) -> usize {
        match self {
            Self::Plan | Self::Done => PLAN_SHOWN,
            Self::NotFiled | Self::Waits | Self::WaitsAfterRun => usize::MAX,
        }
    }

    fn row(self, mail: DocumentId) -> Stop<PlanStop> {
        Stop::row(PlanStop::Mail(mail), 1, self.starts_marked())
    }
}

impl Session {
    pub fn stops(&self) -> Vec<Stop<PlanStop>> {
        self.rows
            .iter()
            .map(|row| Stop::row(PlanStop::File(row.relative.clone()), 0, None))
            .collect()
    }

    /// The file under the cursor. Goes through the whole list: ask once and hand it down.
    pub fn selected(&self) -> Option<PathBuf> {
        match &self.page.list().cursor(&self.stops())?.key {
            PlanStop::File(relative) => Some(relative.clone()),
            _ => None,
        }
    }

    /// Puts the cursor on a file, also on one whose row is still to come.
    pub fn select(&mut self, relative: PathBuf) {
        self.page.list_mut().move_to(PlanStop::File(relative));
    }
}

impl MailSession {
    /// The mails that wait have another group once a run is reported.
    pub const fn waits_group(&self) -> Group {
        if self.outcome.is_some() {
            Group::WaitsAfterRun
        } else {
            Group::Waits
        }
    }

    /// The groups that have mails, top to bottom, each with all its mails, also the hidden ones.
    fn groups(&self) -> Vec<(Group, Vec<DocumentId>)> {
        let (plan, waits) = self.listed();
        let ids = |rows: Vec<&MailPlanRow>| rows.into_iter().map(|row| row.mail).collect();
        let not_filed = self.not_filed().iter().map(|held| held.row.mail).collect();
        let done = self.filed_mails().iter().map(|done| done.row.mail);
        let mut groups: Vec<(Group, Vec<DocumentId>)> = vec![
            (Group::NotFiled, not_filed),
            (self.waits_group(), ids(waits)),
            (Group::Done, done.collect()),
            (Group::Plan, ids(plan)),
        ];
        groups.retain(|(_, mails)| !mails.is_empty());
        groups
    }

    pub fn is_open(&self, group: Group) -> bool {
        self.page
            .list()
            .is_open(&PlanStop::Group(group), group.starts_open())
    }

    /// How many of the `count` mails of an open group have a row; the line stands for the others.
    pub fn shown(&self, group: Group, count: usize) -> usize {
        if self.page.list().is_open(&PlanStop::Rest(group), false) {
            count
        } else {
            count.min(group.shown_at_first())
        }
    }

    pub fn stops(&self) -> Vec<Stop<PlanStop>> {
        let mut stops = Vec::new();
        for (group, mails) in self.groups() {
            let is_open = self.is_open(group);
            stops.push(Stop::head(PlanStop::Group(group), 0, is_open));
            if !is_open {
                continue;
            }
            let shown = self.shown(group, mails.len());
            let has_rest = shown < mails.len();
            stops.extend(mails.into_iter().take(shown).map(|mail| group.row(mail)));
            if has_rest {
                stops.push(Stop::head(PlanStop::Rest(group), 1, false));
            }
        }
        stops
    }

    /// The rows a head stands for, also while they are hidden.
    pub fn rows_under(&self, head: &PlanStop) -> Vec<Stop<PlanStop>> {
        let (group, skipped) = match head {
            PlanStop::Group(group) => (*group, 0),
            PlanStop::Rest(group) => (*group, group.shown_at_first()),
            PlanStop::File(_) | PlanStop::Mail(_) => return Vec::new(),
        };
        let groups = self.groups().into_iter();
        groups
            .filter(|(found, _)| *found == group)
            .flat_map(|(_, mails)| mails.into_iter().skip(skipped))
            .map(|mail| group.row(mail))
            .collect()
    }

    pub fn is_marked(&self, group: Group, mail: DocumentId) -> bool {
        self.page.list().is_on(&group.row(mail)) == Some(true)
    }

    /// The marked mails, also those a shut group hides.
    pub fn marked(&self) -> Vec<DocumentId> {
        let groups = self.groups().into_iter();
        let rows: Vec<Stop<PlanStop>> = groups
            .flat_map(|(group, mails)| mails.into_iter().map(move |mail| group.row(mail)))
            .collect();
        let ticked = self.page.list().ticked(&rows);
        ticked
            .filter_map(|stop| match stop {
                PlanStop::Mail(mail) => Some(*mail),
                _ => None,
            })
            .collect()
    }

    /// The mail under the cursor, `None` on a head. Goes through the whole list: ask once and hand
    /// it down.
    pub fn selected(&self) -> Option<DocumentId> {
        match self.page.list().cursor(&self.stops())?.key {
            PlanStop::Mail(mail) => Some(mail),
            _ => None,
        }
    }

    /// Puts the cursor on a mail, also on one whose row is still to come, and opens what hides it.
    pub fn select(&mut self, mail: DocumentId) {
        let place = self.groups().into_iter().find_map(|(group, mails)| {
            let at = mails.iter().position(|found| *found == mail)?;
            Some((group, at))
        });
        let list = self.page.list_mut();
        if let Some((group, at)) = place {
            list.set_open(PlanStop::Group(group), group.starts_open(), true);
            if at >= group.shown_at_first() {
                list.set_open(PlanStop::Rest(group), false, true);
            }
        }
        list.move_to(PlanStop::Mail(mail));
    }
}
