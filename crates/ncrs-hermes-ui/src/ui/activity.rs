//! The activity page of the settings: what Hermes does now, in the words of
//! the status line, and the latest runs that moved files with what they
//! moved. Pure view over [`ActivityPage`].

use std::path::Path;
use std::time::{Duration, SystemTime};

use iced::Element;
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{ActivityBatch, ActivityMail};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{BatchKind, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::activity_rows::{
    inline_question, mail_run_row, notice_row, page_title_row, question_row, run_row, summary_row,
    trouble_row, ChipTone, InlineQuestion, MailRunOutcome, MailRunRow, NoticeRow, QuestionTone,
    RunRow,
};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};

use crate::activity_page::{ActivityPage, RuleQuestion};
use crate::automatic_ask::AutomaticAsk;
use crate::hermes_status::{waiting_text, HermesStatus};
use crate::message::{ActivityMessage, Message};
use crate::ui::activity_preview::{
    files_text, mails_text, undo_mail_preview, undo_preview, undo_senders,
};
use crate::ui::activity_stages::stage_rows;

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
    let mut groups = vec![
        Group {
            intro: None,
            title: String::new(),
            rows: std::iter::once(page_title_row(
                lang.text(Msg::ActivityPageTitle).to_owned(),
                lang.text(Msg::ActivityPageSubtitle).to_owned(),
                palette,
            ))
            .chain(summary_row_of(state, status, lang, palette))
            .collect(),
        },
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
    ];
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
    let mut rows = vec![now_row(status, lang, palette)];
    let waiting = status.map_or(0, |known| known.waiting);
    if !state.mailbox_trouble().is_empty() {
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
        let lead = lang
            .text(Msg::ActivityPageMailboxTrouble)
            .replace("{trouble}", "")
            .trim_end()
            .to_owned();
        let troubles = state
            .mailbox_trouble()
            .iter()
            .map(|trouble| (trouble.clone(), send(ActivityMessage::OpenAccounts)))
            .collect();
        rows.push(trouble_row(lead, troubles, links, palette));
    }
    rows
}

/// The status line, with the numbers that have a page of their own as links.
fn now_row<'a>(
    status: Option<HermesStatus>,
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
            waiting_text(known.waiting, lang),
            ActivityMessage::OpenWaiting,
        ),
        link(
            known.failed,
            fill_template(
                lang.text(Msg::ActivityPageLinkErrors),
                &[("{count}", &format::grouped(known.failed as u64))],
            ),
            ActivityMessage::OpenReadErrors,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    said(known.line(lang), links, palette)
}

