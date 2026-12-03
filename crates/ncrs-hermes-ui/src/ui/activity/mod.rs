//! The activity page of the settings: what Hermes does now, in the words of
//! the status line, and the latest runs that moved files with what they
//! moved. Pure view over [`ActivityPage`].

use std::path::Path;
use std::time::{Duration, SystemTime};

use iced::Element;
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{ActivityBatch, ActivityMail, MailRun};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{BatchKind, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::activity_rows::{
    inline_question, mail_run_row, notice_row, question_row, run_row, summary_row, trouble_row,
    ChipTone, InlineQuestion, MailRunOutcome, MailRunRow, NoticeRow, QuestionTone, RunRow,
};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};

use crate::activity_page::{ActivityPage, MailSyncLine, RuleQuestion};
use crate::automatic_ask::AutomaticAsk;
use crate::hermes_status::HermesStatus;
use crate::message::{ActivityMessage, Message};
use crate::ui::activity_preview::{
    files_text, mails_text, undo_mail_preview, undo_preview, undo_senders,
};
use crate::ui::activity_stages::stage_rows;
#[cfg(test)]
use questions::rule_question_reason;
use questions::{rule_question, undo_mail_question, undo_question};

mod questions;

/// A run lists this many files; the rest is a count.
const MAX_FILES_SHOWN: usize = 50;
const FOLDER_CHARS: usize = 60;
const SEGMENT_SEPARATOR: &str = " \u{b7} ";
const DETAIL_GAP: &str = "  ";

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

fn send(message: ActivityMessage) -> Message {
    Message::Activity(message)
}

/// The first word of a title in capitals, what follows it as it is: "VERLAUF · neueste zuerst".
fn heading(title: &str) -> String {
    match title.split_once(SEGMENT_SEPARATOR) {
        Some((first, rest)) => format!("{}{SEGMENT_SEPARATOR}{rest}", first.to_uppercase()),
        None => title.to_uppercase(),
    }
}

pub fn groups<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    ask: Option<&AutomaticAsk>,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let mut groups = Vec::new();
    if let Some(summary) = summary_row_of(state, status, lang, palette) {
        groups.push(Group {
            intro: None,
            title: String::new(),
            rows: vec![summary],
        });
    }
    groups.extend([
        Group {
            intro: None,
            title: heading(lang.text(Msg::ActivityPageGroupNow)),
            rows: now_rows(state, status, lang, palette),
        },
        Group {
            intro: None,
            title: heading(lang.text(Msg::ActivityPageGroupJournal)),
            rows: journal_rows(state, home, lang, palette),
        },
    ]);
    if !state.stages().is_empty() {
        groups.push(Group {
            intro: Some(fill_template(
                lang.text(Msg::ActivityPageStagesNote),
                &[("{count}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string())],
            )),
            title: heading(&fill_template(
                lang.text(Msg::ActivityPageGroupStages),
                &[
                    ("{count}", &state.stages().len().to_string()),
                    (
                        "{automatic}",
                        &state
                            .stages()
                            .iter()
                            .filter(|stage| stage.mail.stage == RuleStage::Automatic)
                            .count()
                            .to_string(),
                    ),
                ],
            )),
            rows: stage_rows(state, ask, lang, palette),
        });
    }
    groups
}

/// The status line and under it the mailboxes: the plan, the way to the Accounts page and the
/// accounts with trouble.
fn now_rows<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let mut rows = Vec::new();
    if let Some(sync) = state.mail_sync() {
        rows.push(SettingRow::text(
            mail_sync_text(sync, lang),
            None,
            iced::widget::Space::new().into(),
        ));
    }
    rows.push(now_row(status, state.mail_sync().is_some(), lang, palette));
    let waiting = status.map_or(0, |known| known.waiting);
    if !state.mailbox_trouble().is_empty() || state.mail_synced_at().is_some() {
        let mut links = Vec::new();
        if waiting > 0 {
            links.push(RowButton::new(
                lang.text(Msg::ActivityPageShowPlan),
                Some(send(ActivityMessage::OpenWaiting)),
                Tone::Secondary,
            ));
        }
        links.push(RowButton::new(
            lang.text(Msg::ActivityPageOpenAccounts),
            Some(send(ActivityMessage::OpenAccounts)),
            Tone::Secondary,
        ));
        let synced = state.mail_synced_at().map(|at| {
            fill_template(
                lang.text(Msg::MailViewStatusSynced),
                &[("{time}", &format::clock_minutes(Some(at)))],
            )
        });
        let lead_word = lang
            .text(Msg::ActivityPageMailboxTrouble)
            .replace("{trouble}", "")
            .trim_end()
            .to_owned();
        let planned = (state.mail_planned() > 0).then(|| {
            fill_template(
                lang.text(Msg::MailViewHintPlanned),
                &[(
                    "{count}",
                    &format::grouped(state.mail_planned() as u64, lang),
                )],
            )
        });
        let facts: Vec<String> = synced.into_iter().chain(planned).collect();
        let lead = match (facts.is_empty(), state.mailbox_trouble().is_empty()) {
            (true, _) => lead_word,
            (false, true) => format!("{lead_word} {}", facts.join(SEGMENT_SEPARATOR)),
            (false, false) => format!(
                "{lead_word} {} {SEGMENT_SEPARATOR}",
                facts.join(SEGMENT_SEPARATOR)
            ),
        };
        let troubles = state
            .mailbox_trouble()
            .iter()
            .map(|trouble| (trouble.clone(), send(ActivityMessage::OpenAccounts)))
            .collect();
        rows.push(trouble_row(lead, troubles, links, palette));
    }
    rows
}

