//! The question that is up and the button of it that has the keyboard.

use ncrs_index::{BatchId, DocumentId, RuleId};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::question::Question;

use crate::activity_page::{ActivityPage, ActivityView};
use crate::message::{
    ActivityMessage, HermesFileMessage, Message, RulesMessage, SavedQueriesMessage, TagsMessage,
    TargetsMessage,
};
use crate::rules_page::RulesPage;
use crate::saved_queries::{Dialog, SavedQueries};
use crate::sorting_page::{SortingMessage, SortingPage};
use crate::state::{ConfirmAgain, Hermes};
use crate::tags_page::{TagStep, TagsPage};
use crate::target_dialog::TargetQuestion;

#[derive(Debug, Clone, PartialEq)]
pub enum Asking {
    ConfirmAgain(ConfirmAgain),
    Undo(BatchId),
    UndoMail(BatchId, DocumentId),
    /// The run of this number in the history of the page Einsortieren.
    UndoSorting(i64),
    Automatic(RuleId),
    DeleteTag(String),
    ReleaseTag(String),
    DeleteReport,
    ExportReport,
    DeleteRule,
    Target(TargetQuestion),
}

impl Asking {
    /// Reading again and copying take nothing away; every other yes is not for Enter alone.
    const fn starts_on(&self) -> ConfirmFocus {
        match self {
            Self::ConfirmAgain(_) | Self::ExportReport => ConfirmFocus::Confirm,
            Self::Undo(_)
            | Self::UndoMail(..)
            | Self::UndoSorting(_)
            | Self::Automatic(_)
            | Self::DeleteTag(_)
            | Self::ReleaseTag(_)
            | Self::DeleteReport
            | Self::DeleteRule
            | Self::Target(_) => ConfirmFocus::Cancel,
        }
    }

    /// What its button sends; `None` while a yes is not possible.
    pub fn answer(&self, yes: bool, hermes: &Hermes) -> Option<Message> {
        let (confirm, cancel, can_confirm) = match self {
            Self::ConfirmAgain(_) => (
                Message::HermesFile(HermesFileMessage::ConfirmProcessAgain),
                Message::HermesFile(HermesFileMessage::CancelProcessAgain),
                true,
            ),
            Self::Undo(_) | Self::UndoMail(..) => (
                Message::Activity(ActivityMessage::ConfirmUndo),
                Message::Activity(ActivityMessage::CancelUndo),
                !hermes
                    .activity
                    .as_ref()
                    .is_some_and(ActivityPage::is_undoing),
            ),
            Self::UndoSorting(batch) => (
                Message::Sorting(SortingMessage::Undo(*batch)),
                Message::Sorting(SortingMessage::CancelUndo),
                true,
            ),
            Self::Automatic(_) => (
                Message::Rules(RulesMessage::AutomaticAnswer(true)),
                Message::Rules(RulesMessage::AutomaticAnswer(false)),
                true,
            ),
            Self::DeleteTag(_) | Self::ReleaseTag(_) => (
                Message::Tags(if matches!(self, Self::DeleteTag(_)) {
                    TagsMessage::ConfirmDelete
                } else {
                    TagsMessage::ConfirmRelease
                }),
                Message::Tags(TagsMessage::CancelStep),
                !hermes.tags.as_ref().is_some_and(TagsPage::is_busy),
            ),
            Self::DeleteReport => (
                Message::SavedQueries(SavedQueriesMessage::ConfirmDelete),
                Message::SavedQueries(SavedQueriesMessage::CancelStep),
                hermes.saved_queries.as_ref().is_some_and(|page| !page.busy),
            ),
            Self::ExportReport => (
                Message::SavedQueries(SavedQueriesMessage::Export),
                Message::SavedQueries(SavedQueriesMessage::CancelStep),
                hermes
                    .saved_queries
                    .as_ref()
                    .is_some_and(SavedQueries::can_export),
            ),
            Self::DeleteRule => (
                Message::Rules(RulesMessage::ConfirmDelete),
                Message::Rules(RulesMessage::CancelDelete),
                !hermes.rules.as_ref().is_some_and(RulesPage::is_busy),
            ),
            Self::Target(asked) => (
                Message::Targets(if matches!(asked, TargetQuestion::Confirm(_)) {
                    TargetsMessage::ConfirmAnyway
                } else {
                    TargetsMessage::ConfirmRemove
                }),
                Message::Targets(TargetsMessage::CancelQuestion),
                !matches!(asked, TargetQuestion::Remove(removal) if removal.busy),
            ),
        };
        if !yes {
            return Some(cancel);
        }
        can_confirm.then_some(confirm)
    }
}

