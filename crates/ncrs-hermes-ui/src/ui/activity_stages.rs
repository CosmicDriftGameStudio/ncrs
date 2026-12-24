//! The rules of mail on the activity page: one row per rule with its stage, and the question
//! whether it may run by itself under the row it is about.

use ncrs_config::palette::Palette;
use ncrs_filing::filing::ActivityRuleStage;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::activity_rows::question_row;
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::format;
use ncrs_ui_kit::setting_rows::SettingRow;
use ncrs_ui_kit::stage_row::{stage_row, NoteInk, StageControl, StageCounter, StageRow};

use crate::activity_page::ActivityPage;
use crate::automatic_ask::AutomaticAsk;
use crate::message::{ActivityMessage, Message, RulesMessage};
use crate::page_list::{entry, BoardLine, Item, Line, ENTER_KEY};
use crate::ui::automatic_ask as automatic_ask_ui;

fn send(message: ActivityMessage) -> Message {
    Message::Activity(message)
}

/// One row per rule that works on mail: name, account, its stage as "mit OK | automatisch",
/// what the rule did, and under it what comes next. A rule whose account has trouble cannot
/// be made automatic.
pub(in crate::ui) fn stage_rows<'a>(
    state: &ActivityPage,
    ask: Option<(&AutomaticAsk, ConfirmFocus)>,
    filter: &str,
    lang: Language,
    palette: &Palette,
) -> Vec<Item<'a>> {
    let needle = filter.to_lowercase();
    let mut rows = Vec::new();
    for stage in state.stages().iter().filter(|stage| {
        needle.is_empty()
            || stage.name.to_lowercase().contains(&needle)
            || stage
                .account
                .as_deref()
                .is_some_and(|account| state.account_name(account).to_lowercase().contains(&needle))
    }) {
        rows.push(Item::of(
            stage_row_of(state, stage, lang, palette),
            stage_line(state, stage, lang),
        ));
        if let Some((asked, focus)) = ask.filter(|(asked, _)| asked.rule == stage.rule) {
            rows.push(Item::plain(question_row(automatic_ask_ui::inline(
                asked,
                &stage.name,
                stage.filed_mails,
                focus,
                lang,
                palette,
            ))));
        }
    }
    rows
}

/// A rule whose account has trouble, or that clashes with another one, cannot run by itself.
fn is_locked(state: &ActivityPage, stage: &ActivityRuleStage) -> bool {
    stage
        .account
        .as_deref()
        .is_some_and(|account| state.account_has_trouble(account))
        || state.conflicting_rule_name(stage.rule).is_some()
}

/// What turns the stage of the rule to the other side; `None` where it is locked.
fn stage_switch(state: &ActivityPage, stage: &ActivityRuleStage) -> Option<Message> {
    if stage.mail.stage == RuleStage::Automatic {
        return Some(send(ActivityMessage::SetRuleWithOk(stage.rule)));
    }
    (!is_locked(state, stage)).then(|| {
        Message::Rules(RulesMessage::AskAutomatic {
            rule: stage.rule,
            oks: stage.mail.unchanged_oks,
        })
    })
}

fn stage_line(state: &ActivityPage, stage: &ActivityRuleStage, lang: Language) -> BoardLine {
    let switch = stage_switch(state, stage);
    let other_side = if stage.mail.stage == RuleStage::Automatic {
        Msg::ActivityPageStageWithOk
    } else {
        Msg::ActivityPageStageAutomatic
    };
    BoardLine::row(Line::Stage(stage.rule), 0)
        .enter(Some(send(ActivityMessage::FocusDetail)))
        .space(switch.clone())
        .menu(vec![vec![
            entry(
                Msg::ActivityPageRulesEdit,
                ENTER_KEY,
                Some(send(ActivityMessage::EditRule(stage.rule))),
            ),
            entry(other_side, lang.text(Msg::SpaceKeyNameSpace), switch),
        ]])
}

