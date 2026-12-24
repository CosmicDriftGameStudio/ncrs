//! The groups of the page Einsortieren: the sources, the targets, the history.

use std::path::Path;

use iced::alignment;
use iced::widget::{container, Column, Row};
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_core::facts::{RunDay, RunFacts};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{BatchId, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::activity_rows::{state_chip, ChipTone};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::kit;
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::mail_kit::stage_dots;
use ncrs_ui_kit::setting_rows::RowLayout;
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};
use ncrs_ui_kit::theme::spacing;

use super::activity_preview::undo_files_preview;
use super::{question, sources, targets};
use crate::message::{Message, RulesMessage, SuggestMessage};
use crate::page_list::{menu_of, Board, BoardLine, Item, Line, PageList};
use crate::rules_page::RulesPage;
use crate::sorting_page::{SortingMessage, SortingPage, RUNS_SHOWN};

pub fn board<'a>(
    (state, answer): (&SortingPage, ConfirmFocus),
    (rules, list): (Option<&RulesPage>, &PageList),
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Board<'a> {
    let mut board = Board::default();
    if let Some(tag) = rules.and_then(RulesPage::tag_filter) {
        board.push(
            None,
            String::new(),
            vec![tag_filter_row(tag, lang, palette)],
        );
    }
    if !filing.mail_sources.is_empty() {
        board.push(None, String::new(), vec![mail_buttons_row(lang, palette)]);
        board.push(
            None,
            lang.text(Msg::SortingStagesTitle).to_owned(),
            vec![Item::plain(stages_row(lang, palette))],
        );
    }
    sources::push(&mut board, state, filing, home, lang, palette);
    targets::push(
        &mut board,
        (rules, list),
        (filing, &state.accounts),
        home,
        lang,
        palette,
    );
    push_history(&mut board, (state, answer), lang, palette);
    board
}

/// A row of nothing but buttons, with a text in front.
fn buttons_row<'a>(
    line: Line,
    note: Option<String>,
    buttons: Vec<RowButton<Message>>,
    palette: &Palette,
) -> Item<'a> {
    let board_line = BoardLine::of_buttons(line, &buttons);
    let row = SettingRow::adding_buttons(note, None, buttons, palette);
    Item::of(row, board_line)
}

/// The page was opened for one tag: only its rules are listed, and the button shows all again.
fn tag_filter_row<'a>(tag: &str, lang: Language, palette: &Palette) -> Item<'a> {
    let button = RowButton::new(
        lang.text(Msg::RulesTagFilterClear),
        Some(Message::Rules(RulesMessage::ClearTagFilter)),
        Tone::Secondary,
    );
    let note = fill_template(lang.text(Msg::RulesTagFilterNote), &[("{tag}", tag)]);
    buttons_row(Line::ClearTagFilter, Some(note), vec![button], palette)
}

/// Under the intro of a page with mail sources: Hermes proposes rules, and the plan of the mail.
fn mail_buttons_row<'a>(lang: Language, palette: &Palette) -> Item<'a> {
    let buttons = vec![
        RowButton::new(
            lang.text(Msg::MailSuggestOpen),
            Some(Message::Suggest(SuggestMessage::OpenMail)),
            Tone::Secondary,
        ),
        RowButton::new(
            lang.text(Msg::SortingShowPlan),
            Some(Message::Sorting(SortingMessage::ShowMailPlan)),
            Tone::Secondary,
        ),
    ];
    buttons_row(Line::MailButtons, None, buttons, palette)
}

/// The three stages of a rule as a legend: suggestion, with OK and its count, automatic.
fn stages_row<'a>(lang: Language, palette: &Palette) -> SettingRow<'a, Message> {
    let of = UNCHANGED_OKS_FOR_AUTOMATIC as usize;
    let progress = fill_template(
        lang.text(Msg::RulesFormStageProgress),
        &[("{done}", "2"), ("{of}", &of.to_string())],
    );
    let with_ok = format!("{} · {progress}", lang.text(Msg::ActivityPageStageWithOk));
    let chips = Row::new()
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center)
        .push(state_chip(
            lang.text(Msg::SortingStageSuggestion),
            ChipTone::Locked,
            palette,
        ))
        .push(kit::dim("→", palette))
        .push(stage_dots(2, of, &with_ok, palette))
        .push(kit::dim("→", palette))
        .push(state_chip(
            &lang.text(Msg::RulesStageAutomatic).to_lowercase(),
            ChipTone::Success,
            palette,
        ));
    let notes = Row::new()
        .spacing(spacing::XXL)
        .push(kit::dim(
            lang.text(Msg::SortingStageSuggestionNote),
            palette,
        ))
        .push(kit::dim(lang.text(Msg::SortingStageAutomaticNote), palette));
    let footer = fill_template(
        lang.text(Msg::SortingStagesFooter),
        &[("{count}", &of.to_string())],
    );
    let legend = Column::new()
        .spacing(spacing::M)
        .push(chips)
        .push(notes)
        .push(kit::dim(footer, palette));
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(
            lang.text(Msg::SortingStagesTitle).to_owned(),
            None,
            legend.into(),
        )
    }
}

