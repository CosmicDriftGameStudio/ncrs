//! The left half for a mailbox: the mails that wait for the OK, then the ones that wait for
//! the user.

use std::time::SystemTime;

use iced::widget::{column, container, row, text};
use iced::Element;
use ncrs_core::Selection;
use ncrs_filing::sorting::{MailPlanRow, RowState};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::alert_bar::alert_bar;
use ncrs_ui_kit::choice_block::{choice_block, ChoiceOption};
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::folded_row::folded_row;
use ncrs_ui_kit::format::{clock_minutes, mail_day};
use ncrs_ui_kit::hermes_kit::{chip, ChipKind};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::info_card::{card_text, explain_link, info_card_closable, CardClose};
use ncrs_ui_kit::kit::{button, dim_line, text_link, tooltip, Tone};
use ncrs_ui_kit::mail_kit::{
    plan_candidate_chars, plan_group_head, plan_mail_row, plan_what_cut, MailMarks, PlanAction,
    PlanCandidate, PlanMailRow,
};
use ncrs_ui_kit::plan_rows::{marked_row, pane_scroll, plan_side_line};
use ncrs_ui_kit::theme::{font_size, spacing};

use super::message::MailMessage;
use super::result_rows::{filed_line, not_filed_line};
use super::row_words::{row_words, RowWords};
use super::state::{Kind, Link, MailSession};
use super::texts::automatic_line;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::scroll::{LEFT_ROW_ID, LEFT_SCROLL_ID};
use crate::state::State;
use crate::texts::{count, say};

const PICK_TARGET_KEY: &str = "F6";

/// The room left of the choice under a mail: it starts where the text of the mail does.
const BLOCK_INDENT: f32 = 44.0;

/// How many rows of the plan show before the rest folds away.
const PLAN_SHOWN: usize = 5;

fn link_label(session: &MailSession, row: &MailPlanRow, link: &Link, ctx: ViewCtx<'_>) -> String {
    match link {
        Link::Only(target) => {
            let place = match session.move_folder_of(row, target) {
                Some(folder) => format!(
                    "{} \u{203a} {}",
                    session.account_label(&row.facts.account),
                    ncrs_ui_kit::format::folder_name_shown(&folder, ctx.lang)
                ),
                None => session.target_number(target, ctx.lang),
            };
            say(ctx.lang, Msg::FilingViewMailOnly, &[("place", &place)])
        }
        Link::PickTarget => ctx.lang.text(Msg::FilingViewMailPickTargetShort).to_owned(),
        Link::MakeRule => ctx.lang.text(Msg::FilingViewMailMakeRule).to_owned(),
        Link::Leave => ctx.lang.text(Msg::FilingViewButtonLeave).to_owned(),
        Link::Suffix => say(
            ctx.lang,
            Msg::FilingViewMailTakenSuffix,
            &[("name", &session.free_name(row).unwrap_or_default())],
        ),
        Link::Replace => ctx.lang.text(Msg::FilingViewMailTakenReplace).to_owned(),
    }
}

/// The targets a mail with several fits, as chips with where the file and the mail would go.
fn candidate_texts(
    session: &MailSession,
    row: &MailPlanRow,
    ctx: ViewCtx<'_>,
) -> Vec<(usize, String, String, String)> {
    let Some(places) = row
        .attachments
        .iter()
        .find_map(|attachment| match &attachment.state {
            RowState::Several(places) => Some(places),
            _ => None,
        })
    else {
        return Vec::new();
    };
    places
        .iter()
        .map(|place| {
            let index = session
                .source_targets()
                .find(|(_, target)| target.id == place.target)
                .map_or(0, |(index, _)| index);
            let name = session
                .targets
                .iter()
                .find(|target| target.id == place.target)
                .map_or("", |target| target.name.as_str());
            let chip = format!("{} {name}", session.target_number(&place.target, ctx.lang));
            let rule = say(
                ctx.lang,
                Msg::FilingViewMailCandidate,
                &[
                    ("rule", session.rule_name(place.rule)),
                    ("path", &place.relative.display().to_string()),
                ],
            );
            let note = session
                .move_folder_of(row, &place.target)
                .map(|folder| {
                    say(
                        ctx.lang,
                        Msg::FilingViewMailMailTo,
                        &[(
                            "place",
                            &format!(
                                "{} \u{203a} {}",
                                session.account_label(&row.facts.account),
                                ncrs_ui_kit::format::folder_name_shown(&folder, ctx.lang)
                            ),
                        )],
                    )
                })
                .unwrap_or_default();
            (
                index,
                chip,
                rule,
                if note.is_empty() {
                    note
                } else {
                    format!("\u{b7} {note}")
                },
            )
        })
        .collect()
}

