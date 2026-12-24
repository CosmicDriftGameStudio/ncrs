//! The pane beside the list: what the cursor stands on, said in full, with the buttons that act on it.

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};
use ncrs_index::RuleStage;
use ncrs_ui_kit::page_text::{bold_line, caps_label};
use ncrs_ui_kit::setting_rows::sections;
use ncrs_ui_kit::theme::{font_size, size, spacing};

use super::buttons::DetailButtons;
use super::questions::rule_question;
use super::stayed;
use super::*;
use crate::rules_page::conditions_text;

const RECENT_RUNS: usize = 5;

fn build<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    entry: Option<&Line>,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let body = match entry {
        None | Some(Line::Older) => {
            column![kit::dim(lang.text(Msg::ActivityPageDetailHint), palette)]
        }
        Some(Line::RuleQuestion) => question_part(keys, state, lang, palette),
        Some(Line::Plan) => about_part(
            keys,
            Msg::ActivityPageDetailPlanHead,
            fill_template(
                lang.text(Msg::ActivityPagePlanDetail),
                &[("{count}", &state.mail_planned().to_string())],
            ),
            Some((
                lang.text(Msg::ActivityPageWaitPlanButton),
                ActivityMessage::OpenWaiting,
            )),
            lang,
            palette,
        ),
        Some(Line::Files) => about_part(
            keys,
            Msg::ActivityPageDetailAboutHead,
            lang.text(Msg::ActivityPageFilesDetail).to_owned(),
            Some((
                lang.text(Msg::ActivityPageWaitFilesButton),
                ActivityMessage::OpenWaiting,
            )),
            lang,
            palette,
        ),
        Some(Line::Mailbox(at)) => about_part(
            keys,
            Msg::ActivityPageDetailTroubleHead,
            fill_template(
                lang.text(Msg::ActivityPageMailboxDetail),
                &[(
                    "{trouble}",
                    state.mailbox_trouble().get(*at).map_or("", String::as_str),
                )],
            ),
            Some((
                lang.text(Msg::ActivityPageOpenAccounts),
                ActivityMessage::OpenAccounts,
            )),
            lang,
            palette,
        ),
        Some(Line::ReadErrors) => about_part(
            keys,
            Msg::ActivityPageDetailTroubleHead,
            lang.text(Msg::ActivityPageReadErrorsDetail).to_owned(),
            Some((
                lang.text(Msg::ActivityPageWaitReadErrorsButton),
                ActivityMessage::OpenReadErrors,
            )),
            lang,
            palette,
        ),
        Some(Line::Day(day)) => state
            .batches()
            .iter()
            .find(|batch| state.day_of(batch.at) == *day)
            .map_or_else(
                || column![],
                |batch| run_part(keys, state, batch, home, lang, palette),
            ),
        Some(Line::Run(run)) => state.batch(*run).map_or_else(
            || column![],
            |batch| run_part(keys, state, batch, home, lang, palette),
        ),
        Some(Line::Stage(rule)) => rule_part(keys, state, *rule, lang, palette),
        Some(_) => column![],
    };
    container(body.spacing(spacing::L))
        .padding(spacing::XL)
        .width(Length::Fixed(size::LIST_DETAIL))
        .style(ncrs_ui_kit::theme::outlined(palette))
        .into()
}

/// The pane for the row the cursor is on; `focus` is the button of the pane the keyboard is on,
/// `answer` the one of the question that is up.
pub fn detail<'a>(
    state: &ActivityPage,
    entry: Option<&Line>,
    home: &Path,
    lang: Language,
    palette: &Palette,
    focus: Option<usize>,
    answer: Option<ConfirmFocus>,
) -> Element<'a, Message> {
    build(
        &DetailButtons::new(focus, answer),
        state,
        entry,
        home,
        lang,
        palette,
    )
}

