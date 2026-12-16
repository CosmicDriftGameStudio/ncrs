//! The activity page of the settings: what waits for the user, the runs by day and the rules that
//! file mail, with a detail pane beside the list that follows the cursor. Pure view over
//! [`ActivityPage`].
//!
//! The list and the keyboard rows are built together: every row the keyboard reaches has an
//! [`Entry`] at the same place, so the detail pane can say what the cursor stands on.

use std::path::Path;
use std::time::{Duration, SystemTime};

use iced::Element;
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{ActivityBatch, ActivityMail, MailRun};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{BatchId, BatchKind, RuleId};
use ncrs_ui_kit::activity_rows::{
    mail_run_row, question_row, stacked_question, summary_row, ChipTone, InlineQuestion,
    MailRunOutcome, MailRunRow, QuestionTone,
};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};

use crate::activity_page::{ActivityPage, ActivityView, MailSyncLine, RuleQuestion};
use crate::automatic_ask::AutomaticAsk;
use crate::hermes_status::HermesStatus;
use crate::message::{ActivityMessage, Message};
use crate::ui::activity_preview::{
    files_text, mails_text, undo_mail_preview, undo_preview, undo_senders,
};

mod buttons;
mod detail;
mod list;
mod questions;
mod rules_view;
mod stayed;

pub use detail::{detail, detail_messages};
pub use list::{header, FILTER_FIELD_ID};
#[cfg(test)]
use questions::rule_question_reason;
use questions::{undo_mail_question, undo_question};

/// A run lists this many files; the rest is a count.
const MAX_FILES_SHOWN: usize = 50;
const FOLDER_CHARS: usize = 60;
const SEGMENT_SEPARATOR: &str = " \u{b7} ";

/// What a row the keyboard reaches stands for; the detail pane shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    RuleQuestion,
    /// What waits in the plan.
    Plan,
    /// Hermes' questions about single files.
    Files,
    /// A mailbox with trouble, by its place in the list of troubles.
    Mailbox(usize),
    ReadErrors,
    /// The head of a day, by its day number.
    Day(i64),
    Run(BatchId),
    /// The line of the runs older than the ones listed.
    Older,
    Rule(RuleId),
}

/// One row of the list and what it stands for when the keyboard reaches it.
pub(in crate::ui::activity) struct Item<'a> {
    row: SettingRow<'a, Message>,
    entry: Option<Entry>,
}

impl<'a> Item<'a> {
    fn plain(row: SettingRow<'a, Message>) -> Self {
        Self { row, entry: None }
    }

    fn of(row: SettingRow<'a, Message>, entry: Entry) -> Self {
        Self {
            row,
            entry: Some(entry),
        }
    }
}

/// The groups of the list and the entries of its keyed rows, in the order of the rows.
pub struct Board<'a> {
    pub groups: Vec<Group<'a, Message>>,
    /// One per keyed row, so the row the cursor is on finds its entry by its number.
    pub entries: Vec<Option<Entry>>,
}

impl std::fmt::Debug for Board<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Board")
            .field("entries", &self.entries)
            .finish_non_exhaustive()
    }
}

impl<'a> Board<'a> {
    fn push(&mut self, intro: Option<String>, title: String, items: Vec<Item<'a>>) {
        let mut rows = Vec::new();
        for item in items {
            if item.row.key.is_some() {
                self.entries.push(item.entry);
            }
            rows.push(item.row);
        }
        self.groups.push(Group { intro, title, rows });
    }
}

pub fn board<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    ask: Option<&AutomaticAsk>,
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Board<'a> {
    let mut board = Board {
        groups: Vec::new(),
        entries: Vec::new(),
    };
    board.push(
        Some(lang.text(Msg::ActivityPageIntro).to_owned()),
        String::new(),
        list::head_items(state, status, filing, lang, palette),
    );
    match state.view() {
        ActivityView::Journal => {
            let waiting = list::waiting_items(state, status, lang, palette);
            if !waiting.is_empty() {
                let title = format!(
                    "{} {}",
                    lang.text(Msg::ActivityPageWaitingHead),
                    lang.text(Msg::ActivityPageWaitingPinned)
                );
                board.push(None, title, waiting);
            }
            board.push(
                None,
                String::new(),
                list::journal_items(state, home, lang, palette),
            );
        }
        ActivityView::Rules => {
            board.push(
                None,
                String::new(),
                rules_view::items(state, ask, lang, palette),
            );
        }
    }
    board
}

/// The groups of the list, for the keyboard rows of the page.
pub fn groups<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    ask: Option<&AutomaticAsk>,
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    board(state, status, ask, filing, home, lang, palette).groups
}

