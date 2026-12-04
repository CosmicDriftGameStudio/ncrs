//! The groups of the page Einsortieren: the sources, the targets, the history.

use std::path::Path;

use iced::alignment;
use iced::widget::{container, Column, Row};
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_core::facts::{RunDay, RunFacts};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::UNCHANGED_OKS_FOR_AUTOMATIC;
use ncrs_ui_kit::activity_rows::{state_chip, ChipTone};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::mail_kit::stage_dots;
use ncrs_ui_kit::setting_rows::RowLayout;
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};
use ncrs_ui_kit::theme::spacing;

use super::{sources, targets};
use crate::message::{Message, RulesMessage, SuggestMessage};
use crate::rules_page::RulesPage;
use crate::sorting_page::{SortingMessage, SortingPage, RUNS_SHOWN};

pub fn groups<'a>(
    state: &SortingPage,
    rules: Option<&RulesPage>,
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let mut groups = Vec::new();
    if let Some(tag) = rules.and_then(RulesPage::tag_filter) {
        groups.push(tag_filter_group(tag, lang, palette));
    }
    if !filing.mail_sources.is_empty() {
        groups.push(mail_buttons_group(lang, palette));
        groups.push(stages_group(lang, palette));
    }
    groups.push(sources::group(state, filing, home, lang, palette));
    groups.push(targets::group(
        rules,
        (filing, &state.accounts),
        home,
        lang,
        palette,
    ));
    groups.push(history_group(state, lang, palette));
    groups
}

/// The page was opened for one tag: only its rules are listed, and the button shows all again.
fn tag_filter_group<'a>(tag: &str, lang: Language, palette: &Palette) -> Group<'a, Message> {
    let button = RowButton::new(
        lang.text(Msg::RulesTagFilterClear),
        Some(Message::Rules(RulesMessage::ClearTagFilter)),
        Tone::Secondary,
    );
    Group {
        intro: None,
        title: String::new(),
        rows: vec![SettingRow::adding_buttons(
            Some(fill_template(
                lang.text(Msg::RulesTagFilterNote),
                &[("{tag}", tag)],
            )),
            None,
            vec![button],
            palette,
        )],
    }
}

/// Under the intro of a page with mail sources: Hermes proposes rules, and the plan of the mail.
fn mail_buttons_group<'a>(lang: Language, palette: &Palette) -> Group<'a, Message> {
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
    Group {
        intro: None,
        title: String::new(),
        rows: vec![SettingRow::adding_buttons(None, None, buttons, palette)],
    }
}

/// The three stages of a rule as a legend: suggestion, with OK and its count, automatic.
fn stages_group<'a>(lang: Language, palette: &Palette) -> Group<'a, Message> {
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
    Group {
        intro: None,
        title: lang.text(Msg::SortingStagesTitle).to_owned(),
        rows: vec![SettingRow {
            layout: RowLayout::Bare,
            list_indent: Some(0.0),
            ..SettingRow::text(
                lang.text(Msg::SortingStagesTitle).to_owned(),
                None,
                legend.into(),
            )
        }],
    }
}

fn history_group<'a>(state: &SortingPage, lang: Language, palette: &Palette) -> Group<'a, Message> {
    let runs = &state.runs;
    let shown = if state.all_runs {
        runs.len()
    } else {
        RUNS_SHOWN
    };
    let mut rows: Vec<SettingRow<'a, Message>> = runs
        .iter()
        .take(shown)
        .map(|run| run_row(run, lang, palette))
        .collect();
    if runs.is_empty() {
        rows.push(SettingRow::text(
            lang.text(Msg::SettingsHermesHistoryEmpty).to_owned(),
            None,
            container("").into(),
        ));
    }
    if runs.len() > RUNS_SHOWN {
        let label = if state.all_runs {
            Msg::SettingsHermesAreasShowFewer
        } else {
            Msg::SettingsHermesHistoryShowAll
        };
        rows.push(SettingRow::adding_buttons(
            None,
            None,
            vec![RowButton::new(
                lang.text(label),
                Some(Message::Sorting(SortingMessage::ToggleAllRuns)),
                Tone::Secondary,
            )],
            palette,
        ));
    }
    Group::headed(
        lang.text(Msg::SortingHistoryTitle),
        None,
        Vec::new(),
        rows,
        palette,
    )
}

fn run_row<'a>(run: &RunFacts, lang: Language, palette: &Palette) -> SettingRow<'a, Message> {
    let examples = (!run.examples.is_empty()).then(|| {
        fill_template(
            lang.text(Msg::SettingsHermesHistoryExamples),
            &[("{folders}", &run.examples.join(", "))],
        )
    });
    let undo = run.undoable.then(|| {
        RowButton::new(
            lang.text(Msg::SettingsHermesHistoryUndo),
            Some(Message::Sorting(SortingMessage::Undo(run.batch))),
            Tone::Secondary,
        )
    });
    SettingRow::listed_buttons(
        run_line(run, lang),
        examples,
        None,
        undo.into_iter().collect(),
        palette,
    )
}

fn run_line(run: &RunFacts, lang: Language) -> String {
    let day = match &run.day {
        RunDay::Today => lang.text(Msg::SettingsHermesHistoryToday).to_owned(),
        RunDay::Yesterday => lang.text(Msg::SettingsHermesHistoryYesterday).to_owned(),
        RunDay::On(date) => date.clone(),
    };
    let when = format!("{day} {}", run.time);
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
