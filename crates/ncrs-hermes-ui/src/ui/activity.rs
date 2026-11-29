//! The activity page of the settings: what Hermes does now, in the words of
//! the status line, and the latest runs that moved files with what they
//! moved. Pure view over [`ActivityPage`].

use std::path::Path;
use std::time::{Duration, SystemTime};

use iced::widget::column;
use iced::{Element, Size};
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{ActivityBatch, ActivityMail};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{BatchKind, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, RuleCells, SettingRow};
use ncrs_ui_kit::theme::spacing;

use super::targets::mail_note;
use crate::activity_page::{ActivityPage, RuleQuestion};
use crate::hermes_status::{waiting_text, HermesStatus};
use crate::message::{ActivityMessage, Message, RulesMessage};

/// A run lists this many files; the rest is a count.
const MAX_FILES_SHOWN: usize = 50;
const FOLDER_CHARS: usize = 60;

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn folder_of(path: &Path) -> String {
    format::ellipsize_middle(
        &path
            .parent()
            .map_or_else(String::new, |parent| parent.display().to_string()),
        FOLDER_CHARS,
    )
}

fn send(message: ActivityMessage) -> Message {
    Message::Activity(message)
}

pub fn groups<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let mut groups = vec![
        Group {
            intro: None,
            title: lang.text(Msg::ActivityPageGroupNow).to_owned(),
            rows: now_rows(state, status, lang, palette),
        },
        Group {
            intro: None,
            title: lang.text(Msg::ActivityPageGroupJournal).to_owned(),
            rows: journal_rows(state, lang, palette),
        },
    ];
    if !state.stages().is_empty() {
        groups.push(Group {
            intro: Some(fill_template(
                lang.text(Msg::ActivityPageStagesNote),
                &[("{count}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string())],
            )),
            title: lang.text(Msg::ActivityPageGroupStages).to_owned(),
            rows: stage_rows(state, lang, palette),
        });
    }
    groups
}

/// One row per rule that works on mail: the stage dots of the rules page, and
/// "Automatisch" asks the question of the 3 OKs for a rule that is not yet.
fn stage_rows<'a>(
    state: &ActivityPage,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    state
        .stages()
        .iter()
        .map(|stage| {
            let is_automatic = stage.mail.stage == RuleStage::Automatic;
            let cells = RuleCells {
                name: stage.name.clone(),
                condition: String::new(),
                pattern: String::new(),
                hits: String::new(),
            };
            let buttons = if is_automatic {
                Vec::new()
            } else {
                vec![RowButton::new(
                    lang.text(Msg::RulesStageAutomatic),
                    Some(Message::Rules(RulesMessage::AskAutomatic {
                        rule: stage.rule,
                        oks: stage.mail.unchanged_oks,
                    })),
                    Tone::Secondary,
                )]
            };
            SettingRow::listed_rule(
                RowButton::check(if is_automatic { Check::On } else { Check::Off }, None),
                &cells,
                Some(&mail_note(&stage.mail, lang)),
                buttons,
                palette,
            )
        })
        .collect()
}

/// The status line, and under it the mailboxes with trouble and the way to the
/// Accounts page.
fn now_rows<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let mut rows = vec![now_row(status, lang, palette)];
    if !state.mailbox_trouble().is_empty() {
        rows.push(said(
            fill_template(
                lang.text(Msg::ActivityPageMailboxTrouble),
                &[("{trouble}", &state.mailbox_trouble().join(" \u{b7} "))],
            ),
            vec![RowButton::new(
                lang.text(Msg::ActivityPageOpenAccounts),
                Some(send(ActivityMessage::OpenAccounts)),
                Tone::Secondary,
            )],
            palette,
        ));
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
    let show_plan = (known.waiting > 0).then(|| {
        RowButton::new(
            lang.text(Msg::ActivityPageShowPlan),
            Some(send(ActivityMessage::OpenWaiting)),
            Tone::Primary,
        )
    });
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
        show_plan,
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
    rows.extend(summary_row(state, lang, palette));
    rows.extend(result_row(state, lang, palette));
    for batch in state.batches() {
        rows.push(batch_row(state, batch, lang, palette));
        if state.is_folded_open(batch.run) {
            rows.extend(detail_rows(state, batch, lang, palette));
        }
    }
    rows
}

fn seconds_to_time(seconds: i64) -> Option<SystemTime> {
    u64::try_from(seconds)
        .ok()
        .map(|moment| SystemTime::UNIX_EPOCH + Duration::from_secs(moment))
}