/// What one row of the list shows, apart from the mail itself.
pub(in crate::mail) struct PlanLine<'a> {
    pub row: &'a MailPlanRow,
    pub words: RowWords,
    pub date: String,
    pub status: HermesFileState,
    pub left_alone: bool,
    pub candidates: Vec<PlanCandidate>,
    pub actions: Vec<PlanAction<Message>>,
}

/// One mail of the list as the kit's plan row; the one at the bar carries the scroll id. While a
/// question has the keys, the bar shows as a frame only.
pub(in crate::mail) fn plan_line<'a>(
    session: &MailSession,
    line: PlanLine<'_>,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let PlanLine {
        row,
        words,
        date,
        status,
        left_alone,
        candidates,
        actions,
    } = line;
    let chosen = session.selected == Some(row.mail);
    let mail = row.mail;
    let shown = plan_mail_row(
        PlanMailRow {
            marks: MailMarks {
                unread: row.unread,
                answered: row.answered,
                attachments: u32::try_from(row.attachments.len()).unwrap_or(u32::MAX),
            },
            account: session.account_label(&row.facts.account).to_owned(),
            sender: row.facts.from.clone(),
            subject: row.facts.subject.clone(),
            what: words.what,
            what_ink: words.what_ink,
            ok: words.ok,
            ok_tip: ctx.lang.text(Msg::FilingViewMailStageTip).to_owned(),
            date,
            status,
            recognised: words.recognised,
            name_extra: words.name_extra,
            extra: words.extra,
            candidates,
            actions,
            left_alone,
            mark: Selection {
                tagged: session.tagged.contains(&row.mail),
                cursor: chosen,
            },
        },
        session.questions.is_empty(),
        ctx.palette,
        move |click| match click {
            RowClick::Tag => Message::Mail(MailMessage::ToggleTag(mail)),
            RowClick::Cursor => Message::Mail(MailMessage::Select(mail)),
            RowClick::Open => Message::Mail(MailMessage::ShowSelected),
        },
    );
    if chosen {
        marked_row(shown, LEFT_ROW_ID)
    } else {
        shown
    }
}

fn mail_line<'a>(
    session: &'a MailSession,
    row: &'a MailPlanRow,
    ctx: ViewCtx<'_>,
    left_width: f32,
) -> Element<'a, Message> {
    let chosen = session.selected == Some(row.mail);
    let words = row_words(session, row, ctx.lang);
    let since = session.blocked_since(row);
    let date = match since {
        Some(at) => fill_template(
            ctx.lang.text(Msg::FormatStampAsOf),
            &[("{time}", &clock_minutes(Some(at)))],
        ),
        None => mail_day(row.sent_at.map(SystemTime::from), session.today, ctx.lang),
    };
    let kind = super::state::kind_of(row);
    let waits = session.waits(row);
    let left_alone =
        session.effective(row).is_none() || matches!(kind, Kind::Taken | Kind::Present);
    let mail = row.mail;
    let links = session.links(row);
    let asks_here = chosen && session.selected_asks_taken() && since.is_none();
    let labels: Vec<String> = links
        .iter()
        .map(|link| link_label(session, row, link, ctx))
        .collect();
    let candidate_words = candidate_texts(session, row, ctx);
    let actions: Vec<PlanAction<Message>> = links
        .iter()
        .filter(|_| !asks_here)
        .zip(&labels)
        .enumerate()
        .map(|(at, (link, label))| PlanAction {
            label: label.clone(),
            key: (*link == Link::PickTarget).then_some(PICK_TARGET_KEY),
            on_press: Message::Mail(super::update::link_message(link.clone(), mail)),
            marked: chosen && session.marked_link == Some(at),
        })
        .collect();
    let candidates = candidate_words
        .iter()
        .map(|(index, chip, what, note)| {
            let budget = plan_candidate_chars(left_width, chip);
            let note_chars = note.chars().count();
            let what_cut = plan_what_cut(
                what,
                budget
                    .saturating_sub(note_chars + 1)
                    .max(budget.div_euclid(2)),
            );
            let note_room = budget.saturating_sub(what_cut.chars().count() + 1);
            PlanCandidate {
                chip_index: *index,
                chip: chip.clone(),
                text: what_cut,
                mail_note: ncrs_ui_kit::format::ellipsize_end(note, note_room),
            }
        })
        .collect();
    let line = plan_line(
        session,
        PlanLine {
            row,
            words,
            date,
            status: if waits {
                HermesFileState::Inquiry
            } else {
                HermesFileState::Planned
            },
            left_alone,
            candidates,
            actions,
        },
        ctx,
    );
    if asks_here {
        column![line, taken_choice(session, row, &links, ctx)].into()
    } else {
        line
    }
}