/// "Privat: Abgleich 412 von 2.876 · etwa 6 min".
fn mail_sync_text(sync: &MailSyncLine, lang: Language) -> String {
    let count = fill_template(
        lang.text(Msg::MailViewStatusSync),
        &[
            ("{account}", &sync.account_label),
            ("{done}", &format::grouped(sync.done as u64, lang)),
            ("{of}", &format::grouped(sync.of as u64, lang)),
        ],
    );
    match sync.minutes_left {
        Some(minutes) => format!(
            "{count}{SEGMENT_SEPARATOR}{}",
            fill_template(
                lang.text(Msg::JobMailSyncEta),
                &[("{minutes}", &minutes.to_string())],
            )
        ),
        None => count,
    }
}

fn open_waiting_text(count: usize, lang: Language) -> String {
    if count == 1 {
        return lang.text(Msg::ActivityPageOpenWaitingOne).to_owned();
    }
    fill_template(
        lang.text(Msg::ActivityPageOpenWaitingOther),
        &[("{count}", &format::grouped(count as u64, lang))],
    )
}

/// The status line, with the numbers that have a page of their own as links.
fn now_row<'a>(
    status: Option<HermesStatus>,
    reading_mails: bool,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let Some(known) = status else {
        return said(
            lang.text(Msg::ActivityPageOff).to_owned(),
            Vec::new(),
            palette,
        );
    };
    let link = |count: usize, text: String, message: ActivityMessage| {
        (count > 0).then(|| RowButton::new(text, Some(send(message)), Tone::Secondary))
    };
    let links = [
        link(
            known.waiting,
            open_waiting_text(known.waiting, lang),
            ActivityMessage::OpenWaiting,
        ),
        link(
            known.failed,
            fill_template(
                lang.text(Msg::ActivityPageLinkErrors),
                &[("{count}", &format::grouped(known.failed as u64, lang))],
            ),
            ActivityMessage::OpenReadErrors,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let line = if reading_mails {
        known.activity_line_reading_mails(lang)
    } else {
        known.activity_line(lang)
    };
    said(line, links, palette)
}

/// A row that is its `line` and the `links`; the line stands as the label, so
/// no empty label line is left above it.
fn said<'a>(
    line: String,
    links: Vec<RowButton<Message>>,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    // A row without links is a note, which shows its `empty` text and not the label.
    let note = links.is_empty().then(|| line.clone());
    SettingRow {
        label: line,
        ..SettingRow::adding_buttons(note, None, links, palette)
    }
}