/// "Since <date>: n filed automatically, n with OK", over the mails of the
/// runs that were not taken back.
fn summary_row<'a>(
    state: &ActivityPage,
    lang: Language,
    palette: &Palette,
) -> Option<SettingRow<'a, Message>> {
    let (mut automatic, mut with_ok, mut any_mail_run): (u64, u64, bool) = (0, 0, false);
    for (batch, mail) in state
        .batches()
        .iter()
        .filter_map(|batch| batch.mail.as_ref().map(|mail| (batch, mail)))
    {
        any_mail_run = true;
        if batch.undone {
            continue;
        }
        if mail.automatic {
            automatic += mail.mails.len() as u64;
        } else {
            with_ok += mail.mails.len() as u64;
        }
    }
    let oldest = state.batches().iter().map(|batch| batch.at).min()?;
    any_mail_run.then(|| {
        let since = state.time_text(seconds_to_time(oldest));
        let text = fill_template(
            lang.text(Msg::ActivityPageSummary),
            &[
                ("{date}", &since),
                ("{automatic}", &format::grouped(automatic)),
                ("{with_ok}", &format::grouped(with_ok)),
            ],
        );
        said(text, Vec::new(), palette)
    })
}

/// What the last undo came to; a file that stayed is named and can be shown.
fn result_row<'a>(
    state: &ActivityPage,
    lang: Language,
    palette: &Palette,
) -> Option<SettingRow<'a, Message>> {
    let result = state.result()?;
    let mut text = match result.stayed.as_slice() {
        [] => lang.text(Msg::ActivityPageUndoDone).to_owned(),
        [first, rest @ ..] => {
            let reason = if rest.is_empty() {
                Msg::ActivityPageUndoStayedReasonOne
            } else {
                Msg::ActivityPageUndoStayedReasonMany
            };
            format!(
                "{} {}",
                fill_template(
                    lang.text(Msg::ActivityPageUndoStayed),
                    &[
                        ("{files}", &files_text(result.stayed.len(), lang)),
                        ("{file}", &file_name(first)),
                        ("{folder}", &folder_of(first)),
                    ],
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
    let links = result
        .stayed
        .first()
        .map(|path| {
            RowButton::new(
                lang.text(Msg::HermesPagesShowFile),
                Some(send(ActivityMessage::ShowFile(path.clone()))),
                Tone::Secondary,
            )
        })
        .into_iter()
        .collect();
    Some(said(text, links, palette))
}

fn batch_row<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let mut when = state.time_text(seconds_to_time(batch.at));
    if let Some(mail) = &batch.mail {
        let stage = if mail.automatic {
            Msg::ActivityPageStageAutomatic
        } else {
            Msg::ActivityPageStageWithOk
        };
        when = format!("{when} \u{b7} {}", lang.text(stage));
    }
    if batch.undone {
        let undone_at = state.time_text(batch.undone_at.and_then(seconds_to_time));
        when = format!(
            "{when} \u{b7} {} {undone_at}",
            lang.text(Msg::ActivityPageUndone)
        )
        .trim_end()
        .to_owned();
    }
    let (title, count) = match &batch.mail {
        Some(mail) => (
            lang.text(Msg::ActivityPageKindMail).to_owned(),
            fill_template(
                lang.text(Msg::ActivityPageMailsCounted),
                &[("{count}", &format::grouped(mail.mails.len() as u64))],
            ),
        ),
        None => (
            lang.text(kind_text(batch.kind)).to_owned(),
            format::files_counted(batch.moves.len(), lang),
        ),
    };
    let fold = if state.is_folded_open(batch.run) {
        Msg::ActivityPageFold
    } else {
        Msg::ActivityPageUnfold
    };
    let mut buttons = vec![RowButton::new(
        lang.text(fold),
        Some(send(ActivityMessage::ToggleRun(batch.run))),
        Tone::Secondary,
    )];
    if !batch.undone {
        buttons.push(RowButton::new(
            lang.text(Msg::ActivityPageUndo),
            (!state.is_undoing()).then(|| send(ActivityMessage::AskUndo(batch.run))),
            Tone::Secondary,
        ));
    }
    SettingRow::listed_buttons(title, Some(when), Some(count), buttons, palette)
}

/// What a folded-open run holds: the mails of a mail run, else the files.
fn detail_rows<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    match batch.mail.as_ref().filter(|mail| !mail.mails.is_empty()) {
        Some(mail) => mail_rows(state, batch, &mail.mails, lang, palette),
        None => move_rows(batch, lang, palette),
    }
}

fn mail_rows<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    mails: &[ActivityMail],
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let mut rows: Vec<SettingRow<'a, Message>> = mails
        .iter()
        .take(MAX_FILES_SHOWN)
        .map(|mail| mail_row(state, batch, mail, lang, palette))
        .collect();
    if mails.len() > MAX_FILES_SHOWN {
        rows.push(more_row(mails.len() - MAX_FILES_SHOWN, lang));
    }
    rows
}

