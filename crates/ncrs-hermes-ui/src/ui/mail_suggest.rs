//! The dialog "Regeln vorschlagen" for mail: the senders whose mail was filed
//! before, as rules the user takes, changes or turns down. Pure view over
//! [`Suggest`].

use iced::widget::{container, Column, Row};
use iced::{alignment, Element, Length, Size};
use ncrs_config::palette::Palette;
use ncrs_filing::sorting::{
    MailDecided, MailExample, MailMisfit, MailSuggestion, MailSuggestions, MisfitReason,
};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{KindCatalog, TargetId};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints, PageHint};
use ncrs_ui_kit::hermes_kit::{self as page_kit, GAP_M, GAP_S, GAP_XS};
use ncrs_ui_kit::kit::{self, Check, Tone};

use crate::message::{Message, SuggestMessage};
use crate::rules_page::conditions_short;
use crate::suggest::{Evidence, MailTab, Suggest, SuggestPhase};
use crate::ui::suggest::{failure_line, model_note};

const PAGE_HINTS: &[PageHint] = &[
    PageHint {
        key: "\u{2191}\u{2193}",
        verb: Msg::MailSuggestHintRow,
    },
    PageHint {
        key: "Space",
        verb: Msg::MailSuggestHintTick,
    },
    PageHint {
        key: kit::ENTER_KEY,
        verb: Msg::MailSuggestHintTake,
    },
];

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
    match (&state.phase, state.mail()) {
        (SuggestPhase::Running, _) => {
            body = body.push(page_kit::hint(
                lang.text(Msg::SortingSuggestWorking),
                palette,
            ));
        }
        (SuggestPhase::Failed(error), _) => body = body.push(failure_line(error, lang, palette)),
        (SuggestPhase::Done, Some(found)) => {
            body = body.push(page_kit::hint(learned_line(found, lang), palette));
            body = body.push(tabs(state, found, lang, palette));
            if let Some(note) = model_note(&found.model, lang, palette) {
                body = body.push(note);
            }
            body = match state.mail_tab {
                MailTab::New => new_list(body, state, found, target_name, lang, palette),
                MailTab::Taken => taken_list(body, &found.taken, lang, palette),
                MailTab::Dismissed => dismissed_list(body, state, &found.dismissed, lang, palette),
            };
            if state.mail_tab == MailTab::New && !found.fresh.is_empty() {
                body = body.push(page_kit::hint(lang.text(Msg::MailSuggestWithOk), palette));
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
    Frame::new(
        lang.text(Msg::SortingSuggestRulesTitle),
        body,
        DialogSize::Wide,
        window,
        lang,
        palette,
    )
    .buttons(buttons)
    .on_close(send(SuggestMessage::Close))
    .hints(KeyHints {
        enter: true,
        tab: false,
    })
    .page_hints(PAGE_HINTS)
    .into_element()
}

fn day(date: chrono::NaiveDate) -> String {
    date.format("%d.%m.%Y").to_string()
}

/// "Alle Posteingänge · 3 Konten · gelernt seit 02.03.2026 aus 1204 Mails".
fn learned_line(found: &MailSuggestions, lang: Language) -> String {
    fill_template(
        lang.text(Msg::MailSuggestLine),
        &[
            ("{accounts}", &found.accounts.to_string()),
            ("{date}", &found.learned_since.map(day).unwrap_or_default()),
            ("{mails}", &found.mails_read.to_string()),
        ],
    )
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
    state: &Suggest,
    found: &MailSuggestions,
    target_name: TargetNames<'_>,
    lang: Language,
    palette: &Palette,
) -> Column<'a, Message> {
    if found.fresh.is_empty() {
        return body.push(page_kit::hint(lang.text(Msg::MailSuggestNone), palette));
    }
    body = body.push(kit::paragraph(
        fill_template(
            lang.text(Msg::MailSuggestIntro),
            &[
                ("{rules}", &found.rules_existing.to_string()),
                ("{senders}", &found.fresh.len().to_string()),
            ],
        ),
        palette,
    ));
    let kinds = KindCatalog::default();
    let mut list = Column::new().spacing(GAP_S);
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
    let mut split = Row::new()
        .push(container(list).width(Length::FillPortion(LIST_PORTION)))
        .spacing(GAP_M);
    if let Some(item) = found.fresh.get(state.cursor) {
        split = split.push(
            container(why(item, target_name, lang, palette))
                .width(Length::FillPortion(PANE_PORTION)),
        );
    }
    body.push(split)
}

/// The list takes the left part of the dialog, the reasoning of the row under
/// the cursor the right one.
const LIST_PORTION: u16 = 3;
const PANE_PORTION: u16 = 2;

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
    let marker = if state.cursor == at { "▸ " } else { "" };
    let buttons = Row::new()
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
        .spacing(GAP_S);
    let head = Row::new()
        .push(
            container(kit::labelled_checkbox(
                if ticked { Check::On } else { Check::Off },
                Some(send(SuggestMessage::Toggle(at))),
                Some(&format!("{marker}{}", item.name)),
                palette,
            ))
            .width(Length::Fill),
        )
        .push(buttons)
        .spacing(GAP_M)
        .align_y(alignment::Vertical::Center);
    let evidence = lang.text(match Evidence::of(item.matching, item.total) {
        Evidence::Sure => Msg::MailSuggestEvidenceSure,
        Evidence::Check => Msg::MailSuggestEvidenceCheck,
        Evidence::TooUnsure => Msg::MailSuggestEvidenceTooUnsure,
    });
    let mut column = Column::new()
        .spacing(GAP_XS)
        .push(head)
        .push(kit::dim(
            format!("{} \u{b7} {evidence}", item.key.account),
            palette,
        ))
        .push(kit::dim(
            fill_template(
                lang.text(Msg::MailSuggestIf),
                &[("{conditions}", &conditions_short(&item.spec, lang, kinds))],
            ),
            palette,
        ));
    column = column.push(kit::dim(
        fill_template(
            lang.text(Msg::MailSuggestThen),
            &[
                ("{target}", &target_name(&item.target)),
                ("{pattern}", &item.spec.filing_pattern),
            ],
        ),
        palette,
    ));
    if let Some(folder) = &item.move_to_folder {
        column = column.push(kit::dim(
            fill_template(lang.text(Msg::MailSuggestThenMove), &[("{folder}", folder)]),
            palette,
        ));
    }
    container(column).width(Length::Fill).into()
}

