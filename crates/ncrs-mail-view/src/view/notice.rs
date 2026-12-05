//! The strip over the mail list of an account that cannot be reached, and the box that says
//! the index does not exist.

use iced::widget::{column, container};
use iced::{Element, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::clock_minutes;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{mail_trouble_strip, TroubleStrip};
use ncrs_ui_kit::page_text::bold_line;
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::{Message, Scope};
use crate::source::AccountState;
use crate::state::State;
use crate::texts::{fill, trouble_since, trouble_title};

pub fn trouble<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    strip(state, ctx, state.trouble()?)
}

/// The strip of the account of the mail that is read, and of no other account.
pub fn trouble_of_mail<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    strip(state, ctx, state.trouble_of_current_mail()?)
}

fn strip<'a>(
    state: &State,
    ctx: ViewCtx<'a>,
    (account, account_state): (String, AccountState),
) -> Option<Element<'a, Message>> {
    let label = state
        .mailboxes()
        .iter()
        .find(|mailbox| mailbox.account == account)
        .map_or(account.as_str(), |mailbox| mailbox.account_label.as_str());
    let what = trouble_title(&account_state, ctx.lang);
    let title = if matches!(state.scope(), Scope::AllInboxes) {
        fill(
            ctx.lang,
            Msg::MailViewTroubleWithAccount,
            &[("{account}", label), ("{title}", &what)],
        )
    } else {
        what
    };
    let time = clock_minutes(trouble_since(&account_state));
    let password = matches!(account_state, AccountState::PasswordRejected { .. });
    let note = fill(
        ctx.lang,
        if password {
            Msg::MailViewTroubleNotePassword
        } else {
            Msg::MailViewTroubleNote
        },
        &[("{time}", &time), ("{account}", label)],
    );
    let reason = match &account_state {
        AccountState::PasswordRejected { .. } => ctx.lang.text(Msg::MailViewTroubleReasonPassword),
        AccountState::SyncFailing { reason, .. } => reason.as_str(),
        _ => "",
    };
    let link = if matches!(
        account_state,
        AccountState::Unreachable { .. } | AccountState::SyncFailing { .. }
    ) {
        (ctx.lang.text(Msg::MailViewRetry), Message::Retry)
    } else {
        (
            ctx.lang.text(Msg::MailViewOpenAccounts),
            Message::OpenAccounts,
        )
    };
    Some(mail_trouble_strip(
        TroubleStrip {
            title: &title,
            reason,
            link: Some((link.0, "", link.1)),
            note: &note,
        },
        ctx.palette,
    ))
}

fn framed<'a>(content: Element<'a, Message>, outline: iced::Color) -> Element<'a, Message> {
    container(
        container(content)
            .padding(spacing::L)
            .width(Length::Fill)
            .style(theme::outlined_in(outline)),
    )
    .padding([0.0, spacing::L])
    .width(Length::Fill)
    .into()
}

/// Shown in place of the list and of the form while the index does not exist.
pub fn no_index<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    if !state.no_index {
        return None;
    }
    let palette = ctx.palette;
    let content = column![
        bold_line(
            ctx.lang.text(Msg::MailViewNoIndexTitle),
            font_size::BODY,
            palette.text,
        ),
        kit::dim(ctx.lang.text(Msg::MailViewNoIndexDetail), palette),
        kit::button(
            ctx.lang.text(Msg::MailViewNoIndexStart),
            Some(Message::StartHermes),
            Tone::Primary,
            palette,
        ),
    ]
    .spacing(spacing::M);
    Some(framed(content.into(), palette.border_inactive))
}