fn mail_row<'a>(
    state: &ActivityPage,
    batch: &ActivityBatch,
    mail: &ActivityMail,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let mut parts = vec![state.account_name(&mail.account).to_owned()];
    parts.extend(
        mail.files
            .iter()
            .map(|path| format!("{} \u{2192} {}", file_name(path), folder_of(path))),
    );
    if let Some(moved) = &mail.moved {
        parts.push(if moved.is_back {
            format!(
                "{} {}",
                lang.text(Msg::ActivityPageMailBack),
                moved.from_folder
            )
        } else {
            format!("\u{2192} {}", moved.to_folder)
        });
    }
    let mut buttons = vec![RowButton::new(
        lang.text(Msg::ActivityPageShowMail),
        Some(send(ActivityMessage::ShowMail(mail.mail))),
        Tone::Secondary,
    )];
    if let (Some(path), false) = (mail.files.first(), batch.undone) {
        buttons.push(RowButton::new(
            lang.text(Msg::HermesPagesShowFile),
            Some(send(ActivityMessage::ShowFile(path.clone()))),
            Tone::Secondary,
        ));
    }
    if !batch.undone && !mail.is_undone {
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
    SettingRow::listed_buttons(
        format!("{} \u{b7} {}", mail.sender, mail.subject),
        Some(parts.join(" \u{b7} ")),
        None,
        buttons,
        palette,
    )
    .indented()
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
                Some(format!("{} \u{2192} {}", folder_of(from), folder_of(to))),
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

/// The question before a run is taken back, with what the undo will do.
pub fn undo_dialog<'a>(
    state: &ActivityPage,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let batch = state.asked_batch()?;
    let kind = batch.mail.as_ref().map_or_else(
        || lang.text(kind_text(batch.kind)),
        |_| lang.text(Msg::ActivityPageKindMail),
    );
    let heading = format!(
        "{kind} \u{b7} {}",
        state.time_text(seconds_to_time(batch.at))
    );
    let body = column![
        kit::paragraph(heading, palette),
        kit::paragraph(undo_preview(state, batch, lang), palette),
    ]
    .spacing(spacing::LINE_GAP);
    let cancel = send(ActivityMessage::CancelUndo);
    Some(
        Frame::new(
            lang.text(Msg::ActivityUndoTitle),
            body,
            DialogSize::Small,
            window,
            lang,
            palette,
        )
        .buttons(vec![
            kit::button(
                lang.text(Msg::DialogCancel),
                Some(cancel.clone()),
                Tone::Secondary,
                palette,
            ),
            kit::enter_button(
                lang.text(Msg::ActivityPageUndo),
                Some(send(ActivityMessage::ConfirmUndo)),
                Tone::Primary,
                palette,
            ),
        ])
        .on_close(cancel)
        .hints(KeyHints {
            enter: true,
            tab: false,
        })
        .into_element(),
    )
}

/// The question before one mail of a run is taken back.
pub fn undo_mail_dialog<'a>(
    state: &ActivityPage,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let (_, mail) = state.asked_mail()?;
    let heading = format!("{} \u{b7} {}", mail.sender, mail.subject);
    let body = column![
        kit::paragraph(heading, palette),
        kit::paragraph(undo_mail_preview(state, mail, lang), palette),
    ]
    .spacing(spacing::LINE_GAP);
    let cancel = send(ActivityMessage::CancelUndo);
    Some(
        Frame::new(
            lang.text(Msg::ActivityUndoMailTitle),
            body,
            DialogSize::Small,
            window,
            lang,
            palette,
        )
        .buttons(vec![
            kit::button(
                lang.text(Msg::DialogCancel),
                Some(cancel.clone()),
                Tone::Secondary,
                palette,
            ),
            kit::enter_button(
                lang.text(Msg::ActivityPageUndo),
                Some(send(ActivityMessage::ConfirmUndo)),
                Tone::Primary,
                palette,
            ),
        ])
        .on_close(cancel)
        .hints(KeyHints {
            enter: true,
            tab: false,
        })
        .into_element(),
    )
}

