//! Changed mail accounts: the source is built anew and an open mail tab starts over in place.

use crate::app::mail::MailLastRead;
use crate::app::*;
use ncrs_mail_view::Scope;

impl App {
    /// The accounts changed: the source is built anew, and an open tab starts over on it.
    pub(in crate::app) fn replace_mail_accounts(
        &mut self,
        accounts: Vec<ncrs_config::config::MailAccount>,
    ) -> Task<Message> {
        self.mail_accounts = accounts;
        self.mail_last_read = MailLastRead {
            generation: self.mail_last_read.generation + 1,
            ..MailLastRead::default()
        };
        self.mail_source = None;
        self.restart_mail()
    }

    /// An open mail tab starts over on the current source, in its folder while its account is
    /// still there. A change saved on the settings page must leave the page and the mail's panel
    /// as they are.
    pub(in crate::app) fn restart_mail(&mut self) -> Task<Message> {
        let Some(open) = self.mail.take() else {
            return Task::none();
        };
        let scope = match open.scope() {
            Scope::Folder { account, .. }
                if self.mail_accounts.iter().any(|known| &known.id == account) =>
            {
                open.scope().clone()
            }
            _ => Scope::AllInboxes,
        };
        let (shown_tab, mail_side, active) = (self.shown_tab, self.mail_side, self.panels.active);
        self.panels.active = mail_side;
        let task = self.start_mail_after(Some(open), |ctx| ncrs_mail_view::open(scope, ctx));
        self.panels.active = active;
        self.shown_tab = shown_tab;
        task
    }
}
