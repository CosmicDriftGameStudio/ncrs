//! The journal view of the list: the lines at the top, what waits for the user, and the runs by
//! day, each run in one line.

use ncrs_ui_kit::activity_board::{
    compact_run_row, day_head_row, wait_row, CompactRun, DayHead, WaitMark, WaitRow,
};

use ncrs_ui_kit::page::list_page::{PageMessage, FILTER_ID};

use super::*;
use crate::page_list::heard;

/// A line of what waits: Enter presses its one button.
fn waiting<'a>(line: Line, row: WaitRow<Message>, palette: &Palette) -> Item<'a> {
    let line = BoardLine::row(line, 0).enter(row.button.message.clone());
    Item::of(wait_row(row, palette), line)
}

/// The summary of what was filed, and the calm line of what Hermes does now and the mailboxes.
pub(in crate::ui::activity) fn head_items<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    if let Some(sync) = state.mail_sync() {
        items.push(Item::plain(SettingRow::text(
            mail_sync_text(sync, lang),
            None,
            iced::widget::Space::new().into(),
        )));
    }
    if let Some(summary) = summary_row_of(state, lang, palette) {
        items.push(Item::plain(summary));
    }
    if status.is_some() {
        items.push(Item::plain(note(
            watched_text(state, filing, lang),
            palette,
        )));
    }
    items.push(Item::plain(status_line(state, status, lang, palette)));
    items
}

/// "Überwacht: Downloads, Documents, Privat / INBOX", or that nothing is watched: then new files
/// stay where they are, which the empty journal alone does not say.
fn watched_text(state: &ActivityPage, filing: &Filing, lang: Language) -> String {
    let folders = filing
        .sources
        .iter()
        .filter(|setting| setting.paused.is_none() && setting.source.watch)
        .map(|setting| file_name(&setting.source.path));
    let mailboxes = filing
        .mail_sources
        .iter()
        .filter(|setting| setting.paused.is_none() && setting.source.watch)
        .map(|setting| {
            let source = &setting.source;
            format!(
                "{} / {}",
                state.account_name(&source.account),
                source.folder
            )
        });
    let names: Vec<String> = folders.chain(mailboxes).collect();
    if names.is_empty() {
        return lang.text(Msg::ActivityPageWatchedNone).to_owned();
    }
    fill_template(
        lang.text(Msg::ActivityPageWatched),
        &[("{names}", &names.join(", "))],
    )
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

/// "Hermes bereit · Postfächer: Abgleich 14:19 · Firma: Passwort abgelehnt": plain text; the
/// buttons are under "Wartet auf dich".
fn status_line<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let mut parts = vec![match status {
        None => lang.text(Msg::ActivityPageOff).to_owned(),
        Some(known) if state.mail_sync().is_some() => known.activity_line_reading_mails(lang),
        Some(known) => known.activity_line(lang),
    }];
    if let Some(at) = state.mail_synced_at() {
        let lead_word = lang
            .text(Msg::ActivityPageMailboxTrouble)
            .replace("{trouble}", "")
            .trim_end()
            .to_owned();
        parts.push(format!(
            "{lead_word} {}",
            fill_template(
                lang.text(Msg::MailViewStatusSynced),
                &[("{time}", &format::clock_minutes(Some(at)))],
            )
        ));
    }
    parts.extend(state.mailbox_trouble().iter().cloned());
    note(parts.join(SEGMENT_SEPARATOR), palette)
}

/// A row without buttons is a note, which shows its `empty` text and not the label.
fn note<'a>(line: String, palette: &Palette) -> SettingRow<'a, Message> {
    SettingRow {
        label: line.clone(),
        ..SettingRow::adding_buttons(Some(line), None, Vec::new(), palette)
    }
}