fn journal_rows<'a>(
    state: &ActivityPage,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    if let Some(problem) = state.problem() {
        return vec![SettingRow::adding(
            Some(String::new()),
            Some(problem.to_owned()),
            Vec::new(),
        )];
    }
    if state.is_loading() {
        return vec![SettingRow::adding(
            Some(lang.text(Msg::HermesPagesLoading).to_owned()),
            None,
            Vec::new(),
        )];
    }
    if state.batches().is_empty() {
        return vec![SettingRow::adding(
            Some(lang.text(Msg::ActivityPageNone).to_owned()),
            None,
            Vec::new(),
        )];
    }
    let mut rows = Vec::new();
    rows.extend(result_row(state, home, lang, palette));
    let question_after = rule_question_run(state);
    if question_after.is_none() {
        if let Some(question) = state.question() {
            rows.push(question_row(rule_question(state, question, lang, palette)));
        }
    }
    for batch in state.batches() {
        rows.push(batch_row(state, batch, home, lang, palette));
        if state
            .asked_batch()
            .is_some_and(|asked| asked.run == batch.run)
        {
            rows.push(question_row(undo_question(state, batch, lang, palette)));
        }
        if state.is_folded_open(batch.run) {
            rows.extend(detail_rows(state, batch, home, lang, palette));
        }
        if question_after == Some(batch.run) {
            if let Some(question) = state.question() {
                rows.push(question_row(rule_question(state, question, lang, palette)));
            }
        }
    }
    if state.has_older_runs() {
        rows.push(older_runs_row(state, lang, palette));
    }
    rows
}

/// The run the question about a rule opens under: the newest taken-back run of that rule.
fn rule_question_run(state: &ActivityPage) -> Option<ncrs_index::BatchId> {
    let question = state.question()?;
    state
        .batches()
        .iter()
        .find(|batch| {
            batch.undone
                && batch
                    .mail
                    .as_ref()
                    .is_some_and(|run| run.rules.iter().any(|(rule, _)| *rule == question.rule))
        })
        .map(|batch| batch.run)
}

fn older_runs_row<'a>(
    state: &ActivityPage,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let oldest = state.oldest_run_at().and_then(seconds_to_time);
    let line = fill_template(
        lang.text(Msg::ActivityPageOlderRuns),
        &[("{date}", &format::day_in(oldest, lang))],
    );
    said(
        line,
        vec![RowButton::new(
            lang.text(Msg::ActivityPageShowAll),
            Some(send(ActivityMessage::ShowAll)),
            Tone::Secondary,
        )],
        palette,
    )
}

fn seconds_to_time(seconds: i64) -> Option<SystemTime> {
    u64::try_from(seconds)
        .ok()
        .map(|moment| SystemTime::UNIX_EPOCH + Duration::from_secs(moment))
}

