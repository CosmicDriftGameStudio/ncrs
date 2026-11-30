//! The dialog that confirms a rule proposed from mail: the sender and the text as chips, the
//! target, the pattern, what happens to the mail, and the dry run over the mails above the
//! fold. The board is "Vorgeschlagene Regel bestätigen" of the learn mask.

use chrono::NaiveDate;
use iced::widget::{container, row, Row};
use iced::{alignment, Element};
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{Combinator, Condition, ConditionKind};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit::{self as page_kit, ChipKind, MenuItem, GAP_S};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::mail_confirm::{
    mail_confirm_dialog, MailConfirm, MailConfirmRow, MailProbe, MailProbeResult,
};

use super::condition_editor::CONDITION_VALUE_FIELD_IDS;
use super::rules::{
    destination_control, pattern_result, problem_text, send_form, MAIL_MOVE_FIELD_ID,
    NAME_FIELD_ID, PATTERN_FIELD_ID,
};
use crate::condition_editor::ConditionEdit;
use crate::message::{Message, RuleFormMessage};
use crate::rule_form::{MailProposal, RuleForm};
use crate::rules_page::{condition_sentence, RulesPage};

/// Mails listed in the dry run.
const VISIBLE_MAILS: usize = 5;
/// Characters of a subject or a file in the dry run.
const TRY_CHARS: usize = 34;
const RESULT_CHARS: usize = 28;
const KIND_WIDTH: f32 = 150.0;
const VALUE_WIDTH: f32 = 170.0;
const PATTERN_WIDTH: f32 = 260.0;
const FOLDER_WIDTH: f32 = 130.0;
const ADD_CONDITION: &str = "+";
const REMOVE_CONDITION: &str = "×";

pub(in crate::ui) fn dialog<'a>(
    state: &'a RulesPage,
    form: &'a RuleForm,
    proposal: &MailProposal,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let save = send_form(RuleFormMessage::Save);
    let rows = vec![
        MailConfirmRow {
            label: lang.text(Msg::RulesFormName).to_owned(),
            control: page_kit::text_field(
                "",
                &form.name,
                NAME_FIELD_ID,
                Some(|typed| send_form(RuleFormMessage::Name(typed))),
                save.clone(),
                palette,
            ),
        },
        MailConfirmRow {
            label: lang.text(Msg::RulesMailConfirmWhen).to_owned(),
            control: conditions_control(state, form, &save, lang, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::SortingRuleTarget).to_owned(),
            control: destination_control(form, filing, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::SortingRulePattern).to_owned(),
            control: pattern_control(form, &save, lang, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::RulesMailConfirmMailAfter).to_owned(),
            control: mail_after_control(form, proposal, &save, lang, palette),
        },
    ];
    mail_confirm_dialog(
        MailConfirm {
            title: lang.text(Msg::RulesFormTitleConfirm).to_owned(),
            subtitle: format!("{} · {}", proposal.sender_name, proposal.account_label),
            rows,
            probe_heading: lang.text(Msg::RulesTryHeading).to_owned(),
            probe: probe(state, form, lang),
            buttons: vec![
                kit::key_button(
                    lang.text(Msg::RulesFormCancel),
                    "Esc",
                    Some(send_form(RuleFormMessage::Cancel)),
                    Tone::Secondary,
                    palette,
                ),
                kit::enter_button(
                    lang.text(Msg::RulesFormSave),
                    (form.is_changed() && !form.saving).then_some(save),
                    Tone::Primary,
                    palette,
                ),
            ],
        },
        palette,
    )
}

fn edit(edit: ConditionEdit) -> Message {
    send_form(RuleFormMessage::Condition(edit))
}