pub(in crate::ui) fn send(message: ActivityMessage) -> Message {
    Message::Activity(message)
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn folder_of(path: &Path, home: &Path) -> String {
    format::ellipsize_middle(
        &path
            .parent()
            .map_or_else(String::new, |parent| format::home_relative(parent, home)),
        FOLDER_CHARS,
    )
}

/// "PDF ~/Documents/…/file.pdf": the type of the file and its place under the home folder.
fn typed_path(path: &Path, home: &Path) -> String {
    let kind = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    let place = format::home_relative(path, home);
    if kind.is_empty() {
        place
    } else {
        format!("{kind} {place}")
    }
}

fn seconds_to_time(seconds: i64) -> Option<SystemTime> {
    u64::try_from(seconds)
        .ok()
        .map(|moment| SystemTime::UNIX_EPOCH + Duration::from_secs(moment))
}

/// "Lauf rückgängig gemacht." or, when exactly one mail was taken back, which mail and what became of
/// its files.
pub(in crate::ui) fn undone_text(
    result: &crate::activity_page::UndoResult,
    lang: Language,
) -> String {
    let Some(mail) = &result.mail else {
        return lang.text(Msg::ActivityPageUndoDone).to_owned();
    };
    let (message, files) = if result.trashed > 0 {
        (
            if cfg!(target_os = "windows") {
                Msg::ActivityPageUndoneMailTrashedWindows
            } else {
                Msg::ActivityPageUndoneMailTrashed
            },
            files_text(result.trashed, lang),
        )
    } else {
        (Msg::ActivityPageUndoneMail, String::new())
    };
    fill_template(
        lang.text(message),
        &[
            ("{sender}", &mail.sender),
            ("{subject}", &mail.subject),
            ("{files}", &files),
        ],
    )
}

/// "Regel Telekom" for each rule of a run of one rule; "Plan Alle Posteingänge" for a run confirmed in
/// the plan, whose names are the plan's.
pub(in crate::ui) fn rule_parts(mail: &MailRun, lang: Language) -> Vec<String> {
    if mail.is_plan {
        let names: Vec<&str> = mail.rules.iter().map(|(_, name)| name.as_str()).collect();
        return vec![fill_template(
            lang.text(Msg::ActivityPagePlanNamed),
            &[("{name}", &names.join(", "))],
        )];
    }
    mail.rules
        .iter()
        .map(|(_, name)| fill_template(lang.text(Msg::ActivityPageRuleNamed), &[("{name}", name)]))
        .collect()
}

/// A mail of an undone run is taken back unless its file stayed where it was: that one still counts
/// as filed.
pub(in crate::ui) fn mail_is_taken_back(
    state: &ActivityPage,
    batch: &ActivityBatch,
    mail: &ActivityMail,
) -> bool {
    let file_stayed = mail.files.iter().any(|file| {
        batch.stayed.contains(file)
            || state
                .result()
                .is_some_and(|result| result.stayed.contains(file))
    });
    (mail.is_undone || batch.undone) && !file_stayed
}

fn mail_rows<'a>(
    keys: &buttons::DetailButtons,
    state: &ActivityPage,
    batch: &ActivityBatch,
    mails: &[ActivityMail],
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let mut rows = Vec::new();
    for mail in mails.iter().take(MAX_FILES_SHOWN) {
        rows.push(mail_row(state, batch, mail, home, lang, palette));
        let asked_here = state
            .asked_mail()
            .is_some_and(|(_, asked)| asked.mail == mail.mail);
        if asked_here {
            rows.push(question_row(undo_mail_question(
                keys, state, mail, home, lang, palette,
            )));
        }
    }
    if mails.len() > MAX_FILES_SHOWN {
        rows.push(more_row(mails.len() - MAX_FILES_SHOWN, lang));
    }
    rows
}

