//! Pages that are filled by hand and shown, for the screenshot generators.

use crate::app::App;
use crate::messages::ShownTab;

impl App {
    pub fn showing_monitor_for_test(mut self, monitor: ncrs_monitor::State) -> Self {
        self.monitor = monitor;
        self.shown_tab = ShownTab::Monitor;
        self
    }

    pub fn showing_notes_for_test(mut self, notes: ncrs_notes::State) -> Self {
        self.notes = notes;
        self.shown_tab = ShownTab::Notes;
        self
    }

    pub fn showing_repos_for_test(mut self, repos: ncrs_repos::State) -> Self {
        self.repos = Some(repos);
        self.shown_tab = ShownTab::Repos;
        self
    }

    /// The Repos tab as the Mac App Store build offers it: no write action.
    pub fn in_sandbox_build_for_test(mut self) -> Self {
        self.repos_read_only = true;
        self
    }

    pub fn showing_filing_for_test(mut self, filing: ncrs_filing_view::State) -> Self {
        self.filing_view = filing;
        self.shown_tab = ShownTab::Filing;
        self
    }
}

impl App {
    pub fn showing_space_for_test(mut self, space: ncrs_space_view::State) -> Self {
        self.space = Some(space);
        self.shown_tab = ShownTab::Space;
        self
    }
}

impl App {
    /// The clock the pictures stand on, and the home folder their paths are written under.
    pub fn at_demo_time_for_test(
        mut self,
        clock: std::sync::Arc<dyn ncrs_pipeline::Clock>,
        home: std::path::PathBuf,
    ) -> Self {
        self.wall_clock = clock;
        self.home = home;
        self
    }

    /// The mail tab on all inboxes, as the Mailboxes board shows it: the list in the left panel,
    /// the preview of mail `open` in the right one. `accounts` is the `[[mail.account]]` text.
    pub fn showing_mail_for_test(
        mut self,
        source: std::sync::Arc<dyn ncrs_mail_view::MailSource>,
        accounts: &str,
        open: i64,
        synced_at: std::time::SystemTime,
    ) -> Self {
        use crate::app::tests::support::shots::feed;
        use crate::app::{PanelSide, ShownTab};
        use ncrs_mail_view::{Job, Message as MailMessage, Mode, Scope};

        self.mail_accounts = crate::config::from_text(accounts)
            .expect("the accounts of the picture")
            .mail_accounts;
        self.mail_source = Some(source);
        self.mail = Some(ncrs_mail_view::State::new(Scope::AllInboxes, Mode::List));
        self.shown_tab = ShownTab::Panels;
        self.mail_side = PanelSide::Left;
        self.panels.active = PanelSide::Left;
        self.publish_key_state();
        feed(&mut self, Job::Boxes);
        let list = ncrs_mail_view::list_job(self.mail.as_ref().expect("the mail state"));
        feed(&mut self, list);
        let place = self
            .mail
            .as_ref()
            .expect("the mail state")
            .items()
            .iter()
            .position(|mail| mail.id == ncrs_index::DocumentId::from_number(open))
            .expect("the open mail is in the list");
        drop(self.update_mail(MailMessage::RowPressed(place)));
        feed(
            &mut self,
            Job::Body(ncrs_index::DocumentId::from_number(open)),
        );
        drop(self.update_mail(MailMessage::FiledToday(1)));
        if let Some(state) = self.mail.as_mut() {
            state.synced_at = Some(synced_at);
        }
        self
    }
}
