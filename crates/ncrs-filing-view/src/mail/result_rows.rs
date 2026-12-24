//! The rows a run leaves in the list: the mails it did not file, with their cause, and the ones
//! it filed.

use iced::Element;
use ncrs_filing::sorting::MailPlanRow;
use ncrs_ui_kit::format::mail_day;
use ncrs_ui_kit::hermes_state::HermesFileState;

use super::left::{plan_actions, plan_line, PlanLine};
use super::row_words::{filed_words, not_filed_words, RowWords};
use super::state::{FiledMail, MailSession, NotFiled};
use crate::ctx::ViewCtx;
use crate::list::Group;
use crate::message::Message;

fn result_line<'a>(
    session: &MailSession,
    row: &MailPlanRow,
    (group, status): (Group, HermesFileState),
    words: RowWords,
    is_cursor: bool,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let sent_at = row.sent_at.map(std::time::SystemTime::from);
    let line = PlanLine {
        row,
        group,
        is_cursor,
        words,
        date: mail_day(sent_at, session.today, ctx.lang),
        status,
        left_alone: false,
        candidates: Vec::new(),
        // A filed mail has no links, so no buttons.
        actions: plan_actions(session, row, is_cursor, ctx.lang),
    };
    plan_line(session, line, ctx)
}

/// A mail the run did not file: why, and the buttons to read it again or to let it be.
pub(in crate::mail) fn not_filed_line<'a>(
    session: &MailSession,
    held: &NotFiled,
    is_cursor: bool,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let look = (Group::NotFiled, HermesFileState::Error);
    let words = not_filed_words(held, ctx.lang);
    result_line(session, &held.row, look, words, is_cursor, ctx)
}

/// A mail the run filed.
pub(in crate::mail) fn filed_line<'a>(
    session: &MailSession,
    done: &FiledMail,
    is_cursor: bool,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let look = (Group::Done, HermesFileState::Filed);
    let words = filed_words(session, done, ctx.lang);
    result_line(session, &done.row, look, words, is_cursor, ctx)
}