fn mail_line(mail: &MailExample) -> String {
    [
        mail.sent_at.map(day).unwrap_or_default(),
        mail.subject.clone(),
        mail.folder.clone(),
    ]
    .join(" · ")
}

fn misfit_line(misfit: &MailMisfit, lang: Language) -> String {
    let reason = match misfit.reason {
        MisfitReason::NoAttachment => Msg::MailSuggestMisfitNoAttachment,
        MisfitReason::NotFiled => Msg::MailSuggestMisfitNotFiled,
    };
    format!("{} — {}", mail_line(&misfit.mail), lang.text(reason))
}

/// The reasoning of the rule under the cursor: how the mails lie, the ones
/// that do not fit and some that do.
fn why<'a>(
    item: &MailSuggestion,
    target_name: TargetNames<'_>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut column = Column::new().spacing(GAP_XS).push(kit::paragraph(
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
            column = column.push(kit::dim(misfit_line(misfit, lang), palette));
        }
    }
    column = column.push(page_kit::section(
        &fill_template(
            lang.text(Msg::MailSuggestExamplesHead),
            &[
                ("{shown}", &item.examples.len().to_string()),
                ("{total}", &item.matching.to_string()),
            ],
        ),
        palette,
    ));
    for example in &item.examples {
        column = column.push(kit::dim(mail_line(example), palette));
    }
    container(column).padding(GAP_S).into()
}

fn decided_line(decided: &MailDecided) -> String {
    [
        decided.name.clone(),
        decided.key.account.clone(),
        day(decided.decided_at.date_naive()),
    ]
    .join(" · ")
}

fn taken_list<'a>(
    mut body: Column<'a, Message>,
    taken: &[MailDecided],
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
        body = body.push(kit::one_line(decided_line(decided), palette));
    }
    body
}

fn dismissed_list<'a>(
    mut body: Column<'a, Message>,
    state: &Suggest,
    dismissed: &[MailDecided],
    lang: Language,
    palette: &Palette,
) -> Column<'a, Message> {
    if dismissed.is_empty() {
        return body.push(page_kit::hint(
            lang.text(Msg::MailSuggestNoneDismissed),
            palette,
        ));
    }
    for (at, decided) in dismissed.iter().enumerate() {
        let marker = if state.cursor == at { "▸ " } else { "" };
        body = body.push(
            Row::new()
                .push(
                    container(kit::paragraph(
                        format!("{marker}{}", decided_line(decided)),
                        palette,
                    ))
                    .width(Length::FillPortion(3)),
                )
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
                .spacing(GAP_M)
                .align_y(alignment::Vertical::Center),
        );
    }
    body
}
