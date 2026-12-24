//! What the menu of a mail row offers.

use ncrs_i18n::Msg;
use ncrs_ui_kit::page::list_page::{MenuItem, MenuLabel};

use crate::message::{Message, RowEntry};
use crate::shortcuts::{MailKeys, Shortcut};
use crate::source::MailItem;

/// The groups of the menu of `item`; `has_plan`: its folder is a source of the filing, `reading`:
/// the mail is read big already.
pub fn menu_groups(
    item: &MailItem,
    has_plan: bool,
    reading: bool,
    keys: &MailKeys,
) -> Vec<Vec<MenuItem<Message>>> {
    let on_server = item.gone_since.is_none();
    let entry = |entry: RowEntry, label: Msg, key: Option<Shortcut>, enabled: bool| MenuItem {
        label: MenuLabel::from(label),
        key: key.map(|shortcut| keys.label(shortcut)).unwrap_or_default(),
        message: enabled.then_some(Message::OnRow(entry, item.id)),
        is_danger: entry == RowEntry::Delete,
    };
    let mut attachments = vec![entry(
        RowEntry::SaveAttachments,
        Msg::MailViewKeySave,
        Some(Shortcut::SaveAttachments),
        on_server && item.attachments > 0,
    )];
    if has_plan {
        attachments.push(entry(RowEntry::ShowPlan, Msg::MailViewShowPlan, None, true));
    }
    vec![
        vec![entry(
            RowEntry::Read,
            Msg::MailViewMenuRead,
            Some(Shortcut::OpenBig),
            !reading,
        )],
        vec![
            entry(
                RowEntry::Move,
                Msg::MailViewMenuMove,
                Some(Shortcut::Move),
                on_server,
            ),
            entry(RowEntry::File, Msg::MailViewFileMail, None, on_server),
            entry(
                RowEntry::Delete,
                Msg::MailViewMenuDelete,
                Some(Shortcut::Delete),
                on_server,
            ),
        ],
        attachments,
        vec![entry(
            RowEntry::RuleFromMail,
            Msg::MailViewMenuRule,
            None,
            true,
        )],
    ]
}