/// A row that is its `line` and the `links`; the line stands as the label, so
/// no empty label line is left above it.
fn said<'a>(
    line: String,
    links: Vec<RowButton<Message>>,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    SettingRow {
        label: line,
        ..SettingRow::adding_buttons(None, None, links, palette)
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
            rows.push(question_row(rule_question(question, lang, palette)));
        }
    }
    for batch in state.batches() {
        rows.push(batch_row(state, batch, lang, palette));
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
                rows.push(question_row(rule_question(question, lang, palette)));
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
    let oldest = state
        .batches()
        .iter()
        .map(|batch| batch.at)
        .min()
        .and_then(seconds_to_time);
    let line = fill_template(
        lang.text(Msg::ActivityPageOlderRuns),
        &[("{date}", &format::time(oldest))],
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
        if batch.undone {
            undone_mails += mail.mails.len() as u64;
            continue;
        }
        undone_mails += mail.mails.iter().filter(|listed| listed.is_undone).count() as u64;
        if mail.automatic {
            automatic += mail.mails.len() as u64;
        } else {
            with_ok += mail.mails.len() as u64;
        }
    }
    let oldest = state.batches().iter().map(|batch| batch.at).min()?;
    if !any_mail_run {
        return None;
    }
    let mut main = fill_template(
        lang.text(Msg::ActivityPageSummary),
        &[
            ("{date}", &state.short_time(oldest, lang)),
            ("{automatic}", &format::grouped(automatic)),
            ("{with_ok}", &format::grouped(with_ok)),
        ],
    );
    let waiting = status.map_or(0, |known| known.waiting);
    if waiting > 0 {
        main = format!(
            "{main}, {}",
            fill_template(
                lang.text(Msg::ActivityPageSummaryWaiting),
                &[("{count}", &format::grouped(waiting as u64))],
            )
        );
    }
    let mut rest_parts = Vec::new();
    if undone_mails > 0 {
        rest_parts.push(fill_template(
            lang.text(Msg::ActivityPageSummaryUndone),
            &[("{count}", &format::grouped(undone_mails))],
        ));
    }
    if file_only > 0 {
        rest_parts.push(fill_template(
            lang.text(Msg::ActivityPageSummaryFiles),
            &[("{count}", &format::grouped(file_only))],
        ));
    }
    let rest = if rest_parts.is_empty() {
        String::new()
    } else {
        format!("\u{b7} {}", rest_parts.join(SEGMENT_SEPARATOR))
    };
    Some(summary_row(main, rest, palette))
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
        [] => lang.text(Msg::ActivityPageUndoDone).to_owned(),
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

fn batch_row<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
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
        detail_parts.extend(mail.rules.iter().map(|(_, name)| {
            fill_template(lang.text(Msg::ActivityPageRuleNamed), &[("{name}", name)])
        }));
    }
    detail_parts.push(state.short_time(batch.at, lang));
    let mut detail = detail_parts.join(DETAIL_GAP);
    if batch.undone {
        let undone_at = batch
            .undone_at
            .map(|at| state.short_time(at, lang))
            .unwrap_or_default();
        detail = format!(
            "{detail} \u{b7} {} {undone_at}",
            lang.text(Msg::ActivityPageUndone)
        )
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
            lang.text(Msg::ActivityPageUndo),
            (!state.is_undoing()).then(|| send(ActivityMessage::AskUndo(batch.run))),
            Tone::Secondary,
        )]
    };
    run_row(
        RunRow {
            is_open: state.is_folded_open(batch.run),
            on_fold: Some(send(ActivityMessage::ToggleRun(batch.run))),
            title,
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
            rows.push(question_row(undo_mail_question(state, mail, lang, palette)));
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
    let is_taken_back = mail.is_undone || batch.undone;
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
        let (message, time) = match batch.undone_at {
            Some(at) => (Msg::ActivityPageMailTakenBack, state.short_time(at, lang)),
            None => (Msg::ActivityPageMailTakenBackUntimed, String::new()),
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
            lang.text(Msg::ActivityPageUndo),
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
            &[("{count}", &format::grouped(rest as u64))],
        )),
        None,
        Vec::new(),
    )
    .indented()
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

fn undo_buttons<'a>(lang: Language, palette: &Palette) -> Vec<Element<'a, Message>> {
    vec![
        kit::button(
            lang.text(Msg::DialogCancel),
            Some(send(ActivityMessage::CancelUndo)),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            lang.text(Msg::ActivityPageUndo),
            Some(send(ActivityMessage::ConfirmUndo)),
            Tone::Primary,
            palette,
        ),
    ]
}

/// The question before a run is taken back, under the run, with what the undo will do.
fn undo_question<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut detail = vec![lang
        .text(
            batch
                .mail
                .as_ref()
                .map_or_else(|| kind_text(batch.kind), |_| Msg::ActivityPageKindMail),
        )
        .to_owned()];
    if let Some(mail) = &batch.mail {
        detail.push(
            lang.text(if mail.automatic {
                Msg::ActivityPageStageAutomatic
            } else {
                Msg::ActivityPageStageWithOk
            })
            .to_owned(),
        );
        detail.push(state.short_time(batch.at, lang));
        detail.push(mails_text(mail.mails.len(), lang));
    } else {
        detail.push(state.short_time(batch.at, lang));
    }
    inline_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: lang.text(Msg::ActivityUndoTitle).to_owned(),
            detail: Some(detail.join(SEGMENT_SEPARATOR)),
            lines: vec![undo_preview(state, batch, lang)],
            fine_print: undo_senders(state, batch, lang).into_iter().collect(),
            note: None,
            buttons: undo_buttons(lang, palette),
        },
        palette,
    )
}

