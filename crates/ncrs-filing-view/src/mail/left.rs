//! The left half for a mailbox: the mails that wait for the OK, then the ones that wait for
//! the user.

use std::time::SystemTime;

use iced::widget::{column, row};
use iced::Element;
use ncrs_core::Selection;
use ncrs_filing::sorting::{MailPlanRow, RowState};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::format::{clock_minutes, mail_day};
use ncrs_ui_kit::hermes_kit::{chip, ChipKind};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{dim_line, text_link, tooltip};
use ncrs_ui_kit::mail_kit::{
    plan_candidate_chars, plan_group_head, plan_mail_header, plan_mail_row, plan_what_chars,
    plan_what_cut, MailMarks, PlanAction, PlanCandidate, PlanMailRow,
};
use ncrs_ui_kit::plan_rows::{marked_row, pane_scroll, plan_side_line};
use ncrs_ui_kit::theme::spacing;

use super::message::MailMessage;
use super::row_words::row_words;
use super::state::{Kind, Link, MailSession};
use super::texts::automatic_line;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::scroll::{LEFT_ROW_ID, LEFT_SCROLL_ID};
use crate::state::State;
use crate::texts::say;

const PICK_TARGET_KEY: &str = "F6";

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
        Link::Leave => ctx.lang.text(Msg::FilingViewLinkLeave).to_owned(),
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

fn mail_line<'a>(
    session: &'a MailSession,
    row: &'a MailPlanRow,
    ctx: ViewCtx<'_>,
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
    let waits = matches!(kind, Kind::Several | Kind::Open) || since.is_some();
    let left_alone =
        session.effective(row).is_none() || matches!(kind, Kind::Taken | Kind::Present);
    let mail = row.mail;
    let links = session.links(row);
    let labels: Vec<String> = links
        .iter()
        .map(|link| link_label(session, row, link, ctx))
        .collect();
    let candidate_words = candidate_texts(session, row, ctx);
    let actions: Vec<PlanAction<Message>> = links
        .iter()
        .zip(&labels)
        .enumerate()
        .map(|(at, (link, label))| PlanAction {
            label: label.clone(),
            key: (*link == Link::PickTarget).then_some(PICK_TARGET_KEY),
            on_press: Message::Mail(super::update::link_message(link.clone(), mail)),
            marked: chosen && session.marked_link == Some(at),
        })
        .collect();
    let account = session.account_label(&row.facts.account);
    let shown = plan_mail_row(
        PlanMailRow {
            marks: MailMarks {
                unread: row.unread,
                answered: row.answered,
                attachments: u32::try_from(row.attachments.len()).unwrap_or(u32::MAX),
            },
            account: account.to_owned(),
            sender: row.facts.from.clone(),
            subject: row.facts.subject.clone(),
            what: plan_what_cut(
                &words.what,
                plan_what_chars((ctx.window.width - 1.0) / 2.0, !words.ok.is_empty()),
            ),
            what_ink: words.what_ink,
            ok: words.ok.clone(),
            ok_tip: ctx.lang.text(Msg::FilingViewMailStageTip).to_owned(),
            date,
            status: if waits {
                HermesFileState::Inquiry
            } else {
                HermesFileState::Planned
            },
            recognised: words.recognised.clone(),
            name_extra: words.name_extra.clone(),
            extra: words.extra.clone(),
            candidates: candidate_words
                .iter()
                .map(|(index, chip, what, note)| {
                    let budget = plan_candidate_chars((ctx.window.width - 1.0) * 0.5, chip);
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
                .collect(),
            actions,
            left_alone,
            mark: Selection {
                tagged: session.tagged.contains(&row.mail),
                cursor: chosen,
            },
        },
        true,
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
    let line = row![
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

pub fn left<'a>(state: &'a State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let Some(session) = state.mail.as_ref() else {
        return column![].into();
    };
    let (plan, waits) = session.listed();
    let mut rows: Vec<Element<'a, Message>> = plan
        .into_iter()
        .map(|row| mail_line(session, row, ctx))
        .collect();
    if !waits.is_empty() {
        rows.push(plan_group_head(
            HermesFileState::Inquiry,
            &say(
                ctx.lang,
                Msg::FilingViewMailWaiting,
                &[("count", &waits.len().to_string())],
            ),
            ctx.palette,
        ));
        rows.extend(waits.into_iter().map(|row| mail_line(session, row, ctx)));
    }
    if rows.is_empty() && session.planned && !session.planning {
        rows.push(plan_side_line(dim_line(
            ctx.lang.text(Msg::FilingViewMailEmpty).to_owned(),
            ctx.palette,
        )));
    }
    rows.extend(automatic_row(session, ctx));
    column![
        header(session, ctx),
        plan_mail_header(
            ctx.lang.text(Msg::ColumnName),
            ctx.lang.text(Msg::SortingPlanColumnWhat),
            ctx.palette,
        ),
        pane_scroll(LEFT_SCROLL_ID, rows),
    ]
    .into()
}
