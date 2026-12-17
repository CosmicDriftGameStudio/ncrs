//! The board "After an action": the mail list of all inboxes after a delete, the plan of
//! "Einsortieren…" in the panel beside the list, and the question about a file that exists.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::futures::stream::BoxStream;
use ncrs_filing::sorting::PlannedFile;
use ncrs_index::{DocumentId, RuleId, RuleStage};
use ncrs_mail_view::{
    AddressHint, FilingFacts, FilingSuggestion, MailBody, MailEvent, MailItem, MailRef, MailSource,
    Mailbox, SourceError,
};

use super::acceptance_a::{self as board, BoardClock};
use crate::app::*;

/// The folder of the mail account the rules of the insurers move their mails to.
pub(in crate::app) const CONTRACTS: &str = "Verträge";

/// The mail of Hausverwaltung Kühn, whose one attachment the board has no body for.
pub(in crate::app) const HAUSVERWALTUNG: i64 = 3;

/// The board source, with rules that would move the mails of the plan.
#[derive(Debug)]
pub(in crate::app) struct Planning {
    pub inner: Arc<dyn MailSource>,
    pub suggestions: Vec<FilingSuggestion>,
}

/// A rule of its own (`rule`) that would move mail `number` to `folder`; `file` is what the
/// move writes for its attachment, when the plan has it.
pub(in crate::app) fn suggestion(
    number: i64,
    (rule, rule_name): (i64, &str),
    folder: &str,
    unchanged_oks: u32,
    file: Option<PlannedFile>,
) -> FilingSuggestion {
    FilingSuggestion {
        mail: board::id(number),
        rule: RuleId::from_number(rule),
        rule_name: rule_name.to_owned(),
        folder: folder.to_owned(),
        stage: RuleStage::WithOk,
        unchanged_oks,
        files: file.into_iter().collect(),
    }
}

/// The plan's view of `relative` in the target `name` at `folder`: there already when it lies on the
/// disk.
pub(in crate::app) fn planned(name: &str, folder: &Path, relative: &str) -> PlannedFile {
    let file = folder.join(relative);
    PlannedFile {
        already_there: file.exists(),
        file,
        target_name: name.to_owned(),
        target_folder: folder.to_path_buf(),
    }
}

/// A home folder in which `existing` (below it) lies already.
pub(in crate::app) fn home_with(existing: &[&str]) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("a home folder");
    for relative in existing {
        let path = home.path().join(relative);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(&path, b"x").expect("a file");
    }
    home
}

impl MailSource for Planning {
    fn mailboxes(&self) -> Result<Vec<Mailbox>, SourceError> {
        let mut boxes = self.inner.mailboxes()?;
        let privat = boxes
            .iter()
            .find(|mailbox| mailbox.account == board::PRIVAT)
            .cloned();
        if let Some(inbox) = privat {
            for folder in [board::INVOICES, CONTRACTS] {
                boxes.push(Mailbox {
                    folder: folder.to_owned(),
                    folder_label: folder.to_owned(),
                    is_inbox: false,
                    ..inbox.clone()
                });
            }
        }
        Ok(boxes)
    }

    fn list(&self, account: &str, folder: &str) -> Result<Vec<MailItem>, SourceError> {
        self.inner.list(account, folder)
    }

    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError> {
        self.inner.read(mail).or_else(|error| {
            if mail != board::id(HAUSVERWALTUNG) {
                return Err(error);
            }
            Ok(board::body(
                HAUSVERWALTUNG,
                "Hausverwaltung Kühn <info@hv-kuehn.example>",
                "privat@outlook.de",
                "Die Nebenkostenabrechnung 2025 liegt an.",
                vec![board::attachment("2", "Nebenkosten_2025.pdf", 96_000)],
                board::at(0, 14, 15),
            ))
        })
    }

    fn fetch_attachment(
        &self,
        mail: &MailRef,
        part: &str,
        folder: &Path,
    ) -> Result<PathBuf, SourceError> {
        self.inner.fetch_attachment(mail, part, folder)
    }

    fn delete(&self, mail: &MailRef) -> Result<(), SourceError> {
        self.inner.delete(mail)
    }

    fn move_to(&self, mail: &MailRef, folder: &str) -> Result<(), SourceError> {
        self.inner.move_to(mail, folder)
    }

    fn restore(&self, mail: &MailRef, now_in: Option<&str>) -> Result<(), SourceError> {
        self.inner.restore(mail, now_in)
    }

    fn mark_seen(&self, mail: &MailRef) -> Result<(), SourceError> {
        self.inner.mark_seen(mail)
    }

    fn suggest_filing(
        &self,
        mails: &[MailRef],
        _facts: &FilingFacts,
    ) -> Result<Vec<FilingSuggestion>, SourceError> {
        Ok(self
            .suggestions
            .iter()
            .filter(|found| mails.iter().any(|mail| mail.id == found.mail))
            .cloned()
            .collect())
    }

