//! The questions the activity page asks before an undo or about a rule.

use super::buttons::DetailButtons;
use super::*;

/// Cancel is what Enter does: an undo is only made by pressing its own button. The keyboard
/// reaches Cancel first, though it stands right of the other.
fn undo_buttons<'a>(
    keys: &DetailButtons,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let cancel = keys.enter_button(
        lang.text(Msg::DialogCancel),
        Some(send(ActivityMessage::CancelUndo)),
        Tone::Primary,
        palette,
    );
    let undo = keys.button(
        lang.text(Msg::ActivityPageUndo),
        Some(send(ActivityMessage::ConfirmUndo)),
        Tone::Secondary,
        palette,
    );
    vec![undo, cancel]
}

/// The question before a run is taken back, under the run, with what the undo will do.
pub(in crate::ui::activity) fn undo_question<'a>(
    keys: &DetailButtons,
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
    stacked_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: lang.text(Msg::ActivityUndoTitle).to_owned(),
            detail: Some(detail.join(SEGMENT_SEPARATOR)),
            lines: vec![undo_preview(state, batch, lang)],
            fine_print: undo_senders(state, batch, lang).into_iter().collect(),
            head_link: None,
            note: None,
            buttons: undo_buttons(keys, lang, palette),
        },
        palette,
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
    stacked_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: lang.text(Msg::ActivityUndoMailTitle).to_owned(),
            detail: Some(format!("{} \u{b7} {}", mail.sender, mail.subject)),
            lines: vec![undo_mail_preview(state, mail, lang)],
            fine_print: mail
                .files
                .first()
                .map(|path| {
                    fill_template(
                        lang.text(Msg::ActivityUndoFileFrom),
                        &[
                            ("{file}", &file_name(path)),
                            ("{folder}", &folder_of(path, home)),
                        ],
                    )
                })
                .into_iter()
                .collect(),
            head_link: None,
            note: None,
            buttons: undo_buttons(keys, lang, palette),
        },
        palette,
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
