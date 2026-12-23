//! The dialog "Regeln vorschlagen" for mail: the senders whose mail was filed
//! before, as rules the user takes, changes or turns down. Pure view over
//! [`Suggest`].

use iced::widget::{container, stack, Column, Row, Space};
use iced::{alignment, Color, Element, Length, Size};
use ncrs_config::palette::Palette;
use ncrs_filing::sorting::{
    MailExample, MailMisfit, MailSuggestion, MailSuggestions, MisfitReason,
};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{Combinator, ConditionKind, KindCatalog, MailSuggestionRecord, TargetId};
use ncrs_ui_kit::color_chip::color_chip;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints, PageHint};
use ncrs_ui_kit::hermes_kit::{self as page_kit, GAP_M, GAP_S, GAP_XS};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::page_text::{self, CutAt};
use ncrs_ui_kit::size_row::size_bar;
use ncrs_ui_kit::success_line::inked_line;
use ncrs_ui_kit::theme::font_size;
use ncrs_ui_kit::theme::hermes_state_color;

use crate::message::{Message, SuggestMessage};
use crate::rules_page::condition_sentence;
use crate::suggest::{is_too_unsure, DeleteAnswer, Evidence, MailTab, Suggest, SuggestPhase};
use crate::ui::suggest::{failure_line, model_note};

const ROW_HINT: PageHint = PageHint {
    key: "\u{2191}\u{2193}",
    verb: Msg::MailSuggestHintRow,
};

/// Only the list of new rules has checkboxes.
const NEW_TAB_HINTS: &[PageHint] = &[
    ROW_HINT,
    PageHint {
        key: "Leertaste",
        verb: Msg::MailSuggestHintTick,
    },
    PageHint {
        key: kit::ENTER_KEY,
        verb: Msg::MailSuggestHintTake,
    },
];
const OTHER_TAB_HINTS: &[PageHint] = &[ROW_HINT];

/// The list takes the left part of the dialog, the reasoning of the row under
/// the cursor the right one.
const LIST_PORTION: u16 = 5;
const PANE_PORTION: u16 = 4;
const LABEL_WIDTH: f32 = 44.0;
const DATE_WIDTH: f32 = 84.0;
/// Header, Wenn (which may wrap to a second line), Dann, Mail danach and Beleg, and their gaps.
const RULE_ROW_HEIGHT: f32 = 130.0;

fn send(message: SuggestMessage) -> Message {
    Message::Suggest(message)
}

/// "T1 Documents" for a target id.
pub type TargetNames<'a> = &'a dyn Fn(&TargetId) -> String;

pub fn dialog<'a>(
    state: &'a Suggest,
    target_name: TargetNames<'_>,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut body = Column::new().spacing(GAP_S);
    if let Some(detail) = &state.problem {
        body = body.push(page_kit::error_line(
            fill_template(
                lang.text(Msg::SortingSuggestFailed),
                &[("{detail}", detail)],
            ),
            palette,
        ));
    }
    let mut buttons = Vec::new();
    let mut frame_subtitle = None;
    match (&state.phase, state.mail()) {
        (SuggestPhase::Running, _) => {
            body = body.push(page_kit::hint(
                lang.text(Msg::SortingSuggestWorking),
                palette,
            ));
        }
        (SuggestPhase::Failed(error), _) => body = body.push(failure_line(error, lang, palette)),
        (SuggestPhase::Done, Some(found)) => {
            frame_subtitle = Some(learned_line(found, lang));
            body = body.push(tabs_with_intro(state, found, lang, palette));
            if let Some(note) = model_note(&found.model, lang, palette) {
                body = body.push(note);
            }
            body = match state.mail_tab {
                MailTab::New => new_list(body, state, found, target_name, lang, palette),
                MailTab::Taken => taken_list(body, state, &found.taken, lang, palette),
                MailTab::Dismissed => dismissed_list(body, state, &found.dismissed, lang, palette),
            };
            if state.mail_tab == MailTab::New && !found.fresh.is_empty() {
                body = body.push(page_kit::hint(lang.text(Msg::MailSuggestWithOk), palette));
                buttons.push(kit::button(
                    lang.text(Msg::SortingSchemeAgain),
                    (!state.saving).then(|| send(SuggestMessage::Again)),
                    Tone::Secondary,
                    palette,
                ));
                let count = state.ticked_count();
                buttons.push(kit::enter_button(
                    &fill_template(
                        lang.text(Msg::SortingTakeRules),
                        &[("{count}", &count.to_string())],
                    ),
                    (count > 0 && !state.saving).then(|| send(SuggestMessage::Adopt)),
                    Tone::Primary,
                    palette,
                ));
            }
        }
        (SuggestPhase::Done, None) => {}
    }
    let mut frame = Frame::new(
        lang.text(Msg::SortingSuggestRulesTitle),
        body,
        DialogSize::Board,
        window,
        lang,
        palette,
    );
    if let Some(subtitle) = frame_subtitle {
        frame = frame.subtitle(subtitle);
    }
    let main = frame
        .buttons(buttons)
        .on_close(send(SuggestMessage::Close))
        .hints(KeyHints {
            enter: true,
            tab: false,
        })
        .page_hints(if state.mail_tab == MailTab::New {
            NEW_TAB_HINTS
        } else {
            OTHER_TAB_HINTS
        })
        .into_element();
    if state.confirming_delete {
        let question =
            container(delete_question(state, window, lang, palette)).center(Length::Fill);
        return stack![main, question].into();
    }
    main
}

