//! The entries of the menu of a mail row: the view draws them, the keys walk them.

use ncrs_i18n::Msg;

use crate::message::{Message, RowEntry};
use crate::shortcuts::Shortcut;
use crate::source::MailItem;

#[derive(Debug)]
pub struct MenuItem {
    pub entry: RowEntry,
    pub label: Msg,
    pub key: Option<Shortcut>,
    pub enabled: bool,
    /// A line is drawn above: the entry starts a group.
    pub starts_group: bool,
    /// It destroys something: drawn in the error color.
    pub is_danger: bool,
}

impl RowEntry {
    /// The message of the command the entry stands for; the rule form is asked of the app.
    pub fn command(self) -> Option<Message> {
        match self {
            Self::Read => Some(Message::OpenBig),
            Self::Move => Some(Message::Move),
            Self::File => Some(Message::File),
            Self::Delete => Some(Message::Delete),
            Self::SaveAttachments => Some(Message::SaveAttachments),
            Self::ShowPlan => Some(Message::ShowPlan),
            Self::RuleFromMail => None,
        }
    }
}

/// What the menu of the mail `item` offers; `has_plan` is true when its folder is a source of
/// the filing.
pub fn menu_items(item: Option<&MailItem>, has_plan: bool) -> Vec<MenuItem> {
    let on_server = item.is_some_and(|mail| mail.gone_since.is_none());
    let has_attachments = item.is_some_and(|mail| mail.attachments > 0);
    let entry =
        |entry: RowEntry, label: Msg, key: Option<Shortcut>, enabled: bool, starts_group: bool| {
            MenuItem {
                entry,
                label,
                key,
                enabled,
                starts_group,
                is_danger: entry == RowEntry::Delete,
            }
        };
    let mut items = vec![
        entry(
            RowEntry::Read,
            Msg::MailViewMenuRead,
            Some(Shortcut::OpenBig),
            item.is_some(),
            false,
        ),
        entry(
            RowEntry::Move,
            Msg::MailViewMenuMove,
            Some(Shortcut::Move),
            on_server,
            true,
        ),
        entry(
            RowEntry::File,
            Msg::MailViewFileMail,
            None,
            on_server,
            false,
        ),
        entry(
            RowEntry::Delete,
            Msg::MailViewMenuDelete,
            Some(Shortcut::Delete),
            on_server,
            false,
        ),
        entry(
            RowEntry::SaveAttachments,
            Msg::MailViewKeySave,
            Some(Shortcut::SaveAttachments),
            on_server && has_attachments,
            true,
        ),
    ];
    if has_plan {
        items.push(entry(
            RowEntry::ShowPlan,
            Msg::MailViewShowPlan,
            None,
            true,
            false,
        ));
    }
    items.push(entry(
        RowEntry::RuleFromMail,
        Msg::MailViewMenuRule,
        None,
        item.is_some(),
        true,
    ));
    items
}

/// The next entry that can be picked from `from` in `step` direction, round the end;
/// `from` itself when no other can.
pub fn next_enabled(items: &[MenuItem], from: usize, step: isize) -> usize {
    let count = items.len();
    (1..=count)
        .map(|distance| {
            (from as isize + step * distance as isize).rem_euclid(count.max(1) as isize) as usize
        })
        .find(|&index| items.get(index).is_some_and(|item| item.enabled))
        .unwrap_or(from)
}