fn stage_row_of<'a>(
    state: &ActivityPage,
    stage: &ActivityRuleStage,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let is_automatic = stage.mail.stage == RuleStage::Automatic;
    let has_trouble = stage
        .account
        .as_deref()
        .is_some_and(|account| state.account_has_trouble(account));
    let clashing_rule = state.conflicting_rule_name(stage.rule);
    let is_locked = is_locked(state, stage);
    let switch = stage_switch(state, stage);
    let has_question = state
        .question()
        .is_some_and(|question| question.rule == stage.rule);
    let account = stage
        .account
        .as_deref()
        .map(|account| state.account_name(account).to_owned());
    let on_with_ok = switch.clone().filter(|_| is_automatic);
    let on_automatic = switch.clone().filter(|_| !is_automatic);
    let done = stage.mail.unchanged_oks.min(UNCHANGED_OKS_FOR_AUTOMATIC) as usize;
    let of = UNCHANGED_OKS_FOR_AUTOMATIC as usize;
    let counter = (!is_automatic && !is_locked).then(|| StageCounter {
        label: fill_template(
            lang.text(Msg::RulesFormStageProgress),
            &[("{done}", &done.to_string()), ("{of}", &of.to_string())],
        ),
        done,
        of,
    });
    let trailing_note = if has_trouble {
        Some((
            lang.text(Msg::ActivityPageStagePaused).to_owned(),
            NoteInk::Dim,
        ))
    } else if stage.taken_back > 0 {
        Some((
            fill_template(
                lang.text(Msg::ActivityPageStageTakenBack),
                &[("{count}", &format::grouped(stage.taken_back, lang))],
            ),
            NoteInk::Warning,
        ))
    } else {
        hits_and_plan(state, stage, lang)
    };
    let may_go_back =
        is_automatic && !is_locked && stage.taken_back == 0 && stage.mail.unchanged_oks > 0;
    let back_to_ok = may_go_back
        .then(|| {
            on_with_ok
                .clone()
                .map(|on_press| (lang.text(Msg::ActivityRuleBackToOk).to_owned(), on_press))
        })
        .flatten()
        .or_else(|| {
            has_question.then(|| {
                (
                    lang.text(Msg::ActivityPageLinkAnswerInJournal).to_owned(),
                    send(ActivityMessage::ShowQuestionInJournal),
                )
            })
        });
    let trailing = trailing_note.filter(|_| !may_go_back);
    let waits_for_mailbox = has_trouble.then(|| {
        fill_template(
            lang.text(Msg::ActivityPageStageWaitsMailbox),
            &[("{account}", account.as_deref().unwrap_or_default())],
        )
    });
    let clash_note = clashing_rule.map(|other| {
        fill_template(
            lang.text(Msg::ActivityPageStageLockedConflict),
            &[("{rule}", other)],
        )
    });
    let (explanation, explanation_ink) = if is_locked {
        (
            [waits_for_mailbox, clash_note]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" \u{b7} "),
            NoteInk::Dim,
        )
    } else if has_question {
        (question_open_text(state, lang), NoteInk::Warning)
    } else {
        (
            match stage.automatic_since.filter(|_| is_automatic) {
                Some(since) if stage.taken_back == 0 && stage.mail.unchanged_oks > 0 => {
                    fill_template(
                        lang.text(Msg::ActivityPageStageSinceConfirmed),
                        &[
                            ("{date}", &state.short_day(since, lang)),
                            ("{count}", &stage.mail.unchanged_oks.to_string()),
                        ],
                    )
                }
                Some(since) => fill_template(
                    lang.text(Msg::ActivityPageStageSince),
                    &[
                        ("{date}", &state.short_day(since, lang)),
                        ("{count}", &format::grouped(stage.taken_back, lang)),
                    ],
                ),
                None => stage_explanation(stage.mail.unchanged_oks, is_automatic, lang),
            },
            NoteInk::Dim,
        )
    };
    stage_row(
        StageRow {
            name: stage.name.clone(),
            account,
            control: StageControl {
                with_ok_label: lang.text(Msg::ActivityPageStageWithOk),
                automatic_label: lang.text(Msg::ActivityPageStageAutomatic),
                automatic_is_on: is_automatic,
                on_with_ok,
                on_automatic,
                counter,
            },
            trailing,
            back_to_ok,
            explanation,
            explanation_ink,
            is_locked,
        },
        switch.into_iter().collect(),
        palette,
    )
}

/// "48 Treffer" for a rule that runs by itself, "1 im Plan": what waits on a rule in the open plan.
pub(in crate::ui) fn hits_and_plan(
    state: &ActivityPage,
    stage: &ActivityRuleStage,
    lang: Language,
) -> Option<(String, NoteInk)> {
    let mut parts = Vec::new();
    if stage.filed_mails > 0 && stage.mail.stage == RuleStage::Automatic {
        parts.push(fill_template(
            lang.text(Msg::ActivityPageStageHits),
            &[("{count}", &format::grouped(stage.filed_mails, lang))],
        ));
    }
    let planned = state.planned_on(stage.rule);
    if planned > 0 {
        parts.push(fill_template(
            lang.text(Msg::ActivityPageStagePlanned),
            &[("{count}", &format::grouped(planned as u64, lang))],
        ));
    }
    (!parts.is_empty()).then(|| (parts.join(" \u{b7} "), NoteInk::Dim))
}

/// "25.11. Auftragsbestätigung abgelegt · Frage offen" when the undone run is known.
fn question_open_text(state: &ActivityPage, lang: Language) -> String {
    match state
        .question()
        .and_then(|question| question.filed.as_ref())
    {
        Some(filed) => {
            let date = state.short_day(filed.at, lang);
            match &filed.kind {
                Some(kind) => fill_template(
                    lang.text(Msg::ActivityPageStageQuestionDidAs),
                    &[
                        ("{date}", &date),
                        ("{subject}", &filed.subject),
                        ("{kind}", kind),
                    ],
                ),
                None => fill_template(
                    lang.text(Msg::ActivityPageStageQuestionDid),
                    &[("{date}", &date), ("{subject}", &filed.subject)],
                ),
            }
        }
        None => lang.text(Msg::ActivityPageStageQuestionOpen).to_owned(),
    }
}

fn stage_explanation(unchanged_oks: u32, is_automatic: bool, lang: Language) -> String {
    if is_automatic {
        return lang.text(Msg::ActivityPageStageRunsAlone).to_owned();
    }
    let missing = UNCHANGED_OKS_FOR_AUTOMATIC.saturating_sub(unchanged_oks);
    if missing == 0 {
        return lang.text(Msg::ActivityPageStageAsking).to_owned();
    }
    if missing == 1 {
        return lang.text(Msg::ActivityPageStageNextOkAsks).to_owned();
    }
    fill_template(
        lang.text(Msg::ActivityPageStageOksMissing),
        &[("{count}", &missing.to_string())],
    )
}