/// The summary at the top: what was filed since the oldest run listed, and the dim rest.
fn summary_row_of<'a>(
    state: &ActivityPage,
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
    let main = fill_template(
        lang.text(Msg::ActivityPageSummary),
        &[
            ("{date}", &state.short_day(oldest, lang)),
            ("{automatic}", &format::grouped(automatic, lang)),
            ("{with_ok}", &format::grouped(with_ok, lang)),
        ],
    );
    let mut rest_parts = Vec::new();
    if undone_mails > 0 {
        rest_parts.push(count_text(
            Msg::ActivityPageSummaryUndoneOne,
            Msg::ActivityPageSummaryUndoneOther,
            undone_mails as usize,
            lang,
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

fn enter_button_of(label: &str, message: ActivityMessage) -> RowButton<Message> {
    RowButton {
        key: Some(crate::page_list::ENTER_KEY.to_owned()),
        ..RowButton::new(label, Some(send(message)), Tone::Secondary)
    }
}

fn plain_button(label: &str, message: ActivityMessage) -> RowButton<Message> {
    RowButton::new(label, Some(send(message)), Tone::Secondary)
}

/// The full date next to "Heute" and "Gestern"; empty when the title already is the date.
fn day_full_date(state: &ActivityPage, at: i64, lang: Language) -> String {
    if state
        .short_day(at, lang)
        .chars()
        .any(|c| c.is_ascii_digit())
    {
        return String::new();
    }
    format::day_in(seconds_to_time(at), lang)
}

fn count_text(one: Msg, other: Msg, count: usize, lang: Language) -> String {
    if count == 1 {
        return lang.text(one).to_owned();
    }
    fill_template(
        lang.text(other),
        &[("{count}", &format::grouped(count as u64, lang))],
    )
}

/// What waits for the user, each in one line with one button.
pub(in crate::ui::activity) fn waiting_items<'a>(
    state: &ActivityPage,
    status: Option<HermesStatus>,
    lang: Language,
    palette: &Palette,
) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    if let Some(question) = state.question() {
        let extra = question.filed.as_ref().map(|filed| {
            fill_template(
                lang.text(Msg::ActivityPageWaitRuleQuestionExtra),
                &[("{date}", &state.short_day(filed.at, lang))],
            )
        });
        items.push(waiting(
            Line::RuleQuestion,
            WaitRow {
                mark: WaitMark::Question,
                text: fill_template(
                    lang.text(Msg::ActivityPageWaitRuleQuestion),
                    &[("{rule}", &question.name)],
                ),
                extra,
                button: enter_button_of(
                    lang.text(Msg::ActivityPageWaitQuestionButton),
                    ActivityMessage::FocusDetail,
                ),
            },
            palette,
        ));
    }
    if state.mail_planned() > 0 {
        items.push(waiting(
            Line::Plan,
            WaitRow {
                mark: WaitMark::Plan,
                text: count_text(
                    Msg::ActivityPageWaitPlanOne,
                    Msg::ActivityPageWaitPlanOther,
                    state.mail_planned(),
                    lang,
                ),
                extra: Some(lang.text(Msg::ActivityPageWaitPlanExtra).to_owned()),
                button: plain_button(
                    lang.text(Msg::ActivityPageWaitPlanButton),
                    ActivityMessage::OpenWaiting,
                ),
            },
            palette,
        ));
    }
    let asking = status.map_or(0, |known| known.waiting);
    if asking > 0 {
        items.push(waiting(
            Line::Files,
            WaitRow {
                mark: WaitMark::Question,
                text: count_text(
                    Msg::ActivityPageWaitFilesOne,
                    Msg::ActivityPageWaitFilesOther,
                    asking,
                    lang,
                ),
                extra: None,
                button: plain_button(
                    lang.text(Msg::ActivityPageWaitFilesButton),
                    ActivityMessage::OpenWaiting,
                ),
            },
            palette,
        ));
    }
    for (at, trouble) in state.mailbox_trouble().iter().enumerate() {
        let who = trouble.split_once(':').map(|(name, _)| name);
        let waiting_rules = state
            .stages()
            .iter()
            .filter(|stage| stage.account.as_deref().map(|id| state.account_name(id)) == who)
            .count();
        let extra = (waiting_rules > 0).then(|| {
            count_text(
                Msg::ActivityPageWaitMailboxExtraOne,
                Msg::ActivityPageWaitMailboxExtraOther,
                waiting_rules,
                lang,
            )
        });
        items.push(waiting(
            Line::Mailbox(at),
            WaitRow {
                mark: WaitMark::Trouble,
                text: fill_template(
                    lang.text(Msg::ActivityPageWaitMailbox),
                    &[("{trouble}", trouble)],
                ),
                extra,
                button: plain_button(
                    lang.text(Msg::ActivityPageOpenAccounts),
                    ActivityMessage::OpenAccounts,
                ),
            },
            palette,
        ));
    }
    let failed = status.map_or(0, |known| known.failed);
    if failed > 0 {
        items.push(waiting(
            Line::ReadErrors,
            WaitRow {
                mark: WaitMark::Trouble,
                text: count_text(
                    Msg::ActivityPageWaitReadErrorsOne,
                    Msg::ActivityPageWaitReadErrorsOther,
                    failed,
                    lang,
                ),
                extra: None,
                button: plain_button(
                    lang.text(Msg::ActivityPageWaitReadErrorsButton),
                    ActivityMessage::OpenReadErrors,
                ),
            },
            palette,
        ));
    }
    items
}

/// A run matches the filter when the needle is in a rule, a mailbox, a mail or a file of it.
fn run_matches(state: &ActivityPage, batch: &ActivityBatch, needle: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(needle);
    let in_mail = batch.mail.as_ref().is_some_and(|run| {
        run.rules.iter().any(|(_, name)| has(name))
            || run.mails.iter().any(|mail| {
                has(&mail.sender)
                    || has(&mail.subject)
                    || has(state.account_name(&mail.account))
                    || mail.files.iter().any(|file| has(&file_name(file)))
            })
    });
    in_mail
        || batch.name.as_deref().is_some_and(has)
        || batch
            .moves
            .iter()
            .any(|(from, to)| has(&file_name(to)) || has(&from.to_string_lossy()))
}

/// The legend of the two marks.
fn legend_row<'a>(lang: Language, palette: &Palette) -> SettingRow<'a, Message> {
    use iced::widget::{row, text};
    let said = |words: &str| -> iced::Element<'a, Message> {
        text(words.to_owned())
            .size(ncrs_ui_kit::theme::font_size::BODY)
            .color(palette.dim_text)
            .into()
    };
    let cells = row![
        ncrs_ui_kit::activity_rows::state_chip(
            lang.text(Msg::ActivityPageStageAutomatic),
            ChipTone::Plain,
            palette
        ),
        said(lang.text(Msg::ActivityPageLegendAutomatic)),
        ncrs_ui_kit::activity_rows::state_chip(
            lang.text(Msg::ActivityPageStageWithOk),
            ChipTone::Plain,
            palette
        ),
        said(lang.text(Msg::ActivityPageLegendWithOk)),
    ]
    .spacing(ncrs_ui_kit::theme::spacing::M)
    .align_y(iced::alignment::Vertical::Center);
    SettingRow {
        layout: ncrs_ui_kit::setting_rows::RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(String::new(), None, cells.into())
    }
}