fn push_history(
    board: &mut Board<'_>,
    (state, answer): (&SortingPage, ConfirmFocus),
    lang: Language,
    palette: &Palette,
) {
    let runs = &state.runs;
    let asked = state.asked_run().map(|run| run.batch);
    let shown = if state.all_runs {
        runs.len()
    } else {
        RUNS_SHOWN
    };
    let mut items: Vec<_> = runs
        .iter()
        .take(shown)
        .map(|run| {
            let question = (asked == Some(run.batch)).then_some(answer);
            run_row(run, question, lang, palette)
        })
        .collect();
    if runs.is_empty() {
        items.push(Item::plain(SettingRow::text(
            lang.text(Msg::SettingsHermesHistoryEmpty).to_owned(),
            None,
            container("").into(),
        )));
    }
    if runs.len() > RUNS_SHOWN {
        let label = if state.all_runs {
            Msg::SettingsHermesAreasShowFewer
        } else {
            Msg::SettingsHermesHistoryShowAll
        };
        items.push(buttons_row(
            Line::AllRuns,
            None,
            vec![RowButton::new(
                lang.text(label),
                Some(Message::Sorting(SortingMessage::ToggleAllRuns)),
                Tone::Secondary,
            )],
            palette,
        ));
    }
    let title = lang.text(Msg::SortingHistoryTitle);
    let head = Group::headed(title, None, Vec::new(), Vec::new(), palette);
    // Without a button the heading is no stop.
    board.push_headed(head, BoardLine::row(Line::AllRuns, 0), items);
}

/// `question` is the answer the keyboard is on while the undo of this run is asked about.
fn run_row<'a>(
    run: &RunFacts,
    question: Option<ConfirmFocus>,
    lang: Language,
    palette: &Palette,
) -> Item<'a> {
    let examples = (!run.examples.is_empty()).then(|| {
        fill_template(
            lang.text(Msg::SettingsHermesHistoryExamples),
            &[("{folders}", &run.examples.join(", "))],
        )
    });
    let undo: Vec<_> = (run.undoable && question.is_none())
        .then(|| {
            RowButton::new(
                lang.text(Msg::SettingsHermesHistoryUndo),
                Some(Message::Sorting(SortingMessage::AskUndo(run.batch))),
                Tone::Secondary,
            )
        })
        .into_iter()
        .collect();
    let line = BoardLine::of_buttons(Line::FiledRun(BatchId::from_number(run.batch)), &undo)
        .menu(menu_of(&undo));
    let row = SettingRow::listed_buttons(run_line(run, lang), examples, None, undo, palette);
    let below = question.map(|focus| {
        question::undo(
            Msg::ActivityUndoTitle,
            run_time(run, lang),
            undo_files_preview(run.files, lang),
            None,
            (
                Message::Sorting(SortingMessage::CancelUndo),
                Message::Sorting(SortingMessage::Undo(run.batch)),
            ),
            (Some(focus), lang, palette),
        )
    });
    Item::of(SettingRow { below, ..row }, line)
}

/// "Today 14:02".
fn run_time(run: &RunFacts, lang: Language) -> String {
    let day = match &run.day {
        RunDay::Today => lang.text(Msg::SettingsHermesHistoryToday).to_owned(),
        RunDay::Yesterday => lang.text(Msg::SettingsHermesHistoryYesterday).to_owned(),
        RunDay::On(date) => date.clone(),
    };
    format!("{day} {}", run.time)
}

fn run_line(run: &RunFacts, lang: Language) -> String {
    let when = run_time(run, lang);
    let line = match run.files {
        1 => fill_template(
            lang.text(Msg::SettingsHermesHistoryRunOne),
            &[("{when}", &when), ("{from}", &run.from)],
        ),
        count => fill_template(
            lang.text(Msg::SettingsHermesHistoryRun),
            &[
                ("{when}", &when),
                ("{count}", &count.to_string()),
                ("{from}", &run.from),
            ],
        ),
    };
    if run.to.is_empty() {
        line
    } else {
        fill_template(
            lang.text(Msg::SettingsHermesHistoryTo),
            &[("{line}", &line), ("{to}", &run.to)],
        )
    }
}