/// What each button of the pane sends, in the order the keyboard walks them.
pub fn detail_messages(
    state: &ActivityPage,
    entry: Option<&Line>,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<Message> {
    let keys = DetailButtons::new(None, None);
    drop(build(&keys, state, entry, home, lang, palette));
    keys.into_messages()
}

type Body<'a> = iced::widget::Column<'a, Message>;

fn head<'a>(word: Msg, lang: Language, palette: &Palette) -> Element<'a, Message> {
    caps_label(lang.text(word), palette.dim_text)
}

fn fact<'a>(
    label: Msg,
    value: Element<'a, Message>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    row![
        container(kit::dim(lang.text(label), palette)).width(Length::Fixed(size::FACT_LABEL)),
        value,
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn about_part<'a>(
    keys: &DetailButtons,
    word: Msg,
    words: String,
    button: Option<(&str, ActivityMessage)>,
    lang: Language,
    palette: &Palette,
) -> Body<'a> {
    let mut body = column![head(word, lang, palette), kit::paragraph(words, palette)];
    if let Some((label, message)) = button {
        body = body.push(keys.button(label, Some(send(message)), Tone::Secondary, palette));
    }
    body
}

fn question_part<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    lang: Language,
    palette: &Palette,
) -> Body<'a> {
    let mut body = column![head(Msg::ActivityPageDetailQuestionHead, lang, palette)];
    if let Some(question) = state.question() {
        body = body
            .push(rule_question(keys, state, question, lang, palette))
            .push(kit::dim(
                lang.text(Msg::ActivityPageQuestionConsequence),
                palette,
            ));
    }
    body
}

fn stage_word(stage: RuleStage, lang: Language) -> &'static str {
    lang.text(if stage == RuleStage::Automatic {
        Msg::ActivityPageStageAutomatic
    } else {
        Msg::ActivityPageStageWithOk
    })
}

fn rule_part<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    rule: ncrs_index::RuleId,
    lang: Language,
    palette: &Palette,
) -> Body<'a> {
    let Some(stage) = state.stages().iter().find(|listed| listed.rule == rule) else {
        return column![];
    };
    let is_automatic = stage.mail.stage == RuleStage::Automatic;
    let text_of = |words: String| -> Element<'a, Message> { kit::paragraph(words, palette) };
    let planned = state.planned_on(rule);
    let others = state.overlapping_rule_names(rule);
    let mut body = column![
        head(Msg::ActivityPageDetailRuleHead, lang, palette),
        bold_line(stage.name.clone(), font_size::BODY, palette.text),
        fact(
            Msg::ActivityPageFactWhen,
            text_of(conditions_text(
                &stage.spec,
                lang,
                &ncrs_index::KindCatalog::default()
            )),
            lang,
            palette
        ),
        fact(
            Msg::ActivityPageFactTarget,
            text_of(ncrs_intake::pattern_in_words(
                &stage.spec.filing_pattern,
                lang
            )),
            lang,
            palette
        ),
        fact(
            Msg::ActivityPageFactAccount,
            text_of(
                stage
                    .account
                    .as_deref()
                    .map(|id| state.account_name(id).to_owned())
                    .unwrap_or_default()
            ),
            lang,
            palette
        ),
        fact(
            Msg::ActivityPageFactStage,
            text_of(stage_word(stage.mail.stage, lang).to_owned()),
            lang,
            palette
        ),
        fact(
            Msg::ActivityPageFactInPlan,
            text_of(if planned > 0 {
                fill_template(
                    lang.text(Msg::ActivityPageInPlanWaiting),
                    &[("{count}", &planned.to_string())],
                )
            } else {
                lang.text(Msg::ActivityPageInPlanNone).to_owned()
            }),
            lang,
            palette
        ),
        fact(
            Msg::ActivityPageFactOtherRules,
            text_of(if others.is_empty() {
                lang.text(Msg::ActivityPageOtherRulesNone).to_owned()
            } else {
                others.join(", ")
            }),
            lang,
            palette
        ),
        kit::dim(
            lang.text(if is_automatic {
                Msg::ActivityPageExplainAutomatic
            } else {
                Msg::ActivityPageExplainWithOk
            }),
            palette
        ),
        keys.button(
            lang.text(Msg::ActivityPageRulesEdit),
            Some(send(ActivityMessage::EditRule(rule))),
            Tone::Secondary,
            palette
        ),
    ];
    let recent: Vec<&ActivityBatch> = state
        .batches()
        .iter()
        .filter(|batch| {
            batch
                .mail
                .as_ref()
                .is_some_and(|run| run.rules.iter().any(|(id, _)| *id == rule))
        })
        .take(RECENT_RUNS)
        .collect();
    if !recent.is_empty() {
        body = body.push(head(Msg::ActivityPageDetailRecentHead, lang, palette));
        for batch in recent {
            let word = batch.mail.as_ref().map_or("", |run| {
                lang.text(if run.automatic {
                    Msg::ActivityPageStageAutomatic
                } else {
                    Msg::ActivityPageStageWithOk
                })
            });
            let show = send(ActivityMessage::ShowRunInJournal(batch.run));
            body = body.push(
                row![
                    kit::dim(
                        fill_template(
                            lang.text(Msg::ActivityPageRecentRun),
                            &[
                                ("{when}", &state.short_time(batch.at, lang)),
                                ("{stage}", word),
                            ],
                        ),
                        palette,
                    ),
                    keys.take(
                        kit::text_link(
                            lang.text(Msg::ActivityPageLinkInJournal),
                            show.clone(),
                            palette,
                        ),
                        Some(&show),
                        palette,
                    ),
                ]
                .spacing(spacing::M),
            );
        }
    }
    body
}