/// The conditions in one wrapping line: the sender as a chip, the others as fields, "und"
/// between them and a plus at the end. The account is in the title.
fn conditions_control<'a>(
    state: &RulesPage,
    form: &RuleForm,
    save: &Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let joiner = lang.text(match form.conditions.combinator {
        Combinator::AllOf => Msg::RulesJoinerAll,
        Combinator::AnyOf => Msg::RulesJoinerAny,
    });
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    for (index, condition) in form.conditions.rows.iter().enumerate() {
        if condition.kind == ConditionKind::Account {
            continue;
        }
        if !items.is_empty() {
            items.push(page_kit::value_dim(joiner, palette));
        }
        items.push(condition_item(
            state, form, index, condition, save, lang, palette,
        ));
    }
    items.push(kit::button(
        ADD_CONDITION,
        form.conditions.can_add().then(|| edit(ConditionEdit::Add)),
        Tone::Secondary,
        palette,
    ));
    Row::with_children(items)
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(GAP_S)
        .into()
}

fn condition_item<'a>(
    state: &RulesPage,
    form: &RuleForm,
    index: usize,
    condition: &Condition,
    save: &Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    if condition.kind == ConditionKind::MailFrom || condition.negated {
        return page_kit::chip(
            &condition_sentence(condition, lang, state.kinds()),
            ChipKind::Own,
            Some(edit(ConditionEdit::Remove(index))),
            palette,
        );
    }
    let choices = form.conditions.kind_choices(index);
    let kinds: Vec<MenuItem<Message>> = choices
        .iter()
        .map(|&kind| {
            MenuItem::new(
                lang.text(kit::condition_kind_name(kind)),
                edit(ConditionEdit::Kind(index, kind)),
            )
        })
        .collect();
    let selected = choices
        .iter()
        .position(|&kind| kind == condition.kind)
        .unwrap_or_default();
    let value = CONDITION_VALUE_FIELD_IDS.get(index).map_or_else(
        || page_kit::value(condition.value.clone(), palette),
        |&id| {
            container(page_kit::text_field(
                "",
                &condition.value,
                id,
                Some(move |typed| edit(ConditionEdit::Value(index, typed))),
                save.clone(),
                palette,
            ))
            .width(VALUE_WIDTH)
            .into()
        },
    );
    row![
        page_kit::dropdown(KIND_WIDTH, &kinds, selected, palette),
        value,
        page_kit::icon_button(
            REMOVE_CONDITION,
            edit(ConditionEdit::Remove(index)),
            palette
        ),
    ]
    .spacing(GAP_S)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn pattern_control<'a>(
    form: &RuleForm,
    save: &Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = vec![container(page_kit::text_field(
        "",
        &form.pattern,
        PATTERN_FIELD_ID,
        Some(|typed| send_form(RuleFormMessage::Pattern(typed))),
        save.clone(),
        palette,
    ))
    .width(PATTERN_WIDTH)
    .into()];
    if let Some(path) = pattern_result(form, lang) {
        items.push(page_kit::value_dim(
            fill_template(
                lang.text(Msg::SortingPatternResult),
                &[("{path}", &format::ellipsize_middle(&path, RESULT_CHARS))],
            ),
            palette,
        ));
    }
    Row::with_children(items)
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(GAP_S)
        .into()
}

fn folder_shown(account: &str, folder: &str, lang: Language) -> String {
    fill_template(
        lang.text(Msg::RulesMailConfirmFolderShown),
        &[
            ("{account}", account),
            ("{folder}", &format::folder_name_shown(folder.trim(), lang)),
        ],
    )
}

fn mail_after_control<'a>(
    form: &RuleForm,
    proposal: &MailProposal,
    save: &Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let on = form.mail_move_on;
    let mut line = Row::new().push(page_kit::checkbox(
        if on { Check::On } else { Check::Off },
        Some(send_form(RuleFormMessage::MailMoveOn(!on))),
        Some(lang.text(Msg::RulesMailConfirmMoveTo)),
        palette,
    ));
    if on {
        line = line
            .push(
                container(page_kit::text_field(
                    lang.text(Msg::RulesFormMailMoveToPlaceholder),
                    &form.mail_move_to,
                    MAIL_MOVE_FIELD_ID,
                    Some(|typed| send_form(RuleFormMessage::MailMoveTo(typed))),
                    save.clone(),
                    palette,
                ))
                .width(FOLDER_WIDTH),
            )
            .push(page_kit::value_dim(
                folder_shown(&proposal.account_label, &form.mail_move_to, lang),
                palette,
            ))
            .push(page_kit::value_dim(
                fill_template(
                    lang.text(Msg::RulesMailConfirmOwnFolders),
                    &[("{account}", &proposal.account_label)],
                ),
                palette,
            ));
    }
    line.spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(GAP_S)
        .into()
}