fn mail_row<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    mail: &ActivityMail,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let account = state.account_name(&mail.account).to_owned();
    let mail_part = match &mail.moved {
        Some(moved) if moved.is_back => format!(
            "{} {}",
            lang.text(Msg::ActivityPageMailBack),
            moved.from_folder
        ),
        Some(moved) => fill_template(
            lang.text(Msg::ActivityPageMailMovedTo),
            &[("{account}", &account), ("{folder}", &moved.to_folder)],
        ),
        None => lang.text(Msg::ActivityPageMailStays).to_owned(),
    };
    let files = mail
        .files
        .iter()
        .map(|path| typed_path(path, home))
        .collect::<Vec<_>>()
        .join(", ");
    let is_taken_back = mail_is_taken_back(state, batch, mail);
    let outcome = if is_taken_back {
        let place = match &mail.moved {
            Some(moved) => format!("{account} \u{203a} {}", moved.from_folder),
            None => account.clone(),
        };
        let file = mail
            .files
            .first()
            .map(|path| file_name(path))
            .unwrap_or_default();
        let windows = cfg!(target_os = "windows");
        let (message, time) = match (batch.undone_at, windows) {
            (Some(at), false) => (Msg::ActivityPageMailTakenBack, state.short_time(at, lang)),
            (Some(at), true) => (
                Msg::ActivityPageMailTakenBackWindows,
                state.short_time(at, lang),
            ),
            (None, false) => (Msg::ActivityPageMailTakenBackUntimed, String::new()),
            (None, true) => (Msg::ActivityPageMailTakenBackUntimedWindows, String::new()),
        };
        MailRunOutcome::TakenBack {
            text: fill_template(
                lang.text(message),
                &[("{time}", &time), ("{file}", &file), ("{place}", &place)],
            ),
        }
    } else {
        MailRunOutcome::Filed {
            word: state_label(HermesFileState::Filed, lang).to_owned(),
            details: vec![files, mail_part],
        }
    };
    let mut buttons = vec![RowButton::new(
        lang.text(Msg::ActivityPageShowMail),
        Some(send(ActivityMessage::ShowMail(mail.mail))),
        Tone::Secondary,
    )];
    if let (Some(path), false) = (mail.files.first(), is_taken_back) {
        buttons.push(RowButton::new(
            lang.text(Msg::HermesPagesShowFile),
            Some(send(ActivityMessage::ShowFile(path.clone()))),
            Tone::Secondary,
        ));
    }
    if !is_taken_back {
        buttons.push(RowButton::new(
            lang.text(Msg::ActivityPageUndoMail),
            (!state.is_undoing()).then(|| {
                send(ActivityMessage::AskUndoMail {
                    run: batch.run,
                    mail: mail.mail,
                })
            }),
            Tone::Secondary,
        ));
    }
    mail_run_row(
        MailRunRow {
            heading: format!("{} \u{b7} {}", mail.sender, mail.subject),
            account,
            outcome,
            buttons,
        },
        palette,
    )
}

fn more_row<'a>(rest: usize, lang: Language) -> SettingRow<'a, Message> {
    SettingRow::adding(
        Some(fill_template(
            lang.text(Msg::HermesPagesMoreFiles),
            &[("{count}", &format::grouped(rest as u64, lang))],
        )),
        None,
        Vec::new(),
    )
    .indented()
}

/// The folder every file of a run came from, when it is one.
fn common_source(batch: &ActivityBatch, home: &Path) -> Option<String> {
    let first = batch.moves.first()?.0.parent()?;
    batch
        .moves
        .iter()
        .all(|(from, _)| from.parent() == Some(first))
        .then(|| format::home_relative(first, home))
}

fn move_rows<'a>(
    batch: &ActivityBatch,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let mut rows: Vec<SettingRow<'a, Message>> = batch
        .moves
        .iter()
        .take(MAX_FILES_SHOWN)
        .map(|(from, to)| {
            SettingRow::listed_buttons(
                file_name(to),
                Some(format!(
                    "{} \u{2192} {}",
                    folder_of(from, home),
                    folder_of(to, home)
                )),
                None,
                vec![RowButton::new(
                    lang.text(Msg::HermesPagesShowFile),
                    Some(send(ActivityMessage::ShowFile(to.clone()))),
                    Tone::Secondary,
                )],
                palette,
            )
            .indented()
        })
        .collect();
    if batch.moves.len() > MAX_FILES_SHOWN {
        rows.push(more_row(batch.moves.len() - MAX_FILES_SHOWN, lang));
    }
    rows
}

fn kind_text(kind: BatchKind) -> Msg {
    match kind {
        BatchKind::Filing => Msg::ActivityPageKindFiling,
        BatchKind::Hermes => Msg::ActivityPageKindHermes,
        BatchKind::Reorganisation => Msg::ActivityPageKindReorganisation,
    }
}

/// The word that heads a run: "Einsortiert", "Umgeräumt", "Nach deinem OK ausgeführt".
fn run_kind_text(batch: &ActivityBatch, lang: Language) -> &'static str {
    lang.text(
        batch
            .mail
            .as_ref()
            .map_or_else(|| kind_text(batch.kind), |_| Msg::ActivityPageKindMail),
    )
}

#[cfg(test)]
mod tests;