/// The line of one run: time, what it was, the mark, where from, how much.
fn run_line(
    state: &ActivityPage,
    batch: &ActivityBatch,
    home: &Path,
    lang: Language,
) -> CompactRun<Message> {
    let mut origin_parts = Vec::new();
    let chip = batch.mail.as_ref().map(|mail| {
        origin_parts.extend(rule_parts(mail, lang));
        if mail.automatic {
            (
                lang.text(Msg::ActivityPageStageAutomatic).to_owned(),
                ChipTone::Success,
            )
        } else {
            (
                lang.text(Msg::ActivityPageStageWithOk).to_owned(),
                ChipTone::Plain,
            )
        }
    });
    if batch.mail.is_none() {
        match (batch.kind, &batch.name) {
            (BatchKind::Hermes, Some(name)) => origin_parts.push(format!("\u{201e}{name}\u{201c}")),
            _ => origin_parts.extend(common_source(batch, home).map(|folder| {
                fill_template(
                    lang.text(Msg::ActivityPageRunFrom),
                    &[("{folder}", &folder)],
                )
            })),
        }
    }
    if batch.undone {
        origin_parts.push(if batch.stayed.is_empty() {
            lang.text(Msg::ActivityPageRunUndoneShort).to_owned()
        } else {
            fill_template(
                lang.text(Msg::ActivityPageRunStayedShort),
                &[("{count}", &batch.stayed.len().to_string())],
            )
        });
    }
    let count = match &batch.mail {
        Some(mail) => format!(
            "{}{SEGMENT_SEPARATOR}{}",
            mails_text(mail.mails.len(), lang),
            files_text(batch.moves.len(), lang)
        ),
        None => format::files_counted(batch.moves.len(), lang),
    };
    CompactRun {
        time: state.clock(batch.at),
        kind: run_kind_text(batch, lang).to_owned(),
        chip,
        origin: origin_parts.join(SEGMENT_SEPARATOR),
        count,
        on_select: send(ActivityMessage::FocusDetail),
    }
}