fn day(date: chrono::NaiveDate) -> String {
    date.format("%d.%m.%Y").to_string()
}

fn short_day(date: chrono::NaiveDate) -> String {
    date.format("%d.%m.").to_string()
}

/// "Alle Posteingänge · 3 Konten · gelernt seit 02.03.2026 aus 1204 Mails".
fn learned_line(found: &MailSuggestions, lang: Language) -> String {
    fill_template(
        lang.text(Msg::MailSuggestLine),
        &[
            ("{accounts}", &found.accounts.to_string()),
            ("{date}", &found.learned_since.map(day).unwrap_or_default()),
            (
                "{mails}",
                &ncrs_ui_kit::format::grouped(found.mails_read as u64, lang),
            ),
        ],
    )
}

/// The tabs and, at the same height, the sentence that says what the list is.
fn tabs_with_intro<'a>(
    state: &Suggest,
    found: &MailSuggestions,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut line = Row::new()
        .push(tabs(state, found, lang, palette))
        .spacing(GAP_M)
        .align_y(alignment::Vertical::Center);
    if state.mail_tab == MailTab::New && !found.fresh.is_empty() {
        line = line.push(kit::paragraph(
            fill_template(
                lang.text(Msg::MailSuggestIntro),
                &[
                    ("{rules}", &found.rules_existing.to_string()),
                    ("{senders}", &found.fresh.len().to_string()),
                ],
            ),
            palette,
        ));
    }
    line.into()
}

fn tabs<'a>(
    state: &Suggest,
    found: &MailSuggestions,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let tab = |which: MailTab, msg: Msg, count: usize| {
        kit::button(
            &fill_template(lang.text(msg), &[("{count}", &count.to_string())]),
            Some(send(SuggestMessage::ShowTab(which))),
            if state.mail_tab == which {
                Tone::Primary
            } else {
                Tone::Secondary
            },
            palette,
        )
    };
    Row::new()
        .push(tab(MailTab::New, Msg::MailSuggestTabNew, found.fresh.len()))
        .push(tab(
            MailTab::Taken,
            Msg::MailSuggestTabTaken,
            found.taken.len(),
        ))
        .push(tab(
            MailTab::Dismissed,
            Msg::MailSuggestTabDismissed,
            found.dismissed.len(),
        ))
        .spacing(GAP_XS)
        .into()
}

fn new_list<'a>(
    mut body: Column<'a, Message>,
    state: &'a Suggest,
    found: &MailSuggestions,
    target_name: TargetNames<'_>,
    lang: Language,
    palette: &Palette,
) -> Column<'a, Message> {
    if found.fresh.is_empty() {
        return body.push(page_kit::hint(lang.text(Msg::MailSuggestNone), palette));
    }
    body = body.push(page_kit::hint(
        lang.text(Msg::MailSuggestEvidenceLegend),
        palette,
    ));
    let kinds = KindCatalog::default();
    let mut list = Column::new().spacing(GAP_XS);
    for (at, item) in found.fresh.iter().enumerate() {
        list = list.push(rule_row(
            state,
            at,
            item,
            target_name,
            &kinds,
            lang,
            palette,
        ));
    }
    let mut pane = Column::new().spacing(GAP_S);
    if let Some(item) = found.fresh.get(state.cursor) {
        pane = pane.push(why(item, target_name, lang, palette));
    }
    body = body.push(
        Row::new()
            .push(container(list).width(Length::FillPortion(LIST_PORTION)))
            .push(container(pane).width(Length::FillPortion(PANE_PORTION)))
            .spacing(GAP_M),
    );
    body
}

