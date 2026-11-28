//! The left half for a mailbox: the mails that wait for the OK, then the ones that wait for
//! the user.

use std::time::SystemTime;

use iced::widget::{column, row};
use iced::Element;
use ncrs_core::Selection;
use ncrs_filing::sorting::MailPlanRow;
use ncrs_i18n::Msg;
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::format::day_in;
use ncrs_ui_kit::kit::{button, dim_line, Tone};
use ncrs_ui_kit::mail_kit::{mail_row, MailMarks, MailRow, MailRowState};
use ncrs_ui_kit::page_text::bold_line;
use ncrs_ui_kit::plan_rows::{marked_row, pane_scroll, plan_side_line};
use ncrs_ui_kit::theme::{font_size, spacing};

use super::message::MailMessage;
use super::state::{Kind, Link, MailSession};
use super::texts::{automatic_line, detail_line};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::scroll::{LEFT_ROW_ID, LEFT_SCROLL_ID};
use crate::state::State;
use crate::texts::say;

fn link_label(session: &MailSession, row: &MailPlanRow, link: &Link, ctx: ViewCtx<'_>) -> String {
    match link {
        Link::Only(target) => {
            let place = match session.move_folder_of(row, target) {
                Some(folder) => format!("{} \u{203a} {}", session.account_name(), folder),
                None => session.target_number(target),
            };
            say(ctx.lang, Msg::FilingViewMailOnly, &[("place", &place)])
        }
        Link::PickTarget => ctx.lang.text(Msg::FilingViewMailPickTarget).to_owned(),
        Link::MakeRule => ctx.lang.text(Msg::SortingLinkMakeRule).to_owned(),
        Link::Leave => ctx.lang.text(Msg::FilingViewLinkLeave).to_owned(),
    }
}

fn mail_line<'a>(
    session: &MailSession,
    row: &MailPlanRow,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let chosen = session.selected == Some(row.mail);
    let account = session
        .accounts
        .iter()
        .find(|(id, _)| *id == row.facts.account)
        .map_or(row.facts.account.as_str(), |(_, name)| name.as_str());
    let date = day_in(row.sent_at.map(SystemTime::from), ctx.lang);
    let detail = detail_line(session, row, ctx.lang);
    let left_alone = session.effective(row).is_none()
        || matches!(super::state::kind_of(row), Kind::Taken | Kind::Present);
    let mail = row.mail;
    let shown = mail_row(
        MailRow {
            marks: MailMarks {
                unread: false,
                answered: false,
                attachments: u32::try_from(row.attachments.len()).unwrap_or(u32::MAX),
            },
            sender: &row.facts.from,
            subject: &row.facts.subject,
            account,
            date: &date,
            detail: &detail,
            status: None,
            state: if left_alone {
                MailRowState::Stale
            } else {
                MailRowState::Normal
            },
            mark: Selection {
                tagged: false,
                cursor: chosen,
            },
            lang: ctx.lang,
        },
        true,
        ctx.palette,
        move |click| match click {
            RowClick::Tag | RowClick::Cursor => Message::Mail(MailMessage::Select(mail)),
            RowClick::Open => Message::Mail(MailMessage::ShowSelected),
        },
    );
    let mut line = column![shown];
    if chosen {
        let links = session.links(row);
        if !links.is_empty() {
            let mut buttons = row![].spacing(spacing::XS);
            for (at, link) in links.into_iter().enumerate() {
                let tone = if session.marked_link == Some(at) {
                    Tone::Primary
                } else {
                    Tone::Secondary
                };
                buttons = buttons.push(button(
                    &link_label(session, row, &link, ctx),
                    Some(Message::Mail(super::update::link_message(link, mail))),
                    tone,
                    ctx.palette,
                ));
            }
            line = line.push(plan_side_line(buttons.into()));
        }
        return marked_row(line.into(), LEFT_ROW_ID);
    }
    line.into()
}

fn header<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let line = format!(
        "{} {} \u{203a} {}",
        ctx.lang.text(Msg::SortingPlanSource),
        session.account_name(),
        session.source.folder
    );
    plan_side_line(dim_line(line, ctx.palette))
}

pub fn left<'a>(state: &State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let Some(session) = state.mail.as_ref() else {
        return column![].into();
    };
    let (plan, waits) = session.listed();
    let mut rows: Vec<Element<'a, Message>> = plan
        .into_iter()
        .map(|row| mail_line(session, row, ctx))
        .collect();
    if !waits.is_empty() {
        rows.push(plan_side_line(bold_line(
            ctx.lang.text(Msg::FilingViewMailWaiting),
            font_size::BODY,
            ctx.palette.text,
        )));
        rows.extend(waits.into_iter().map(|row| mail_line(session, row, ctx)));
    }
    if rows.is_empty() && session.planned && !session.planning {
        rows.push(plan_side_line(dim_line(
            ctx.lang.text(Msg::FilingViewMailEmpty).to_owned(),
            ctx.palette,
        )));
    }
    if let Some(line) = automatic_line(session, ctx.lang) {
        rows.push(plan_side_line(dim_line(line, ctx.palette)));
    }
    column![header(session, ctx), pane_scroll(LEFT_SCROLL_ID, rows)].into()
}