/// How the head of a day counts its runs: "5 Läufe · 1 teilweise rückgängig".
fn day_detail(runs: &[&ActivityBatch], lang: Language) -> String {
    let mut text = count_text(
        Msg::ActivityPageDayRunsOne,
        Msg::ActivityPageDayRunsOther,
        runs.len(),
        lang,
    );
    let partly = runs
        .iter()
        .filter(|batch| batch.undone && !batch.stayed.is_empty())
        .count();
    let undone = runs.iter().filter(|batch| batch.undone).count() - partly;
    if partly > 0 {
        text = format!(
            "{text}{SEGMENT_SEPARATOR}{}",
            fill_template(
                lang.text(Msg::ActivityPageDayPartlyUndone),
                &[("{count}", &partly.to_string())]
            )
        );
    }
    if undone > 0 {
        text = format!(
            "{text}{SEGMENT_SEPARATOR}{}",
            count_text(
                Msg::ActivityPageDayUndoneOne,
                Msg::ActivityPageDayUndoneOther,
                undone,
                lang,
            )
        );
    }
    text
}

/// The filter found nothing: what was looked for and the way out.
pub(in crate::ui::activity) fn nothing_matches<'a>(filter: &str, lang: Language) -> Item<'a> {
    Item::plain(SettingRow::adding(
        Some(fill_template(
            lang.text(Msg::ActivityPageNothingMatches),
            &[("{filter}", filter)],
        )),
        None,
        Vec::new(),
    ))
}

fn run_item_line(state: &ActivityPage, batch: &ActivityBatch) -> BoardLine {
    let undo = entry(
        Msg::ActivityPageUndo,
        "",
        (!state.is_undoing()).then(|| send(ActivityMessage::AskUndo(batch.run))),
    );
    let keep_all = entry(
        Msg::ActivityPageStayKeepAll,
        "",
        Some(send(ActivityMessage::KeepAllStayed(batch.run))),
    );
    let entries = [
        (!batch.undone).then_some(undo),
        (batch.stayed.len() > 1).then_some(keep_all),
    ];
    BoardLine::row(Line::Run(batch.run), 1)
        .enter(Some(send(ActivityMessage::FocusDetail)))
        .menu(vec![entries.into_iter().flatten().collect()])
}