/// The choice under the mail at the bar whose file name is taken: digits choose, for this mail only.
fn taken_choice<'a>(
    session: &MailSession,
    row: &MailPlanRow,
    links: &[Link],
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let options = links
        .iter()
        .enumerate()
        .map(|(at, link)| ChoiceOption {
            key: ["1", "2", "3"].get(at).copied().unwrap_or(""),
            label: link_label(session, row, link, ctx),
            detail: match link {
                Link::Suffix => ctx.lang.text(Msg::FilingViewMailTakenSuffixDetail),
                Link::Replace => ctx.lang.text(Msg::FilingViewMailTakenReplaceDetail),
                _ => ctx.lang.text(Msg::MailViewPlanChoiceLeave),
            }
            .to_owned(),
            danger: *link == Link::Replace,
            marked: session.marked_link == Some(at),
            on_press: Message::Mail(super::update::link_message(link.clone(), row.mail)),
        })
        .collect();
    choice_block(
        ctx.lang.text(Msg::FilingViewMailTakenHeading),
        ctx.lang.text(Msg::MailViewPlanChoiceNote),
        options,
        BLOCK_INDENT,
        ctx.palette,
    )
}

fn header<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let accounts: Vec<&str> = session
        .accounts
        .iter()
        .filter(|(id, _)| session.rows.iter().any(|row| row.facts.account == *id))
        .map(|(_, name)| name.as_str())
        .collect();
    let place = if accounts.len() > 1 {
        say(
            ctx.lang,
            Msg::FilingViewMailSourceAll,
            &[("accounts", &accounts.join(" \u{b7} "))],
        )
    } else {
        format!(
            "{} \u{203a} {}",
            session.account_name(),
            session.source.folder
        )
    };
    let mut line = row![
        dim_line(
            format!("{} {place}", ctx.lang.text(Msg::SortingPlanSource)),
            ctx.palette
        ),
        tooltip(
            chip::<Message>(
                ctx.lang.text(Msg::FilingViewMailRulesWithOk),
                ChipKind::Automatic,
                None,
                ctx.palette
            ),
            ctx.lang.text(Msg::FilingViewMailStageTip),
            iced::widget::tooltip::Position::Bottom,
            ctx.palette,
        ),
    ]
    .spacing(spacing::M);
    if ctx.explanation_hidden {
        line = line.push(explain_link(
            ctx.lang.text(Msg::MailViewPlanExplainLink),
            Message::Mail(MailMessage::ToggleExplanation),
            ctx.palette,
        ));
    }
    plan_side_line(line.into())
}

fn automatic_row<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Option<Element<'a, Message>> {
    let line = automatic_line(session, ctx.lang)?;
    Some(plan_side_line(
        row![
            dim_line(line, ctx.palette),
            text_link(
                ctx.lang.text(Msg::FilingViewMailActivityLink).to_owned(),
                Message::Mail(MailMessage::OpenActivity),
                ctx.palette
            ),
        ]
        .spacing(spacing::XS)
        .into(),
    ))
}