/// The summary at the top: what was filed since the oldest run listed, what waits for the
/// user, and the dim rest.
fn summary_row_of<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    lang: Language,
    palette: &Palette,
) -> Option<SettingRow<'a, Message>> {
    let (mut automatic, mut with_ok, mut undone_mails, mut file_only): (u64, u64, u64, u64) =
        (0, 0, 0, 0);
    let mut any_mail_run = false;
    for batch in state.batches() {
        let Some(mail) = batch.mail.as_ref() else {
            file_only += batch.moves.len() as u64;
            continue;
        };
        any_mail_run = true;
        let taken_back = mail
            .mails
            .iter()
            .filter(|listed| mail_is_taken_back(state, batch, listed))
            .count() as u64;
        undone_mails += taken_back;
        if batch.undone && taken_back == mail.mails.len() as u64 {
            continue;
        }
        let still_filed = mail.mails.len() as u64 - taken_back;
        if mail.automatic {
            automatic += still_filed;
        } else {
            with_ok += still_filed;
        }
    }
    let oldest = state
        .batches()
        .iter()
        .filter(|batch| batch.mail.is_some())
        .map(|batch| batch.at)
        .min()?;
    if !any_mail_run {
        return None;
    }
    let mut main = fill_template(
        lang.text(Msg::ActivityPageSummary),
        &[
            ("{date}", &state.short_day(oldest, lang)),
            ("{automatic}", &format::grouped(automatic, lang)),
            ("{with_ok}", &format::grouped(with_ok, lang)),
        ],
    );
    let waiting = status.map_or(0, |known| known.waiting);
    if waiting > 0 {
        main = format!(
            "{main}, {}",
            fill_template(
                lang.text(Msg::ActivityPageSummaryWaiting),
                &[("{count}", &format::grouped(waiting as u64, lang))],
            )
        );
    }
    let mut rest_parts = Vec::new();
    if undone_mails > 0 {
        rest_parts.push(fill_template(
            lang.text(Msg::ActivityPageSummaryUndone),
            &[("{count}", &format::grouped(undone_mails, lang))],
        ));
    }
    if state.mail_planned() > 0 {
        rest_parts.push(fill_template(
            lang.text(Msg::MailViewHintPlanned),
            &[(
                "{count}",
                &format::grouped(state.mail_planned() as u64, lang),
            )],
        ));
    }
    if file_only > 0 {
        rest_parts.push(fill_template(
            lang.text(Msg::ActivityPageSummaryFiles),
            &[("{count}", &format::grouped(file_only, lang))],
        ));
    }
    let rest = if rest_parts.is_empty() {
        String::new()
    } else {
        format!("\u{b7} {}", rest_parts.join(SEGMENT_SEPARATOR))
    };
    Some(summary_row(main, rest, palette))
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

/// What the last undo came to; a file that stayed is named and can be shown.
fn result_row<'a>(
    state: &ActivityPage,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Option<SettingRow<'a, Message>> {
    let result = state.result()?;
    let mut text = match result.stayed.as_slice() {
        [] => undone_text(result, lang),
        [first, rest @ ..] => {
            let (message, reason) = if rest.is_empty() {
                (
                    Msg::ActivityPageUndoStayed,
                    Msg::ActivityPageUndoStayedReasonOne,
                )
            } else {
                (
                    Msg::ActivityPageUndoStayedMany,
                    Msg::ActivityPageUndoStayedReasonMany,
                )
            };
            let _ = first;
            format!(
                "{} {}",
                fill_template(
                    lang.text(message),
                    &[("{files}", &files_text(result.stayed.len(), lang))],
                ),
                lang.text(reason)
            )
        }
    };
    if result.mails_left > 0 {
        text = format!(
            "{text} {}",
            fill_template(
                lang.text(Msg::ActivityPageUndoMailsLeft),
                &[("{mails}", &mails_text(result.mails_left, lang))],
            )
        );
    }
    let first = result.stayed.first();
    let buttons = first
        .map(|path| {
            RowButton::new(
                lang.text(Msg::HermesPagesShowFile),
                Some(send(ActivityMessage::ShowFile(path.clone()))),
                Tone::Secondary,
            )
        })
        .into_iter()
        .collect();
    Some(notice_row(
        NoticeRow {
            text,
            settled: result.stayed.is_empty() && result.mails_left == 0,
            detail: first.map(|path| {
                format!(
                    "{}{SEGMENT_SEPARATOR}{}",
                    file_name(path),
                    folder_of(path, home)
                )
            }),
            buttons,
        },
        palette,
    ))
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