fn evidence_look(level: Evidence, palette: &Palette) -> (Msg, Color) {
    match level {
        Evidence::Sure => (
            Msg::MailSuggestEvidenceSure,
            hermes_state_color(palette, HermesFileState::Filed),
        ),
        Evidence::Check => (
            Msg::MailSuggestEvidenceCheck,
            ncrs_ui_kit::theme::git::orange(),
        ),
        Evidence::TooUnsure => (
            Msg::MailSuggestEvidenceTooUnsure,
            hermes_state_color(palette, HermesFileState::Error),
        ),
    }
}

/// A line of a rule row that shows "…" where it does not fit the width of the list.
fn cut_line<'a>(content: String, palette: &Palette) -> Element<'a, Message> {
    page_text::ellipsis_line(
        content,
        font_size::BODY,
        ncrs_ui_kit::APP_FONT,
        palette.text,
        CutAt::End,
    )
}

fn labelled<'a>(
    label: &str,
    content: Element<'a, Message>,
    palette: &Palette,
) -> Element<'a, Message> {
    Row::new()
        .push(container(kit::dim_line(label.to_owned(), palette)).width(LABEL_WIDTH))
        .push(content)
        .spacing(GAP_S)
        .into()
}

/// The condition in words; the account is the chip of the row, not part of it.
fn condition_words(item: &MailSuggestion, lang: Language, kinds: &KindCatalog) -> String {
    let mut spec = item.spec.clone();
    spec.conditions
        .list
        .retain(|condition| condition.kind != ConditionKind::Account);
    match spec.conditions.list.as_slice() {
        [only] if only.kind == ConditionKind::MailFrom && !only.negated => fill_template(
            lang.text(Msg::MailSuggestIfSender),
            &[("{address}", &only.value)],
        ),
        _ => {
            let joiner = lang.text(match spec.conditions.combinator {
                Combinator::AllOf => Msg::RulesJoinerAll,
                Combinator::AnyOf => Msg::RulesJoinerAny,
            });
            let sentences: Vec<String> = spec
                .conditions
                .list
                .iter()
                .map(|condition| condition_sentence(condition, lang, kinds))
                .collect();
            sentences.join(&format!(" {joiner} "))
        }
    }
}