#[derive(Debug)]
pub struct OpenQuestion {
    pub asking: Asking,
    pub buttons: Question,
}

impl OpenQuestion {
    pub const fn new(asking: Asking) -> Self {
        let buttons = Question::starting_on(asking.starts_on());
        Self { asking, buttons }
    }
}

/// The question on top, in the order the dialogs are drawn; `None` while a form or another dialog
/// lies over it.
pub fn asking(hermes: &Hermes) -> Option<Asking> {
    let activity = hermes.activity.as_ref();
    if hermes.index_setup.is_some() || activity.is_some_and(|page| page.put_back_ask().is_some()) {
        return None;
    }
    if let Some(again) = hermes.confirm_again.front() {
        return Some(Asking::ConfirmAgain(again.clone()));
    }
    let automatic = hermes.automatic.current();
    if let (Some(ask), None) = (automatic, activity) {
        return Some(Asking::Automatic(ask.rule));
    }
    if let Some(step) = hermes.tags.as_ref().and_then(TagsPage::step) {
        return match step {
            TagStep::ConfirmDelete(tag) => Some(Asking::DeleteTag(tag.clone())),
            TagStep::ConfirmRelease(tag) => Some(Asking::ReleaseTag(tag.clone())),
            TagStep::Rename { .. } => None,
        };
    }
    if let Some(dialog) = hermes.saved_queries.as_ref().and_then(SavedQueries::dialog) {
        return match dialog {
            Dialog::Delete => Some(Asking::DeleteReport),
            Dialog::Export(_) => Some(Asking::ExportReport),
            Dialog::Edit => None,
        };
    }
    if let Some(rules) = hermes.rules.as_ref().filter(|page| page.dialog_is_open()) {
        return rules.is_confirming_delete().then_some(Asking::DeleteRule);
    }
    if let Some(asked) = &hermes.target_removal {
        return Some(Asking::Target(asked.clone()));
    }
    if hermes.target_dialog.is_some() || hermes.source_dialog.is_some() || hermes.suggest.is_some()
    {
        return None;
    }
    if let Some(run) = hermes.sorting.as_ref().and_then(SortingPage::asked_run) {
        return Some(Asking::UndoSorting(run.batch));
    }
    let page = activity?;
    if let Some((batch, mail)) = page.asked_mail() {
        return Some(Asking::UndoMail(batch.run, mail.mail));
    }
    if let Some(batch) = page.asked_batch() {
        return Some(Asking::Undo(batch.run));
    }
    automatic
        .filter(|_| page.view() == ActivityView::Rules)
        .map(|ask| Asking::Automatic(ask.rule))
}

/// Whether the keyboard answers a question, one of the pages or one over the panels.
pub fn question_is_open(hermes: &Hermes) -> bool {
    let puts_back = |page: &ActivityPage| page.put_back_ask().is_some();
    hermes.activity.as_ref().is_some_and(puts_back) || asking(hermes).is_some()
}

/// The button of the question on top that has the keyboard.
pub fn focus(hermes: &Hermes) -> ConfirmFocus {
    match (&hermes.question, asking(hermes)) {
        (Some(open), Some(asked)) if open.asking == asked => open.buttons.focus(),
        (_, asked) => asked.map_or(ConfirmFocus::Cancel, |pending| pending.starts_on()),
    }
}
