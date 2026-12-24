//! The question "Ab jetzt automatisch?" over a rule of mail that was confirmed
//! often enough without a change.

use iced::{Element, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::UNCHANGED_OKS_FOR_AUTOMATIC;
use ncrs_ui_kit::activity_rows::{inline_question, InlineQuestion, QuestionTone};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::kit::Tone;

use crate::automatic_ask::AutomaticAsk;
use crate::message::{Message, RulesMessage};
use crate::rules_page::{rule_title, RulesPage};
use crate::ui::question;

/// `rules` names the rule when its list is loaded; a rule that is not in it is
/// called "the rule".
pub fn dialog<'a>(
    ask: &AutomaticAsk,
    rules: Option<&RulesPage>,
    focus: ConfirmFocus,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let name = rules
        .and_then(|page| {
            let listed = page.rows().iter().find(|row| row.rule.id == ask.rule)?;
            Some(rule_title(&listed.rule.spec, lang, page.kinds()))
        })
        .unwrap_or_else(|| lang.text(Msg::RulesAutomaticAskThisRule).to_owned());
    let times = if ask.oks == 3 {
        lang.text(Msg::RulesTimesThree).to_owned()
    } else {
        fill_template(
            lang.text(Msg::RulesTimesN),
            &[("{count}", &ask.oks.to_string())],
        )
    };
    let text = fill_template(
        lang.text(Msg::RulesAutomaticAskQuestion),
        &[("{rule}", &name), ("{times}", &times)],
    );
    question::dialog(
        question::confirm(
            lang.text(Msg::RulesAutomaticAskTitle).to_owned(),
            text,
            (Msg::RulesAutomaticAskLater, answer(false)),
            (Msg::RulesAutomaticAskYes, answer(true), Tone::Primary),
            (focus, window, lang),
        ),
        palette,
    )
}

fn answer(yes: bool) -> Message {
    Message::Rules(RulesMessage::AutomaticAnswer(yes))
}

/// The same question under the rule on the activity page; before the rule was confirmed often
/// enough it says so and offers "Trotzdem automatisch".
pub fn inline<'a>(
    ask: &AutomaticAsk,
    rule_name: &str,
    earlier_mails: u64,
    focus: ConfirmFocus,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let enough = ask.oks >= UNCHANGED_OKS_FOR_AUTOMATIC;
    let times = if ask.oks == 3 {
        lang.text(Msg::RulesTimesThree).to_owned()
    } else {
        fill_template(
            lang.text(Msg::RulesTimesN),
            &[("{count}", &ask.oks.to_string())],
        )
    };
    let (title, note, yes, later) = if enough {
        (
            fill_template(
                lang.text(Msg::ActivityAskTitleConfirmed),
                &[("{rule}", rule_name), ("{times}", &times)],
            ),
            Msg::ActivityAskNoteConfirmed,
            Msg::ActivityAskYes,
            Msg::RulesAutomaticAskLater,
        )
    } else {
        (
            fill_template(
                lang.text(Msg::ActivityAskTitleEarly),
                &[
                    ("{rule}", rule_name),
                    ("{done}", &ask.oks.to_string()),
                    ("{of}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string()),
                ],
            ),
            Msg::ActivityAskNoteEarly,
            Msg::RulesAutomaticConfirmAnyway,
            Msg::ActivityAskKeepWithOk,
        )
    };
    inline_question(
        InlineQuestion {
            tone: if enough {
                QuestionTone::Accent
            } else {
                QuestionTone::Warning
            },
            title,
            detail: None,
            lines: vec![lang.text(Msg::ActivityAskNoteEarly).to_owned()],
            fine_print: {
                let mut lines = Vec::new();
                if enough && earlier_mails > 0 {
                    lines.push(fill_template(
                        lang.text(Msg::ActivityAskNoteEarlierMails),
                        &[("{count}", &earlier_mails.to_string())],
                    ));
                }
                if enough {
                    lines.push(lang.text(note).to_owned());
                }
                lines
            },
            head_link: None,
            note: None,
            buttons: vec![
                question::answer(
                    lang.text(yes),
                    Some(answer(true)),
                    Tone::Secondary,
                    focus == ConfirmFocus::Confirm,
                    palette,
                ),
                question::answer(
                    lang.text(later),
                    Some(answer(false)),
                    Tone::Primary,
                    focus == ConfirmFocus::Cancel,
                    palette,
                ),
            ],
        },
        palette,
    )
}