fn rule_row<'a>(
    state: &Suggest,
    at: usize,
    item: &MailSuggestion,
    target_name: TargetNames<'_>,
    kinds: &KindCatalog,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let ticked = state.ticks.get(at).copied().unwrap_or(false);
    let account = state.account_name(&item.key.account);
    let (evidence, ink) = evidence_look(Evidence::of(item.matching, item.total), palette);
    let mut state_chips = Row::new().spacing(GAP_S);
    if item.deletes_mail() {
        state_chips = state_chips.push(color_chip(
            lang.text(Msg::MailSuggestDeletes),
            palette.error,
            None,
        ));
    }
    state_chips = state_chips.push(color_chip(lang.text(evidence), ink, None));
    let name: Element<'a, Message> = if is_too_unsure(item) {
        Row::new()
            .push(kit::checkbox_unavailable(palette))
            .push(kit::one_line(item.name.clone(), palette))
            .spacing(GAP_S)
            .align_y(alignment::Vertical::Center)
            .into()
    } else {
        kit::labelled_checkbox(
            if ticked { Check::On } else { Check::Off },
            Some(send(SuggestMessage::Toggle(at))),
            Some(&item.name),
            palette,
        )
    };
    let head = Row::new()
        .push(name)
        .push(color_chip(account, palette.dim_text, None))
        .push(Space::new().width(Length::Fill))
        .push(state_chips)
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center);

    let after = match &item.move_to_folder {
        Some(folder) => {
            let text = fill_template(
                lang.text(Msg::MailSuggestThenMoveTo),
                &[
                    ("{account}", account),
                    (
                        "{folder}",
                        &ncrs_ui_kit::format::folder_name_shown(folder, lang),
                    ),
                ],
            );
            if item.deletes_mail() {
                inked_line(text, palette.error)
            } else {
                cut_line(text, palette)
            }
        }
        None => kit::one_line(lang.text(Msg::MailSuggestThenStay).to_owned(), palette),
    };
    let percent = (item.matching * 100).checked_div(item.total).unwrap_or(0);
    let proof = Row::new()
        .push(inked_line(
            fill_template(
                lang.text(Msg::MailSuggestBeleg),
                &[
                    ("{matching}", &item.matching.to_string()),
                    ("{total}", &item.total.to_string()),
                    ("{percent}", &percent.to_string()),
                ],
            ),
            ink,
        ))
        .push(size_bar(percent as f32 / 100.0, ink))
        .push(Space::new().width(Length::Fill))
        .push(kit::button(
            lang.text(Msg::SortingChange),
            (!state.saving).then(|| send(SuggestMessage::Edit(at))),
            Tone::Secondary,
            palette,
        ))
        .push(kit::button(
            lang.text(Msg::SortingSuggestReject),
            (!state.saving).then(|| send(SuggestMessage::Reject(at))),
            Tone::Secondary,
            palette,
        ))
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center);

    let column = Column::new()
        .spacing(GAP_XS)
        .push(head)
        .push(labelled(
            lang.text(Msg::MailSuggestLabelIf),
            page_text::page_wrapped(
                condition_words(item, lang, kinds),
                font_size::BODY,
                palette.text,
            ),
            palette,
        ))
        .push(labelled(
            lang.text(Msg::MailSuggestLabelThen),
            page_text::page_wrapped(
                fill_template(
                    lang.text(Msg::MailSuggestThenAttach),
                    &[
                        ("{target}", &target_name(&item.target)),
                        (
                            "{pattern}",
                            &ncrs_intake::pattern_in_words(&item.spec.filing_pattern, lang),
                        ),
                    ],
                ),
                font_size::BODY,
                palette.text,
            ),
            palette,
        ))
        .push(labelled("", after, palette))
        .push(proof);
    kit::list_row_of_height(
        column.into(),
        send(SuggestMessage::Select(at)),
        state.cursor == at,
        true,
        RULE_ROW_HEIGHT,
        palette,
    )
}

/// Date and subject left, what is special about the mail dim at the right.
fn mail_row<'a>(mail: &MailExample, note: String, palette: &Palette) -> Element<'a, Message> {
    Row::new()
        .push(
            container(kit::dim_line(
                mail.sent_at.map(day).unwrap_or_default(),
                palette,
            ))
            .width(DATE_WIDTH),
        )
        .push(container(kit::paragraph(mail.subject.clone(), palette)).width(Length::Fill))
        .push(container(kit::dim_line(note, palette)).width(Length::Shrink))
        .spacing(GAP_S)
        .into()
}

fn misfit_row<'a>(misfit: &MailMisfit, lang: Language, palette: &Palette) -> Element<'a, Message> {
    let reason = match misfit.reason {
        MisfitReason::NoAttachment => Msg::MailSuggestMisfitNoAttachment,
        MisfitReason::NotFiled => Msg::MailSuggestMisfitNotFiled,
    };
    mail_row(
        &misfit.mail,
        format!("{}, {}", misfit.mail.folder, lang.text(reason)),
        palette,
    )
}

/// A heading in capitals with a dim note at its right end.
fn heading_with_note<'a>(title: &str, note: String, palette: &Palette) -> Element<'a, Message> {
    Row::new()
        .push(container(page_kit::section(title, palette)).width(Length::Fill))
        .push(kit::dim_line(note, palette))
        .align_y(alignment::Vertical::Bottom)
        .into()
}