fn batch_row<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let mut detail_parts = Vec::new();
    let mut chip = None;
    if let Some(mail) = &batch.mail {
        chip = Some(if mail.automatic {
            (
                lang.text(Msg::ActivityPageStageAutomatic).to_owned(),
                ChipTone::Success,
            )
        } else {
            (
                lang.text(Msg::ActivityPageStageWithOk).to_owned(),
                ChipTone::Plain,
            )
        });
        detail_parts.extend(rule_parts(mail, lang));
    }
    if let (None, BatchKind::Hermes, Some(name)) = (&batch.mail, batch.kind, &batch.name) {
        detail_parts.push(format!("\u{201e}{name}\u{201c}"));
    } else if batch.mail.is_none() {
        detail_parts.extend(common_source(batch, home).map(|folder| {
            fill_template(
                lang.text(Msg::ActivityPageRunFrom),
                &[("{folder}", &folder)],
            )
        }));
    }
    detail_parts.push(state.short_time(batch.at, lang));
    let mut detail = detail_parts.join(DETAIL_GAP);
    if batch.undone {
        let undone_at = batch
            .undone_at
            .map(|at| state.short_time(at, lang))
            .unwrap_or_default();
        let stayed = !batch.stayed.is_empty()
            || state
                .result()
                .is_some_and(|result| batch.moves.iter().any(|(_, to)| result.stayed.contains(to)));
        let stayed_count = if batch.stayed.is_empty() {
            state.result().map_or(0, |result| {
                batch
                    .moves
                    .iter()
                    .filter(|(_, to)| result.stayed.contains(to))
                    .count()
            })
        } else {
            batch.stayed.len()
        };
        let undone_word = if stayed && stayed_count > 0 && stayed_count < batch.moves.len() {
            fill_template(
                lang.text(Msg::ActivityPageUndonePartly),
                &[
                    ("{undone}", &(batch.moves.len() - stayed_count).to_string()),
                    ("{total}", &batch.moves.len().to_string()),
                ],
            )
        } else {
            lang.text(Msg::ActivityPageUndone).to_owned()
        };
        detail = format!("{detail} \u{b7} {undone_word} {undone_at}")
            .trim_end()
            .to_owned();
    }
    let (title, count) = match &batch.mail {
        Some(mail) => (
            lang.text(Msg::ActivityPageKindMail).to_owned(),
            format!(
                "{}{SEGMENT_SEPARATOR}{}",
                mails_text(mail.mails.len(), lang),
                files_text(batch.moves.len(), lang)
            ),
        ),
        None => (
            lang.text(kind_text(batch.kind)).to_owned(),
            format::files_counted(batch.moves.len(), lang),
        ),
    };
    let buttons = if batch.undone {
        Vec::new()
    } else {
        vec![RowButton::new(
            lang.text(Msg::ActivityPageUndoRun),
            (!state.is_undoing()).then(|| send(ActivityMessage::AskUndo(batch.run))),
            Tone::Secondary,
        )]
    };
    run_row(
        RunRow {
            is_open: state.is_folded_open(batch.run),
            on_fold: Some(send(ActivityMessage::ToggleRun(batch.run))),
            title,
            fold_tip: lang.text(Msg::ActivityPageShowFiles).to_owned(),
            chip,
            detail,
            count,
            buttons,
        },
        palette,
    )
}

/// What a folded-open run holds: the mails of a mail run, else the files.
fn detail_rows<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    match batch.mail.as_ref().filter(|mail| !mail.mails.is_empty()) {
        Some(mail) => mail_rows(state, batch, &mail.mails, home, lang, palette),
        None => move_rows(batch, home, lang, palette),
    }
}

/// A mail of an undone run is taken back unless its file stayed where it was: that one still counts
/// as filed.
pub(in crate::ui) fn mail_is_taken_back(
    state: &ActivityPage,
    batch: &ActivityBatch,
    mail: &ActivityMail,
) -> bool {
    let file_stayed = state
        .result()
        .is_some_and(|result| mail.files.iter().any(|file| result.stayed.contains(file)));
    (mail.is_undone || batch.undone) && !file_stayed
}

fn mail_rows<'a>(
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
                state, mail, home, lang, palette,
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
            detail: fill_template(
                lang.text(Msg::ActivityPageMailFiled),
                &[("{file}", &files), ("{mail}", &mail_part)],
            ),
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

#[cfg(test)]
mod tests;
