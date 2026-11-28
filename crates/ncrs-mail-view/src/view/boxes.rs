//! The mailboxes: every account with its folders and counts, and the list of all inboxes first.

use iced::Element;
use ncrs_i18n::Msg;
use ncrs_ui_kit::nav_list::{nav_list, NavGroup, NavItem};

use crate::ctx::ViewCtx;
use crate::message::{Message, Scope};
use crate::state::State;
use crate::texts::state_word;

fn count_suffix(unread: usize) -> Option<String> {
    (unread > 0).then(|| unread.to_string())
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let unread_in_inboxes: usize = state
        .mailboxes()
        .iter()
        .filter(|mailbox| mailbox.is_inbox)
        .map(|mailbox| mailbox.unread)
        .sum();
    let mut groups = vec![NavGroup {
        head: ctx.lang.text(Msg::MailViewBoxes).to_owned(),
        mark: None,
        mark_alarm: false,
        items: vec![NavItem {
            label: ctx.lang.text(Msg::MailViewAllInboxes).to_owned(),
            suffix: count_suffix(unread_in_inboxes),
            chosen: state.boxes_cursor == 0,
            dimmed: false,
            on_press: Message::ChooseScope(Scope::AllInboxes),
        }],
    }];
    let mut accounts: Vec<&str> = Vec::new();
    for mailbox in state.mailboxes() {
        if !accounts.contains(&mailbox.account.as_str()) {
            accounts.push(&mailbox.account);
        }
    }
    for account in accounts {
        let first = state
            .mailboxes()
            .iter()
            .find(|mailbox| mailbox.account == account);
        let items = state
            .mailboxes()
            .iter()
            .enumerate()
            .filter(|(_, mailbox)| mailbox.account == account)
            .map(|(place, mailbox)| NavItem {
                label: mailbox.folder_label.clone(),
                suffix: count_suffix(mailbox.unread),
                chosen: state.boxes_cursor == place + 1,
                dimmed: false,
                on_press: Message::ChooseScope(Scope::Folder {
                    account: mailbox.account.clone(),
                    folder: mailbox.folder.clone(),
                }),
            })
            .collect();
        groups.push(NavGroup {
            head: first.map_or_else(String::new, |found| found.account_label.clone()),
            mark: state_word(&state.account_state(account))
                .map(|word| ctx.lang.text(word).to_owned()),
            mark_alarm: true,
            items,
        });
    }
    nav_list(groups, ctx.palette)
}