/// The words behind "Waiting for you": what the mails wait for.
fn waiting_head(session: &MailSession, waits: &[&MailPlanRow], ctx: ViewCtx<'_>) -> String {
    let of_kind = |wanted: Kind| {
        waits
            .iter()
            .filter(|row| super::state::kind_of(row) == wanted)
            .count()
    };
    let mut parts = vec![count(ctx.lang, Msg::FilingViewMailWaiting, waits.len())];
    let taken = of_kind(Kind::Taken);
    if taken > 0 {
        parts.push(count(ctx.lang, Msg::FilingViewMailFigureCheck, taken));
    }
    let several = of_kind(Kind::Several);
    if several > 0 {
        parts.push(say(
            ctx.lang,
            Msg::FilingViewMailFigureIn,
            &[
                ("count", &several.to_string()),
                (
                    "targets",
                    &super::footer::targets_and(
                        ctx.lang,
                        &super::footer::several_targets(session, ctx.lang),
                    ),
                ),
            ],
        ));
    }
    let open = of_kind(Kind::Open);
    if open > 0 {
        parts.push(count(ctx.lang, Msg::SortingFigureNoRule, open));
    }
    parts.join(" \u{b7} ")
}

/// The rows of the plan group; behind the first few a row stands for the rest, unless the bar
/// is on one of them or the user unfolded it.
fn plan_rows<'a>(
    session: &'a MailSession,
    plan: Vec<&'a MailPlanRow>,
    ctx: ViewCtx<'_>,
    left_width: f32,
) -> Vec<Element<'a, Message>> {
    let bar_in_rest = plan
        .iter()
        .skip(PLAN_SHOWN)
        .any(|row| session.selected == Some(row.mail));
    let folded = plan.len() > PLAN_SHOWN && !session.plan_unfolded && !bar_in_rest;
    let shown = if folded { PLAN_SHOWN } else { plan.len() };
    let mut rows: Vec<Element<'a, Message>> = plan
        .iter()
        .take(shown)
        .map(|row| mail_line(session, row, ctx, left_width))
        .collect();
    if folded {
        rows.push(folded_row(
            &count(ctx.lang, Msg::FilingViewMailMoreInPlan, plan.len() - shown),
            "\u{2193}",
            ctx.lang.text(Msg::FilingViewMailMoreWord),
            Message::Mail(MailMessage::ToggleUnfolded),
            false,
            ctx.palette,
        ));
    }
    rows
}

fn explanation<'a>(ctx: ViewCtx<'_>) -> Element<'a, Message> {
    container(info_card_closable(
        "",
        CardClose {
            label: ctx.lang.text(Msg::MailViewPlanExplainHide).to_owned(),
            on_press: Message::Mail(MailMessage::ToggleExplanation),
        },
        vec![
            card_text(ctx.lang.text(Msg::MailViewPlanExplainIntro), ctx.palette),
            card_text(ctx.lang.text(Msg::MailViewPlanExplainOk), ctx.palette),
        ],
        ctx.palette,
    ))
    .padding([spacing::XS, spacing::M])
    .into()
}