/// What the undo of one mail does, before it does it.
pub fn undo_mail_preview(state: &ActivityPage, mail: &ActivityMail, lang: Language) -> String {
    let files = filed_files_text(mail.files.len(), lang);
    let account = state.account_name(&mail.account);
    match mail.moved.as_ref().filter(|found| !found.is_back) {
        Some(away) => fill_template(
            lang.text(Msg::ActivityUndoPreviewMailItemBack),
            &[
                (
                    "{place}",
                    &format!("{account} \u{203a} {}", away.from_folder),
                ),
                ("{files}", &files),
            ],
        ),
        None => fill_template(
            lang.text(Msg::ActivityUndoPreviewMailItemStays),
            &[("{place}", account), ("{files}", &files)],
        ),
    }
}

fn counted(one: Msg, other: Msg, count: usize, lang: Language) -> String {
    fill_template(
        lang.text(if count == 1 { one } else { other }),
        &[("{count}", &format::grouped(count as u64))],
    )
}

/// "1 Mail" / "2 Mails".
pub fn mails_text(count: usize, lang: Language) -> String {
    counted(Msg::CountedMailsOne, Msg::CountedMailsOther, count, lang)
}

/// "1 Datei" / "2 Dateien".
pub fn files_text(count: usize, lang: Language) -> String {
    counted(Msg::CountedFilesOne, Msg::CountedFilesOther, count, lang)
}

/// "1 eingeordnete Datei" / "2 eingeordnete Dateien".
pub fn filed_files_text(count: usize, lang: Language) -> String {
    counted(
        Msg::CountedFiledFilesOne,
        Msg::CountedFiledFilesOther,
        count,
        lang,
    )
}

/// What the undo does, before it does it.
pub fn undo_preview(state: &ActivityPage, batch: &ActivityBatch, lang: Language) -> String {
    let Some(mail_run) = &batch.mail else {
        return fill_template(
            lang.text(Msg::ActivityUndoPreviewFiles),
            &[("{files}", &files_text(batch.moves.len(), lang))],
        );
    };
    let files = filed_files_text(batch.moves.len(), lang);
    let mut places: Vec<String> = Vec::new();
    let mut moved: u64 = 0;
    for mail in &mail_run.mails {
        let Some(away) = mail.moved.as_ref().filter(|found| !found.is_back) else {
            continue;
        };
        moved += 1;
        let place = format!(
            "{} \u{203a} {}",
            state.account_name(&mail.account),
            away.from_folder
        );
        if !places.contains(&place) {
            places.push(place);
        }
    }
    if moved == 0 {
        return fill_template(
            lang.text(Msg::ActivityUndoPreviewMailStays),
            &[("{files}", &files)],
        );
    }
    fill_template(
        lang.text(Msg::ActivityUndoPreviewMail),
        &[
            ("{mails}", &mails_text(moved as usize, lang)),
            ("{places}", &places.join(", ")),
            ("{files}", &files),
        ],
    )
}

/// "Regel <name>: zurück auf „mit OK“?" after an automatic run was taken back.
pub fn rule_dialog<'a>(
    question: &RuleQuestion,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let title = fill_template(
        lang.text(Msg::ActivityRuleQuestionTitle),
        &[("{rule}", &question.name)],
    );
    let leave = send(ActivityMessage::LeaveRule);
    Frame::new(
        title,
        kit::paragraph(lang.text(Msg::ActivityRuleQuestionNote), palette),
        DialogSize::Small,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::ActivityRuleLeave),
            Some(leave.clone()),
            Tone::Secondary,
            palette,
        ),
        kit::button(
            lang.text(Msg::ActivityRuleChange),
            Some(send(ActivityMessage::ChangeRule)),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            lang.text(Msg::ActivityRuleBackToOk),
            Some(send(ActivityMessage::ReturnRuleToOk)),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(leave)
    .hints(KeyHints {
        enter: true,
        tab: false,
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::setting_rows::RowKey;

    use super::*;
    use crate::hermes_status::StateWord;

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
        groups(&page, status, Language::German, &Palette::default())
            .into_iter()
            .next()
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

        assert!(rows[0].key.as_ref().is_some_and(|key| *key
            == RowKey::Buttons(vec![
                send(ActivityMessage::OpenWaiting),
                send(ActivityMessage::OpenWaiting)
            ])));
    }

    #[test]
    fn a_hermes_that_is_off_says_so_in_the_label() {
        let rows = now_rows(None);
        assert_eq!(rows[0].label, Language::German.text(Msg::ActivityPageOff));
        assert!(rows[0].description.is_none());
    }
}