/// The reasoning of the rule under the cursor: how the mails lie, the ones
/// that do not fit and some that do.
fn why<'a>(
    item: &MailSuggestion,
    target_name: TargetNames<'_>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let (_, ink) = evidence_look(Evidence::of(item.matching, item.total), palette);
    let mut column = Column::new()
        .spacing(GAP_XS)
        .push(heading_with_note(
            lang.text(Msg::MailSuggestReasonHead),
            item.sender_name.clone(),
            palette,
        ))
        .push(inked_line(
            fill_template(
                lang.text(Msg::MailSuggestWhyLead),
                &[
                    ("{matching}", &item.matching.to_string()),
                    ("{total}", &item.total.to_string()),
                ],
            ),
            ink,
        ))
        .push(kit::paragraph(
            fill_template(
                lang.text(Msg::MailSuggestWhy),
                &[
                    ("{matching}", &item.matching.to_string()),
                    ("{total}", &item.total.to_string()),
                    ("{sender}", &item.sender_name),
                    ("{target}", &target_name(&item.target)),
                    ("{folders}", &item.filed_in.join(", ")),
                ],
            ),
            palette,
        ));
    if !item.misfits.is_empty() {
        column = column.push(page_kit::section(
            &fill_template(
                lang.text(Msg::MailSuggestMisfitHead),
                &[(
                    "{count}",
                    &(item.total.saturating_sub(item.matching)).to_string(),
                )],
            ),
            palette,
        ));
        for misfit in &item.misfits {
            column = column.push(misfit_row(misfit, lang, palette));
        }
    }
    column = column.push(heading_with_note(
        lang.text(Msg::MailSuggestExamplesHead),
        fill_template(
            lang.text(Msg::MailSuggestExamplesCount),
            &[
                ("{shown}", &item.examples.len().to_string()),
                ("{total}", &item.matching.to_string()),
            ],
        ),
        palette,
    ));
    for example in &item.examples {
        column = column.push(mail_row(example, format!("→ {}", example.folder), palette));
    }
    column.into()
}

/// One taken rule: name, account chip and the day it was taken.
fn taken_entry<'a>(
    state: &Suggest,
    decided: &MailSuggestionRecord,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    Row::new()
        .push(kit::one_line(decided.name.clone(), palette))
        .push(color_chip(
            state.account_name(&decided.key.account),
            palette.dim_text,
            None,
        ))
        .push(Space::new().width(Length::Fill))
        .push(kit::dim_line(
            fill_template(
                lang.text(Msg::MailSuggestTakenOn),
                &[("{date}", &short_day(decided.decided_at.date_naive()))],
            ),
            palette,
        ))
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn taken_list<'a>(
    mut body: Column<'a, Message>,
    state: &Suggest,
    taken: &[MailSuggestionRecord],
    lang: Language,
    palette: &Palette,
) -> Column<'a, Message> {
    if taken.is_empty() {
        return body.push(page_kit::hint(
            lang.text(Msg::MailSuggestNoneTaken),
            palette,
        ));
    }
    for decided in taken {
        body = body.push(taken_entry(state, decided, lang, palette));
    }
    body
}

/// One turned down sender: name, account chip and the day, then the two ways back.
fn dismissed_entry<'a>(
    state: &Suggest,
    at: usize,
    decided: &MailSuggestionRecord,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let head = Row::new()
        .push(kit::one_line(decided.name.clone(), palette))
        .push(color_chip(
            state.account_name(&decided.key.account),
            palette.dim_text,
            None,
        ))
        .push(Space::new().width(Length::Fill))
        .push(kit::dim_line(
            fill_template(
                lang.text(Msg::MailSuggestDismissedOn),
                &[("{date}", &short_day(decided.decided_at.date_naive()))],
            ),
            palette,
        ))
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center);
    let ways = Row::new()
        .push(kit::button(
            lang.text(Msg::MailSuggestRestore),
            Some(send(SuggestMessage::Restore(at))),
            Tone::Secondary,
            palette,
        ))
        .push(kit::button(
            lang.text(Msg::MailSuggestNever),
            Some(send(SuggestMessage::Never(at))),
            Tone::Secondary,
            palette,
        ))
        .spacing(GAP_S);
    Column::new().spacing(GAP_XS).push(head).push(ways).into()
}

/// The turned down senders under the reasoning: they come back only when the user wants.
fn dismissed_list<'a>(
    mut body: Column<'a, Message>,
    state: &Suggest,
    dismissed: &[MailSuggestionRecord],
    lang: Language,
    palette: &Palette,
) -> Column<'a, Message> {
    if dismissed.is_empty() {
        return body.push(page_kit::hint(
            lang.text(Msg::MailSuggestNoneDismissed),
            palette,
        ));
    }
    body = body.push(
        container(
            Column::new()
                .spacing(GAP_XS)
                .push(page_kit::hint(
                    lang.text(Msg::MailSuggestAgainNote),
                    palette,
                ))
                .push(page_kit::hint(
                    lang.text(Msg::MailSuggestNeverNote),
                    palette,
                )),
        )
        .padding(iced::Padding {
            bottom: GAP_XS,
            ..iced::Padding::ZERO
        }),
    );
    for (at, decided) in dismissed.iter().enumerate() {
        body = body.push(kit::list_row_of_height(
            dismissed_entry(state, at, decided, lang, palette),
            send(SuggestMessage::Select(at)),
            state.cursor == at,
            true,
            DISMISSED_ROW_HEIGHT,
            palette,
        ));
    }
    body
}

