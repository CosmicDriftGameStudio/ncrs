//! The dialog that confirms a rule proposed from mail: the sender and the text as chips, the
//! target, the pattern, what happens to the mail, and the dry run over the mails above the
//! fold. The board is "Vorgeschlagene Regel bestätigen" of the learn mask.

use chrono::NaiveDate;
use iced::widget::{container, Column, Row};
use iced::{alignment, Element};
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{Combinator, ConditionKind};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit::{self as page_kit, ProbeRow, GAP_S, GAP_XS};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::mail_confirm::{
    mail_confirm_dialog, MailConfirm, MailConfirmRow, MailProbe, MailProbeResult,
};

use super::condition_editor::{add_condition_link, condition_editor_rows, ConditionHost};
use super::rules::{
    destination_control, mail_folder_control, pattern_control, problem_text, send_form,
    subfolder_control, NAME_FIELD_ID,
};
use crate::condition_editor::ConditionEdit;
use crate::message::{Message, RuleFormMessage};
use crate::rule_form::{MailProposal, RuleForm};
use crate::rules_page::RulesPage;

/// Mails listed in the dry run.
const VISIBLE_MAILS: usize = 5;
/// Characters of a subject or a file in the dry run.
const TRY_CHARS: usize = 34;
const FOLDER_WIDTH: f32 = 220.0;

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
            control: conditions_control(form, &save, lang, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::SortingRuleTarget).to_owned(),
            control: destination_control(form, filing, lang, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::RulesFormSubfolder).to_owned(),
            control: subfolder_control(form, filing, lang, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::SortingRulePattern).to_owned(),
            control: pattern_control(form, save.clone(), lang, palette),
        },
        MailConfirmRow {
            label: lang.text(Msg::RulesMailConfirmMailAfter).to_owned(),
            control: mail_after_control(form, proposal, lang, palette),
        },
    ];
    mail_confirm_dialog(
        MailConfirm {
            title: lang.text(Msg::RulesFormTitleConfirm).to_owned(),
            subtitle: format!("{} · {}", proposal.sender_name, proposal.account_label),
            intro: derivation(form, lang),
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

/// Where the rule comes from, so that it can be checked against the dry run in the same card:
/// the mails of the dry run and what the conditions ask of them. `None` until the dry run is in.
fn derivation(form: &RuleForm, lang: Language) -> Option<String> {
    let Some(Ok(tried)) = &form.mail_try else {
        return None;
    };
    let count = tried.mails.len();
    if count == 0 {
        return None;
    }
    let mut reasons: Vec<String> = form
        .conditions
        .rows
        .iter()
        .filter(|condition| !condition.negated && !condition.value.trim().is_empty())
        .filter_map(|condition| match condition.kind {
            ConditionKind::MailFrom => Some(lang.text(Msg::RulesMailReasonSender).to_owned()),
            ConditionKind::Subject => Some(fill_template(
                lang.text(Msg::RulesMailReasonSubject),
                &[("{value}", condition.value.trim())],
            )),
            _ => None,
        })
        .collect();
    let target_name = tried
        .mails
        .iter()
        .flat_map(|mail| &mail.files)
        .map(|file| file.target_name.as_str())
        .next();
    if let (true, Some(target)) = (tried.lying == count, target_name) {
        reasons.push(fill_template(
            lang.text(Msg::RulesMailReasonLying),
            &[("{target}", target)],
        ));
    }
    let because = if reasons.is_empty() {
        String::new()
    } else {
        format!(": {}", reasons.join(", "))
    };
    let (text, count_text) = if count == 1 {
        (Msg::RulesMailConfirmDerivedOne, String::new())
    } else {
        (Msg::RulesMailConfirmDerived, count.to_string())
    };
    Some(fill_template(
        lang.text(text),
        &[("{count}", &count_text), ("{because}", &because)],
    ))
}

fn wrap_condition(edit: ConditionEdit) -> Message {
    send_form(RuleFormMessage::Condition(edit))
}

/// The conditions as the field rows of the rule dialog, so that one rule reads the same in both.
/// The account is in the title.
fn conditions_control<'a>(
    form: &RuleForm,
    save: &Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let host = ConditionHost {
        wrap: wrap_condition,
        on_submit: save,
        lang,
        palette,
    };
    let mut column = Column::new().spacing(GAP_XS);
    for (index, (problem, control)) in condition_editor_rows(&form.conditions, &host)
        .into_iter()
        .enumerate()
    {
        if form
            .conditions
            .rows
            .get(index)
            .is_some_and(|condition| condition.kind == ConditionKind::Account)
        {
            continue;
        }
        column = column.push(control);
        if let Some(block) = problem {
            column = column.push(kit::error_block(block, palette));
        }
    }
    let joined = lang.text(match form.conditions.combinator {
        Combinator::AllOf => Msg::RulesMailConfirmAllMustMatch,
        Combinator::AnyOf => Msg::RulesMailConfirmOneMustMatch,
    });
    column
        .push(
            Row::new()
                .push(add_condition_link(&form.conditions, &host))
                .push(page_kit::value_dim(joined, palette))
                .spacing(GAP_S)
                .align_y(alignment::Vertical::Center),
        )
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
        line = line.push(
            container(mail_folder_control(form, FOLDER_WIDTH, lang, palette)).width(FOLDER_WIDTH),
        );
        let typed = form.mail_move_to.trim();
        if format::folder_name_shown(typed, lang) != typed {
            line = line.push(page_kit::value_dim(
                folder_shown(&proposal.account_label, &form.mail_move_to, lang),
                palette,
            ));
        }
    }
    Column::new()
        .push(
            line.spacing(GAP_S)
                .align_y(alignment::Vertical::Center)
                .wrap()
                .vertical_spacing(GAP_S),
        )
        .push(page_kit::hint(
            lang.text(Msg::RulesMailConfirmOwnFolders),
            palette,
        ))
        .spacing(GAP_XS)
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
                rest: if form.is_edited() {
                    fill_template(
                        lang.text(Msg::RulesMailTryLieBefore),
                        &[
                            ("{before_lying}", &tried.before_lying.to_string()),
                            ("{before}", &tried.before.to_string()),
                        ],
                    )
                } else {
                    String::new()
                },
                explain: lang.text(Msg::RulesMailTryExplain).to_owned(),
                heads: (
                    fill_template(
                        lang.text(Msg::RulesMailTryMails),
                        &[("{count}", &tried.mails.len().to_string())],
                    ),
                    fill_template(
                        lang.text(Msg::RulesMailTryFiles),
                        &[("{count}", &tried.file_count().to_string())],
                    ),
                ),
                rows: shown
                    .map(|mail| {
                        let mut files = mail.files.iter().map(|file| {
                            let below = file
                                .file
                                .strip_prefix(&file.target_folder)
                                .unwrap_or(&file.file);
                            format::ellipsize_middle(&below.display().to_string(), TRY_CHARS)
                        });
                        ProbeRow {
                            lead: Some(date_text(mail.sent_at, lang)),
                            left: format::ellipsize_end(&mail.subject, TRY_CHARS),
                            right: files.next().unwrap_or_default(),
                            tag: (mail.files.len() > 1)
                                .then(|| format!("+{}", mail.files.len() - 1)),
                        }
                    })
                    .collect(),
                more: (hidden > 0).then(|| {
                    fill_template(
                        lang.text(Msg::RulesMailTryMore),
                        &[("{count}", &hidden.to_string())],
                    )
                }),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition_editor::ConditionEdit;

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

    fn tried_mail(subject: &str) -> ncrs_filing::sorting::TriedMail {
        ncrs_filing::sorting::TriedMail {
            subject: subject.to_owned(),
            sent_at: None,
            files: vec![ncrs_filing::sorting::PlannedFile {
                file: "/docs/2026/a.pdf".into(),
                already_there: true,
                target_name: "Z1 Rechnungen".to_owned(),
                target_folder: "/docs".into(),
            }],
        }
    }

    fn form_asking_for_a_sender(lying: usize) -> RuleForm {
        let mut form = RuleForm::new();
        form.update(RuleFormMessage::Condition(ConditionEdit::Kind(
            0,
            ConditionKind::MailFrom,
        )));
        form.update(RuleFormMessage::Condition(ConditionEdit::Value(
            0,
            "amazon.example".to_owned(),
        )));
        form.mail_try = Some(Ok(ncrs_filing::sorting::MailTry {
            mails: vec![tried_mail("Rechnung 1"), tried_mail("Rechnung 2")],
            before: 0,
            lying,
            before_lying: 0,
        }));
        form
    }

    #[test]
    fn the_derivation_names_the_mails_the_sender_and_where_they_lie_already() {
        let text = derivation(&form_asking_for_a_sender(2), Language::German).unwrap();

        assert!(text.contains("aus den 2 Mails"), "{text}");
        assert!(
            text.contains(": gleicher Absender, alle schon in Z1 Rechnungen."),
            "{text}"
        );
    }

    #[test]
    fn the_derivation_does_not_claim_that_all_lie_there_when_some_do_not() {
        let text = derivation(&form_asking_for_a_sender(1), Language::German).unwrap();

        assert!(text.contains(": gleicher Absender."), "{text}");
        assert!(!text.contains("alle schon"), "{text}");
        assert_eq!(derivation(&RuleForm::new(), Language::German), None);
    }
}
