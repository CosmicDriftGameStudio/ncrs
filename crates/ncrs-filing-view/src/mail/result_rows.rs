//! The rows a run leaves in the list: the mails it did not file, with their cause, and the ones
//! it filed.

use iced::Element;
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::mail_day;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::mail_kit::PlanAction;

use super::left::{plan_line, PlanLine};
use super::message::MailMessage;
use super::row_words::{filed_words, not_filed_words};
use super::state::{FiledMail, MailSession, NotFiled, Reread};
use crate::ctx::ViewCtx;
use crate::message::Message;

fn day_of(
    session: &MailSession,
    row: &ncrs_filing::sorting::MailPlanRow,
    ctx: ViewCtx<'_>,
) -> String {
    mail_day(
        row.sent_at.map(std::time::SystemTime::from),
        session.today,
        ctx.lang,
    )
}

/// A mail the run did not file: why, and the buttons to read it again or to let it be.
pub(in crate::mail) fn not_filed_line<'a>(
    session: &MailSession,
    held: &NotFiled,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let mail = held.row.mail;
    let actions = if held.reread == Reread::Reading {
        Vec::new()
    } else {
        vec![
            PlanAction {
                label: ctx.lang.text(Msg::FilingViewMailReread).to_owned(),
                key: None,
                on_press: Message::Mail(MailMessage::Reread(mail)),
                marked: false,
            },
            PlanAction {
                label: ctx.lang.text(Msg::FilingViewButtonLeave).to_owned(),
                key: None,
                on_press: Message::Mail(MailMessage::Leave(mail)),
                marked: false,
            },
        ]
    };
    plan_line(
        session,
        PlanLine {
            row: &held.row,
            words: not_filed_words(held, ctx.lang),
            date: day_of(session, &held.row, ctx),
            status: HermesFileState::Error,
            left_alone: false,
            candidates: Vec::new(),
            actions,
        },
        ctx,
    )
}

/// A mail the run filed.
pub(in crate::mail) fn filed_line<'a>(
    session: &MailSession,
    done: &FiledMail,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    plan_line(
        session,
        PlanLine {
            row: &done.row,
            words: filed_words(session, done, ctx.lang),
            date: day_of(session, &done.row, ctx),
            status: HermesFileState::Filed,
            left_alone: false,
            candidates: Vec::new(),
            actions: Vec::new(),
        },
        ctx,
    )
}