/// The question before one mail of a run is taken back, under the mail.
fn undo_mail_question<'a>(
    state: &ActivityPage,
    mail: &ActivityMail,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    inline_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: lang.text(Msg::ActivityUndoMailTitle).to_owned(),
            detail: Some(format!("{} \u{b7} {}", mail.sender, mail.subject)),
            lines: vec![undo_mail_preview(state, mail, lang)],
            fine_print: Vec::new(),
            note: None,
            buttons: undo_buttons(lang, palette),
        },
        palette,
    )
}

/// "Regel <name>: zurück auf „mit OK“?" under the run that was taken back.
fn rule_question<'a>(
    question: &RuleQuestion,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    inline_question(
        InlineQuestion {
            tone: QuestionTone::Warning,
            title: fill_template(
                lang.text(Msg::ActivityRuleQuestionTitle),
                &[("{rule}", &question.name)],
            ),
            detail: Some(lang.text(Msg::ActivityRuleQuestionNote).to_owned()),
            lines: Vec::new(),
            fine_print: Vec::new(),
            note: Some(lang.text(Msg::ActivityRuleQuestionWait).to_owned()),
            buttons: vec![
                kit::enter_button(
                    lang.text(Msg::ActivityRuleBackToOk),
                    Some(send(ActivityMessage::ReturnRuleToOk)),
                    Tone::Primary,
                    palette,
                ),
                kit::button(
                    lang.text(Msg::ActivityRuleChange),
                    Some(send(ActivityMessage::ChangeRule)),
                    Tone::Secondary,
                    palette,
                ),
                kit::button(
                    lang.text(Msg::ActivityRuleLeave),
                    Some(send(ActivityMessage::LeaveRule)),
                    Tone::Secondary,
                    palette,
                ),
            ],
        },
        palette,
    )
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::setting_rows::RowKey;

    use super::*;
    use crate::hermes_status::StateWord;
    use crate::ui::activity_preview::filed_files_text;

    #[test]
    fn the_counted_nouns_use_the_singular_for_one_and_the_plural_for_two() {
        let de = Language::German;
        assert_eq!(mails_text(1, de), "1 Mail");
        assert_eq!(mails_text(2, de), "2 Mails");
        assert_eq!(files_text(1, de), "1 Datei");
        assert_eq!(files_text(2, de), "2 Dateien");
        assert_eq!(filed_files_text(1, de), "1 eingeordnete Datei");
        assert_eq!(filed_files_text(2, de), "2 eingeordnete Dateien");
    }

    fn idle() -> HermesStatus {
        HermesStatus {
            word: StateWord::Idle,
            working: 0,
            open: 0,
            waiting: 0,
            failed: 0,
            pdf_library_missing: false,
            stuck: false,
        }
    }

    fn now_rows(status: Option<HermesStatus>) -> Vec<SettingRow<'static, Message>> {
        let page = ActivityPage::new();
        groups(
            &page,
            status,
            None,
            Path::new(""),
            Language::German,
            &Palette::default(),
        )
        .into_iter()
        .nth(1)
        .unwrap()
        .rows
    }

    #[test]
    fn an_idle_hermes_says_its_word_and_leaves_no_empty_row() {
        let rows = now_rows(Some(idle()));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "ruht");
        assert!(rows[0].description.is_none());
    }

    #[test]
    fn files_that_wait_are_a_link_to_their_questions() {
        let rows = now_rows(Some(HermesStatus {
            waiting: 2,
            ..idle()
        }));

        assert!(rows[0]
            .key
            .as_ref()
            .is_some_and(|key| *key == RowKey::Buttons(vec![send(ActivityMessage::OpenWaiting)])));
    }

    #[test]
    fn a_hermes_that_is_off_says_so_in_the_label() {
        let rows = now_rows(None);
        assert_eq!(rows[0].label, Language::German.text(Msg::ActivityPageOff));
        assert!(rows[0].description.is_none());
    }
}