pub fn left<'a>(state: &'a State, ctx: ViewCtx<'_>, left_width: f32) -> Element<'a, Message> {
    let Some(session) = state.mail.as_ref() else {
        return column![].into();
    };
    let (plan, waits) = session.listed();
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let not_filed = session.not_filed();
    if !not_filed.is_empty() {
        rows.push(plan_group_head(
            HermesFileState::Error,
            &count(ctx.lang, Msg::FilingViewMailNotFiledHead, not_filed.len()),
            ctx.palette,
        ));
        rows.extend(
            not_filed
                .iter()
                .map(|held| not_filed_line(session, held, ctx)),
        );
    }
    if !waits.is_empty() {
        rows.push(plan_group_head(
            HermesFileState::Inquiry,
            &waiting_head(session, &waits, ctx),
            ctx.palette,
        ));
        // After a run the waiting mails fold into their head: nothing was done with them.
        let folded = session.outcome.is_some() && !session.waits_unfolded;
        if folded {
            rows.push(folded_row(
                ctx.lang.text(Msg::FilingViewMailWaitsStay),
                "\u{21b5}",
                ctx.lang.text(Msg::FilingViewMailMoreWord),
                Message::Mail(MailMessage::ToggleWaits),
                false,
                ctx.palette,
            ));
        } else {
            rows.extend(
                waits
                    .into_iter()
                    .map(|row| mail_line(session, row, ctx, left_width)),
            );
        }
    }
    let done = session.filed_mails();
    if !done.is_empty() {
        rows.push(plan_group_head(
            HermesFileState::Filed,
            &count(ctx.lang, Msg::FilingViewMailDoneHead, done.len()),
            ctx.palette,
        ));
        let shown = if session.done_unfolded {
            done.len()
        } else {
            done.len().min(PLAN_SHOWN)
        };
        rows.extend(
            done.iter()
                .take(shown)
                .map(|filed| filed_line(session, filed, ctx)),
        );
        if shown < done.len() {
            rows.push(folded_row(
                &count(ctx.lang, Msg::FilingViewMailMoreDone, done.len() - shown),
                "\u{21b5}",
                ctx.lang.text(Msg::FilingViewMailMoreWord),
                Message::Mail(MailMessage::ToggleDone),
                false,
                ctx.palette,
            ));
        }
    }
    if !plan.is_empty() {
        rows.push(plan_group_head(
            HermesFileState::Planned,
            &say(
                ctx.lang,
                Msg::FilingViewMailInPlan,
                &[
                    ("count", &plan.len().to_string()),
                    (
                        "button",
                        &count(
                            ctx.lang,
                            Msg::FilingViewMailButtonMove,
                            session.entries().len(),
                        ),
                    ),
                ],
            ),
            ctx.palette,
        ));
        rows.extend(plan_rows(session, plan, ctx, left_width));
    }
    if rows.is_empty() && session.planned && !session.planning {
        rows.push(plan_side_line(dim_line(
            ctx.lang.text(Msg::FilingViewMailEmpty).to_owned(),
            ctx.palette,
        )));
    }
    rows.extend(automatic_row(session, ctx));
    let mut page = column![header(session, ctx)];
    if let Some(line) = result_line(session, ctx) {
        page = page.push(line);
    }
    for line in super::view::blocked_lines(session, ctx) {
        page = page.push(
            container(alert_bar(
                &line,
                ctx.lang.text(Msg::FilingViewMailOpenAccounts),
                Message::Mail(MailMessage::OpenAccounts),
                ctx.palette,
            ))
            .padding([spacing::XS, spacing::M]),
        );
    }
    if !ctx.explanation_hidden {
        page = page.push(explanation(ctx));
    }
    page.push(pane_scroll(LEFT_SCROLL_ID, rows)).into()
}

/// After a run: what it did, the button that takes the whole run back, and the way to Activity.
fn result_line<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Option<Element<'a, Message>> {
    let outcome = session.outcome.as_ref()?;
    let undo = (!session.is_busy()).then_some(Message::Mail(MailMessage::Undo));
    let mut line = row![
        text(count(ctx.lang, Msg::FilingViewMailFiled, outcome.filed))
            .size(font_size::BODY)
            .color(ctx.palette.success)
    ];
    if session.last_run.is_some() {
        line = line.push(button(
            ctx.lang.text(Msg::FilingViewMailUndoRun),
            undo,
            Tone::Secondary,
            ctx.palette,
        ));
    }
    Some(plan_side_line(
        line.push(dim_line(
            ctx.lang.text(Msg::FilingViewMailAllIn).to_owned(),
            ctx.palette,
        ))
        .push(text_link(
            ctx.lang.text(Msg::FilingViewMailActivityLink).to_owned(),
            Message::Mail(MailMessage::OpenActivity),
            ctx.palette,
        ))
        .spacing(spacing::M)
        .align_y(iced::alignment::Vertical::Center)
        .into(),
    ))
}
