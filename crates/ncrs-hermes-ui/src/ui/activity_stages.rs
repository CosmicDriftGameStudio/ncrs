//! The rules of mail on the activity page: one row per rule with its stage, and the question
//! whether it may run by itself under the row it is about.

use ncrs_config::palette::Palette;
use ncrs_filing::filing::ActivityRuleStage;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::activity_rows::question_row;
use ncrs_ui_kit::format;
use ncrs_ui_kit::setting_rows::SettingRow;
use ncrs_ui_kit::stage_row::{stage_row, NoteInk, StageControl, StageCounter, StageRow};

use crate::activity_page::ActivityPage;
use crate::automatic_ask::AutomaticAsk;
use crate::message::{ActivityMessage, Message, RulesMessage};
use crate::ui::automatic_ask as automatic_ask_ui;

fn send(message: ActivityMessage) -> Message {
    Message::Activity(message)
}

/// One row per rule that works on mail: name, account, its stage as "mit OK | automatisch",
/// what the rule did, and under it what comes next. A rule whose account has trouble cannot
/// be made automatic.
pub(in crate::ui) fn stage_rows<'a>(
    state: &ActivityPage,
    ask: Option<&AutomaticAsk>,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let mut rows = Vec::new();
    for stage in state.stages() {
        rows.push(stage_row_of(state, stage, lang, palette));
        if let Some(asked) = ask.filter(|asked| asked.rule == stage.rule) {
            rows.push(question_row(automatic_ask_ui::inline(
                asked,
                &stage.name,
                lang,
                palette,
            )));
        }
    }
    rows
}

fn stage_row_of<'a>(
    state: &ActivityPage,
    stage: &ActivityRuleStage,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let is_automatic = stage.mail.stage == RuleStage::Automatic;
    let is_locked = stage
        .account
        .as_deref()
        .is_some_and(|account| state.account_has_trouble(account));
    let has_question = state
        .question()
        .is_some_and(|question| question.rule == stage.rule);
    let account = stage
        .account
        .as_deref()
        .map(|account| state.account_name(account).to_owned());
    let on_with_ok = is_automatic.then(|| send(ActivityMessage::SetRuleWithOk(stage.rule)));
    let on_automatic = (!is_automatic && !is_locked).then(|| {
        Message::Rules(RulesMessage::AskAutomatic {
            rule: stage.rule,
            oks: stage.mail.unchanged_oks,
        })
    });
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
    let trailing = if is_locked {
        Some((
            lang.text(Msg::ActivityPageStagePassword).to_owned(),
            NoteInk::Error,
        ))
    } else if stage.taken_back > 0 {
        Some((
            fill_template(
                lang.text(Msg::ActivityPageStageTakenBack),
                &[("{count}", &format::grouped(stage.taken_back))],
            ),
            NoteInk::Warning,
        ))
    } else if stage.filed_mails > 0 {
        Some((
            fill_template(
                lang.text(Msg::ActivityPageStageHits),
                &[("{count}", &format::grouped(stage.filed_mails))],
            ),
            NoteInk::Dim,
        ))
    } else {
        None
    };
    let (explanation, explanation_ink) = if is_locked {
        (
            fill_template(
                lang.text(Msg::ActivityPageStageLockedPassword),
                &[("{account}", account.as_deref().unwrap_or_default())],
            ),
            NoteInk::Dim,
        )
    } else if has_question {
        (
            lang.text(Msg::ActivityPageStageQuestionOpen).to_owned(),
            NoteInk::Warning,
        )
    } else {
        (
            match stage.automatic_since.filter(|_| is_automatic) {
                Some(since) => fill_template(
                    lang.text(Msg::ActivityPageStageSince),
                    &[
                        ("{date}", &state.short_day(since, lang)),
                        ("{count}", &format::grouped(stage.taken_back)),
                    ],
                ),
                None => stage_explanation(stage.mail.unchanged_oks, is_automatic, lang),
            },
            NoteInk::Dim,
        )
    };
    let keys = [on_with_ok.clone(), on_automatic.clone()]
        .into_iter()
        .flatten()
        .collect();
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
            explanation,
            explanation_ink,
            is_locked,
        },
        keys,
        palette,
    )
}

fn stage_explanation(unchanged_oks: u32, is_automatic: bool, lang: Language) -> String {
    if is_automatic {
        return lang.text(Msg::ActivityPageStageRunsAlone).to_owned();
    }
    let missing = UNCHANGED_OKS_FOR_AUTOMATIC.saturating_sub(unchanged_oks);
    if missing <= 1 {
        return lang.text(Msg::ActivityPageStageNextOkAsks).to_owned();
    }
    fill_template(
        lang.text(Msg::ActivityPageStageOksMissing),
        &[("{count}", &missing.to_string())],
    )
}