const DISMISSED_ROW_HEIGHT: f32 = 62.0;

/// The question before rules that delete mail are taken; it lies over the dialog.
fn delete_question<'a>(
    state: &Suggest,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let deleting = state.deleting_ticked();
    let others = state.ticked_count().saturating_sub(deleting.len());
    let first = deleting.first();
    let name = first.map(|rule| rule.name.clone()).unwrap_or_default();
    let body = Column::new()
        .spacing(GAP_S)
        .push(kit::paragraph(
            lang.text(Msg::MailSuggestConfirmHead).to_owned(),
            palette,
        ))
        .push(kit::dim(
            first
                .map(|rule| {
                    fill_template(
                        lang.text(Msg::MailSuggestConfirmBody),
                        &[
                            ("{sender}", &rule.key.sender),
                            ("{account}", state.account_name(&rule.key.account)),
                            (
                                "{folder}",
                                rule.move_to_folder.as_deref().unwrap_or_default(),
                            ),
                        ],
                    )
                })
                .unwrap_or_default(),
            palette,
        ));
    let buttons = vec![
        kit::key_button(
            lang.text(Msg::DialogCancel),
            "Esc",
            Some(send(SuggestMessage::DeleteAnswer(DeleteAnswer::Cancel))),
            Tone::Secondary,
            palette,
        ),
        kit::button(
            &fill_template(
                lang.text(Msg::MailSuggestConfirmOthers),
                &[("{count}", &others.to_string())],
            ),
            (others > 0).then(|| send(SuggestMessage::DeleteAnswer(DeleteAnswer::OthersOnly))),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            lang.text(Msg::MailSuggestConfirmAll),
            Some(send(SuggestMessage::DeleteAnswer(DeleteAnswer::All))),
            Tone::Primary,
            palette,
        ),
    ];
    Frame::new(
        fill_template(
            lang.text(Msg::MailSuggestConfirmTitle),
            &[("{name}", &name)],
        ),
        body,
        DialogSize::Wide,
        window,
        lang,
        palette,
    )
    .buttons(buttons)
    .on_close(send(SuggestMessage::DeleteAnswer(DeleteAnswer::Cancel)))
    .footer_note(String::new())
    .into_element()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ncrs_index::{Condition, MailSuggestionKey, RuleConditions, RuleSpec};

    use super::*;

    fn suggestion(conditions: RuleConditions) -> MailSuggestion {
        MailSuggestion {
            key: MailSuggestionKey {
                account: "privat".to_owned(),
                sender: "praxis@albers.example".to_owned(),
            },
            sender_name: "Praxis".to_owned(),
            name: "Praxis".to_owned(),
            target: TargetId::new("gesundheit").unwrap(),
            spec: RuleSpec {
                name: None,
                conditions,
                extract_number: None,
                extract_date: None,
                extract_amount: None,
                kind: None,
                tags: BTreeSet::new(),
                filing_pattern: String::new(),
                confirmed: false,
                enabled: true,
            },
            move_to_folder: None,
            example: None,
            filed_in: Vec::new(),
            matching: 5,
            total: 8,
            examples: Vec::new(),
            misfits: Vec::new(),
        }
    }

    #[test]
    fn the_sender_reads_as_contains_like_in_the_rule_dialog() {
        let item = suggestion(RuleConditions::all_of(vec![
            Condition::new(ConditionKind::MailFrom, "praxis@albers.example"),
            Condition::new(ConditionKind::Account, "privat"),
        ]));

        assert_eq!(
            condition_words(&item, Language::German, &KindCatalog::default()),
            "der Absender der Mail „praxis@albers.example“ enthält"
        );
    }

    #[test]
    fn several_conditions_read_as_sentences_joined_by_and() {
        let item = suggestion(RuleConditions::all_of(vec![
            Condition::new(ConditionKind::MailFrom, "bestellung@amazon.example"),
            Condition::new(ConditionKind::Account, "gmail"),
            Condition::new(ConditionKind::Substring, "Rechnung"),
        ]));

        let words = condition_words(&item, Language::German, &KindCatalog::default());

        assert!(
            words.starts_with("der Absender der Mail „bestellung@amazon.example“ enthält und "),
            "{words}"
        );
        assert!(words.contains("„Rechnung“"), "{words}");
    }
}
