//! The questions the activity page asks before an undo or about a rule.

use super::buttons::DetailButtons;
use super::*;
use crate::ui::question;

const UNDO_ANSWERS: (Message, Message) = (
    Message::Activity(ActivityMessage::CancelUndo),
    Message::Activity(ActivityMessage::ConfirmUndo),
);

/// The question before a run is taken back, under the run, with what the undo will do.
pub(in crate::ui::activity) fn undo_question<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    batch: &ActivityBatch,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut detail = vec![run_kind_text(batch, lang).to_owned()];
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
    question::undo(
        Msg::ActivityUndoTitle,
        detail.join(SEGMENT_SEPARATOR),
        undo_preview(state, batch, lang),
        undo_senders(state, batch),
        UNDO_ANSWERS,
        (keys.answer, lang, palette),
    )
}

/// The question before one mail of a run is taken back, under the mail.
pub(in crate::ui::activity) fn undo_mail_question<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    mail: &ActivityMail,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let origin = mail.files.first().map(|path| {
        fill_template(
            lang.text(Msg::ActivityUndoFileFrom),
            &[
                ("{file}", &file_name(path)),
                ("{folder}", &folder_of(path, home)),
            ],
        )
    });
    question::undo(
        Msg::ActivityUndoMailTitle,
        format!("{} \u{b7} {}", mail.sender, mail.subject),
        undo_mail_preview(state, mail, lang),
        origin,
        UNDO_ANSWERS,
        (keys.answer, lang, palette),
    )
}

/// "Regel <name>: zurück auf „mit OK“?" under the run that was taken back.
pub(in crate::ui::activity) fn rule_question<'a>(
    keys: &DetailButtons,
    state: &ActivityPage,
    question: &RuleQuestion,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    stacked_question(
        InlineQuestion {
            tone: QuestionTone::Warning,
            title: fill_template(
                lang.text(Msg::ActivityRuleQuestionTitle),
                &[("{rule}", &question.name)],
            ),
            detail: Some(rule_question_reason(state, question, lang)),
            lines: Vec::new(),
            fine_print: Vec::new(),
            head_link: None,
            note: None,
            buttons: vec![
                keys.enter_button(
                    lang.text(Msg::ActivityRuleBackToOk),
                    Some(send(ActivityMessage::ReturnRuleToOk)),
                    Tone::Primary,
                    palette,
                ),
                keys.button(
                    lang.text(Msg::ActivityRuleChange),
                    Some(send(ActivityMessage::ChangeRule)),
                    Tone::Secondary,
                    palette,
                ),
                keys.button(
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

/// Why the rule is asked about: what its undone run filed, else that it filed by itself.
pub(in crate::ui::activity) fn rule_question_reason(
    state: &ActivityPage,
    question: &RuleQuestion,
    lang: Language,
) -> String {
    let Some(filed) = &question.filed else {
        return lang.text(Msg::ActivityRuleQuestionNote).to_owned();
    };
    let date = state.short_day(filed.at, lang);
    match &filed.kind {
        Some(kind) => fill_template(
            lang.text(Msg::ActivityRuleQuestionDidAs),
            &[
                ("{date}", &date),
                ("{subject}", &filed.subject),
                ("{kind}", kind),
            ],
        ),
        None => fill_template(
            lang.text(Msg::ActivityRuleQuestionDid),
            &[("{date}", &date), ("{subject}", &filed.subject)],
        ),
    }
}