    fn send(
        &self,
        outgoing: &ncrs_mail::Outgoing,
        progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<ncrs_mail::Sent, ncrs_mail::NotSent> {
        self.inner.send(outgoing, progress)
    }

    fn save_draft(
        &self,
        outgoing: &ncrs_mail::Outgoing,
    ) -> Result<ncrs_mail::DraftRef, SourceError> {
        self.inner.save_draft(outgoing)
    }

    fn address_suggestions(&self, prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        self.inner.address_suggestions(prefix)
    }

    fn watch(&self, account: &str, folder: &str) -> BoxStream<'static, MailEvent> {
        self.inner.watch(account, folder)
    }
}

/// The mail tab on all inboxes with the mailboxes and the list read, 1740×1130, 14:20.
pub(in crate::app) fn inboxes_app(suggestions: Vec<FilingSuggestion>) -> App {
    let source: Arc<dyn MailSource> = Arc::new(Planning {
        inner: super::acceptance_watch::counting_the_dots(board::all_inboxes_board()).shared(),
        suggestions,
    });
    let mut app = super::shots::mail_board_app();
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = crate::config::from_text(board::THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.mail_source = Some(Arc::clone(&source));
    app.hermes.filing_config.mail_sources = [board::PRIVAT, board::GMAIL]
        .into_iter()
        .map(|account| ncrs_config::config::MailSourceSetting {
            source: ncrs_intake::MailSortSource {
                account: account.to_owned(),
                folder: board::INBOX.to_owned(),
                include: String::new(),
                exclude: String::new(),
                targets: vec![ncrs_index::TargetId::main()],
                watch: true,
            },
            paused: None,
        })
        .collect();
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    if let Some(state) = app.mail.as_mut() {
        state.preview_open = true;
    }
    app.publish_key_state();
    feed(&mut app, ncrs_mail_view::Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list);
    drop(app.update_mail(ncrs_mail_view::Message::FiledToday(1)));
    app.mail.as_mut().unwrap().synced_at = Some(board::at(0, 14, 19));
    app
}

pub(in crate::app) use super::shots::feed;

pub(in crate::app) fn go_to(app: &mut App, number: i64) {
    let place = app
        .mail
        .as_ref()
        .unwrap()
        .items()
        .iter()
        .position(|mail| mail.id == board::id(number))
        .unwrap();
    drop(app.update_mail(ncrs_mail_view::Message::RowPressed(place)));
    feed(app, ncrs_mail_view::Job::Body(board::id(number)));
}

/// "Einsortieren…" asked and answered by the filing.
pub(in crate::app) fn ask_for_the_plan(app: &mut App) {
    drop(app.update_mail(ncrs_mail_view::Message::File));
    let ask = app.mail.as_ref().unwrap().filing().unwrap();
    let job = ncrs_mail_view::Job::Filing {
        round: ask.round,
        mails: ask.mails.clone(),
        facts: FilingFacts {
            access: None,
            sources: Vec::new(),
        },
    };
    feed(app, job);
}

/// A filing target `name` below `parent`.
pub(in crate::app) fn target_in(parent: &Path, name: &str) -> ncrs_config::config::TargetSetting {
    ncrs_config::config::TargetSetting {
        target: ncrs_intake::SortTarget {
            id: ncrs_index::TargetId::new(&name.to_lowercase().replace('ü', "ue"))
                .expect("a target id"),
            name: name.to_owned(),
            path: parent.join(name),
            own_volume: None,
        },
        paused: None,
    }
}

fn file_in(
    folder: &str,
    name: &str,
    kilobytes: u64,
    modified: Option<std::time::SystemTime>,
) -> fs::FileEntry {
    fs::FileEntry {
        name: name.into(),
        path: PathBuf::from(folder).join(name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: kilobytes * 1000,
        modified,
        folder_size: None,
        details: Default::default(),
    }
}

/// The left panel shows `~/Downloads` with the attachment `Abschlag_2026-12.pdf`, and the target
/// folder of the right panel has a file of that name already.
pub(in crate::app) fn downloads_and_a_file_of_the_same_name(app: &mut App) {
    const DOWNLOADS: &str = "/home/test/Downloads";
    let parent = fs::FileEntry {
        is_dir: true,
        is_parent: true,
        size: 0,
        ..file_in(DOWNLOADS, "..", 0, None)
    };
    app.panels.left.path = PathBuf::from(DOWNLOADS);
    app.panels.left.entries = std::iter::once(parent)
        .chain(
            [
                ("Abschlag_2026-12.pdf", 48, (11, 27)),
                ("Kontoauszug_2026-11.pdf", 61, (11, 26)),
                ("ncrs-1.7.0-macos.dmg", 18_400, (11, 22)),
                ("Reiseplan_Lissabon.pdf", 220, (11, 20)),
            ]
            .map(|(name, kilobytes, (month, day))| {
                file_in(
                    DOWNLOADS,
                    name,
                    kilobytes,
                    super::acceptance_c::local(month, day, 9, 0),
                )
            }),
        )
        .collect();
    app.panels.left.selected = 1;
    let right = &mut app.panels.right;
    let folder = right.path.to_string_lossy().into_owned();
    right.entries.push(file_in(
        &folder,
        "Abschlag_2026-12.pdf",
        47,
        super::acceptance_c::local(11, 22, 9, 0),
    ));
}
