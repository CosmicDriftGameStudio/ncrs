//! The rows a run leaves in the list: the mails it did not file, with their cause, and the ones
//! it filed.

use iced::Element;
use ncrs_ui_kit::format::mail_day;
use ncrs_ui_kit::hermes_state::HermesFileState;

use super::left::{plan_actions, plan_line, PlanLine};
use super::row_words::{filed_words, not_filed_words};
use super::state::{FiledMail, MailSession, NotFiled};
use crate::ctx::ViewCtx;
use crate::list::Group;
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
    is_cursor: bool,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    plan_line(
        session,
        PlanLine {
            row: &held.row,
            group: Group::NotFiled,
            is_cursor,
            words: not_filed_words(held, ctx.lang),
            date: day_of(session, &held.row, ctx),
            status: HermesFileState::Error,
            left_alone: false,
            candidates: Vec::new(),
            actions: plan_actions(session, &held.row, is_cursor, ctx.lang),
        },
        ctx,
    )
}

/// A mail the run filed.
pub(in crate::mail) fn filed_line<'a>(
    session: &MailSession,
    done: &FiledMail,
    is_cursor: bool,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    plan_line(
        session,
        PlanLine {
            row: &done.row,
            group: Group::Done,
            is_cursor,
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