pub(in crate::ui::activity) fn journal_items<'a>(
    state: &ActivityPage,
    list: &PageList,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<Item<'a>> {
    if let Some(problem) = state.problem() {
        return vec![Item::plain(SettingRow::adding(
            Some(String::new()),
            Some(fill_template(
                lang.text(Msg::ActivityPageFailed),
                &[("{detail}", problem)],
            )),
            Vec::new(),
        ))];
    }
    if state.is_loading() {
        return vec![Item::plain(SettingRow::adding(
            Some(lang.text(Msg::HermesPagesLoading).to_owned()),
            None,
            Vec::new(),
        ))];
    }
    if state.batches().is_empty() {
        return vec![Item::plain(SettingRow::adding(
            Some(lang.text(Msg::ActivityPageNone).to_owned()),
            None,
            Vec::new(),
        ))];
    }
    let needle = list.filter().to_lowercase();
    let open_at_first = state.default_open_days();
    let mut items = vec![Item::plain(legend_row(lang, palette))];
    let mut days: Vec<(i64, Vec<&ActivityBatch>)> = Vec::new();
    for batch in state
        .batches()
        .iter()
        .filter(|batch| needle.is_empty() || run_matches(state, batch, &needle))
    {
        let day = state.day_of(batch.at);
        match days.last_mut() {
            Some((last, runs)) if *last == day => runs.push(batch),
            _ => days.push((day, vec![batch])),
        }
    }
    if days.is_empty() {
        return vec![nothing_matches(list.filter(), lang)];
    }
    for (day, runs) in &days {
        let first_at = runs.first().map_or(0, |batch| batch.at);
        let is_open = !needle.is_empty()
            || list
                .list()
                .is_open(&Line::Day(*day), open_at_first.contains(day));
        let fold = heard(PageMessage::Folded(Line::Day(*day)));
        items.push(Item::of(
            day_head_row(
                DayHead {
                    is_open,
                    title: state.short_day(first_at, lang),
                    date: day_full_date(state, first_at, lang),
                    detail: day_detail(runs, lang),
                    key_word: lang
                        .text(if is_open {
                            Msg::ActivityPageDayKeyShut
                        } else {
                            Msg::ActivityPageDayKeyOpen
                        })
                        .to_owned(),
                    on_fold: fold.clone(),
                    on_unfold: fold,
                },
                palette,
            ),
            BoardLine::head(Line::Day(*day), 0, is_open),
        ));
        if is_open {
            for batch in runs {
                items.push(Item::of(
                    compact_run_row(run_line(state, batch, home, lang), palette),
                    run_item_line(state, batch),
                ));
            }
        }
    }
    if state.has_older_runs() && needle.is_empty() {
        let oldest = state.oldest_run_at().and_then(seconds_to_time);
        items.push(Item::of(
            day_head_row(
                DayHead {
                    is_open: false,
                    title: fill_template(
                        lang.text(Msg::ActivityPageOlderRuns),
                        &[("{date}", &format::day_in(oldest, lang))],
                    ),
                    date: String::new(),
                    detail: String::new(),
                    key_word: lang.text(Msg::ActivityPageDayKeyOpen).to_owned(),
                    on_fold: send(ActivityMessage::Pick),
                    on_unfold: send(ActivityMessage::ShowAll),
                },
                palette,
            ),
            BoardLine::row(Line::Older, 0).enter(Some(send(ActivityMessage::ShowAll))),
        ));
    }
    items
}

/// The switch between the journal and the rules, and the filter field of the view.
pub fn header<'a>(
    state: &ActivityPage,
    filter: &str,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let rules = fill_template(
        lang.text(Msg::ActivityPageViewRules),
        &[("{count}", &state.stages().len().to_string())],
    );
    let options = [
        (
            lang.text(Msg::ActivityPageViewJournal),
            send(ActivityMessage::SwitchView(ActivityView::Journal)),
        ),
        (
            rules.as_str(),
            send(ActivityMessage::SwitchView(ActivityView::Rules)),
        ),
    ];
    let selected = match state.view() {
        ActivityView::Journal => 0,
        ActivityView::Rules => 1,
    };
    let placeholder = lang.text(match state.view() {
        ActivityView::Journal => Msg::ActivityPageFilterJournal,
        ActivityView::Rules => Msg::ActivityPageFilterRules,
    });
    iced::widget::row![
        kit::segmented(&options, selected, true, palette),
        kit::key_cap("Tab", palette),
        kit::dim(lang.text(Msg::ActivityPageViewSwitch), palette),
        iced::widget::Space::new().width(iced::Length::Fill),
        iced::widget::container(kit::text_field(
            placeholder,
            filter,
            FILTER_ID,
            Some(|typed| heard(PageMessage::Typed(typed))),
            heard(PageMessage::Submitted),
            palette,
        ))
        .width(iced::Length::Fixed(ncrs_ui_kit::theme::size::FIELD_WIDE)),
    ]
    .spacing(ncrs_ui_kit::theme::spacing::M)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}