fn date_text(date: Option<NaiveDate>, lang: Language) -> String {
    let pattern = match lang.base() {
        Language::German => "%d.%m.%Y",
        _ => "%Y-%m-%d",
    };
    date.map(|day| day.format(pattern).to_string())
        .unwrap_or_default()
}

/// The dry run: how many of the mails lie in the target already now and before, the mails on
/// the left and the files they would be filed as on the right.
fn probe(state: &RulesPage, form: &RuleForm, lang: Language) -> MailProbe {
    let note = |text: String, is_error: bool| MailProbe::Note { text, is_error };
    if let Some(detail) = state.problem().or(form.failure.as_deref()) {
        return note(problem_text(detail, lang), true);
    }
    match &form.mail_try {
        None => note(
            if form.is_valid() {
                lang.text(Msg::RulesTryLooking)
            } else {
                lang.text(Msg::RulesMailTryExplain)
            }
            .to_owned(),
            false,
        ),
        Some(Err(detail)) => note(
            fill_template(
                lang.text(Msg::RulesTryFailed),
                &[("{detail}", &format::ellipsize_end(detail, TRY_CHARS * 2))],
            ),
            true,
        ),
        Some(Ok(tried)) if tried.mails.is_empty() => {
            note(lang.text(Msg::RulesMailTryEmpty).to_owned(), false)
        }
        Some(Ok(tried)) => {
            let shown = tried.mails.iter().take(VISIBLE_MAILS);
            let hidden = tried.mails.len().saturating_sub(VISIBLE_MAILS);
            MailProbe::Result(MailProbeResult {
                good: fill_template(
                    lang.text(Msg::RulesMailTryLieHits),
                    &[
                        ("{lying}", &tried.lying.to_string()),
                        ("{hits}", &tried.mails.len().to_string()),
                    ],
                ),
                rest: fill_template(
                    lang.text(Msg::RulesMailTryLieBefore),
                    &[
                        ("{before_lying}", &tried.before_lying.to_string()),
                        ("{before}", &tried.before.to_string()),
                    ],
                ),
                explain: lang.text(Msg::RulesMailTryExplain).to_owned(),
                mails_head: fill_template(
                    lang.text(Msg::RulesMailTryMails),
                    &[("{count}", &tried.mails.len().to_string())],
                ),
                mails: shown
                    .clone()
                    .map(|mail| {
                        (
                            date_text(mail.sent_at, lang),
                            format::ellipsize_end(&mail.subject, TRY_CHARS),
                        )
                    })
                    .collect(),
                mails_more: (hidden > 0).then(|| {
                    fill_template(
                        lang.text(Msg::RulesMailTryMore),
                        &[("{count}", &hidden.to_string())],
                    )
                }),
                files_head: fill_template(
                    lang.text(Msg::RulesMailTryFiles),
                    &[("{count}", &tried.file_count().to_string())],
                ),
                files: shown
                    .flat_map(|mail| &mail.files)
                    .take(VISIBLE_MAILS)
                    .map(|file| {
                        let below = file
                            .file
                            .strip_prefix(&file.target_folder)
                            .unwrap_or(&file.file);
                        format::ellipsize_middle(
                            &std::path::Path::new(&file.target_name)
                                .join(below)
                                .display()
                                .to_string(),
                            TRY_CHARS,
                        )
                    })
                    .collect(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_is_shown_by_its_name_not_the_server_name() {
        assert_eq!(
            folder_shown("Privat", "INBOX", Language::German),
            "Privat › Posteingang"
        );
        assert_eq!(
            folder_shown("Privat", "Arzt", Language::German),
            "Privat › Arzt"
        );
    }
}