fn run_part<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    batch: &ActivityBatch,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Body<'a> {
    let title = match (&batch.mail, common_source(batch, home)) {
        (None, Some(folder)) => fill_template(
            lang.text(Msg::ActivityPageRunTitleFrom),
            &[("{folder}", &folder)],
        ),
        _ => run_kind_text(batch, lang).to_owned(),
    };
    let files = files_text(batch.moves.len(), lang);
    let when = state.short_time(batch.at, lang);
    let facts = match batch.undone_at.filter(|_| batch.undone) {
        Some(at) => fill_template(
            lang.text(Msg::ActivityPageRunFactsUndone),
            &[
                ("{when}", &when),
                ("{files}", &files),
                ("{undone}", &state.short_time(at, lang)),
            ],
        ),
        None => fill_template(
            lang.text(Msg::ActivityPageRunFacts),
            &[("{when}", &when), ("{files}", &files)],
        ),
    };
    let mut body = column![
        head(Msg::ActivityPageDetailRunHead, lang, palette),
        bold_line(title, font_size::BODY, palette.text),
        kit::dim(facts, palette),
    ];
    if let Some(result) = state
        .result()
        .filter(|_| state.result_run() == Some(batch.run))
    {
        body = body.push(kit::note_box(undone_text(result, lang), palette));
    }
    if state
        .asked_batch()
        .is_some_and(|asked| asked.run == batch.run)
    {
        body = body.push(undo_question(keys, state, batch, lang, palette));
    } else if !batch.undone && state.asked_mail().is_none() {
        body = body.push(keys.button(
            lang.text(Msg::ActivityPageUndo),
            (!state.is_undoing()).then(|| send(ActivityMessage::AskUndo(batch.run))),
            Tone::Secondary,
            palette,
        ));
    }
    if !batch.stayed.is_empty() {
        body = body.push(stayed::block(keys, batch, home, lang, palette));
    }
    if batch.undone {
        if let Some(back) =
            stayed::back_block(keys, batch, !batch.stayed.is_empty(), home, lang, palette)
        {
            body = body.push(back);
        }
        return body;
    }
    let rows = match &batch.mail {
        Some(mail) => mail_rows(keys, state, batch, &mail.mails, home, lang, palette),
        None => move_rows(keys, batch, home, lang, palette),
    };
    for section in sections(
        vec![Group {
            intro: None,
            title: String::new(),
            rows,
        }],
        |_| true,
        None,
        palette,
    ) {
        body = body.push(section);
    }
    body
}
