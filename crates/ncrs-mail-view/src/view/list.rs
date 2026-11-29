//! The mail list: its title and counts, the box over it when an account is in trouble or still
//! loading, and one kit row per mail.

use iced::widget::{column, container, row, Column, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_core::Selection;
use ncrs_i18n::Msg;
use ncrs_ui_kit::action_rows::context_area;
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{
    mail_column_titles, mail_row_fitted, MailColumnTitles, MailMarks, MailRow, MailRowState,
};
use ncrs_ui_kit::page_scroll::page_scroll_floating;
use ncrs_ui_kit::page_text::bold_line;
use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
use ncrs_ui_kit::theme::{font_size, spacing};

use super::notice;
use crate::ctx::ViewCtx;
use crate::message::{Message, Scope};
use crate::source::AccountState;
use crate::state::State;
use crate::texts::{accounts_phrase, fill, folder_label, path_text, since_phrase};
use crate::update::LIST_ID;

fn title_and_counts(state: &State, ctx: ViewCtx<'_>) -> (String, String) {
    let since = since_phrase(ctx.since, ctx.lang);
    match state.scope() {
        Scope::AllInboxes => {
            let unread: usize = state
                .mailboxes()
                .iter()
                .filter(|mailbox| mailbox.is_inbox)
                .map(|mailbox| mailbox.unread)
                .sum();
            (
                ctx.lang.text(Msg::MailViewAllInboxes).to_owned(),
                fill(
                    ctx.lang,
                    Msg::MailViewHeadAll,
                    &[
                        (
                            "{accounts}",
                            &accounts_phrase(state.scope_accounts().len(), ctx.lang),
                        ),
                        ("{unread}", &unread.to_string()),
                        ("{since}", &since),
                    ],
                ),
            )
        }
        Scope::Folder { account, folder } => {
            let mailbox = state.mailbox_of(account, folder);
            let account_label =
                mailbox.map_or(account.as_str(), |found| found.account_label.as_str());
            (
                path_text(
                    account_label,
                    folder_label(state.mailboxes(), account, folder),
                ),
                fill(
                    ctx.lang,
                    Msg::MailViewHeadFolder,
                    &[
                        (
                            "{address}",
                            mailbox.map_or("", |found| found.address.as_str()),
                        ),
                        (
                            "{unread}",
                            &mailbox.map_or(0, |found| found.unread).to_string(),
                        ),
                        ("{since}", &since),
                    ],
                ),
            )
        }
    }
}

/// The account column shows when mails of several accounts are listed together.
fn shows_account(state: &State) -> bool {
    matches!(state.scope(), Scope::AllInboxes) && state.scope_accounts().len() > 1
}

fn rows<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let with_account = shows_account(state);
    let list_width = list_panel_width(ctx);
    let mut list = Column::new();
    for (index, item) in state.items().iter().enumerate() {
        let shown = state.shown.rows.get(index);
        let row_state = if item.gone_since.is_some() {
            MailRowState::Deleted
        } else if state.account_state(&item.account) == AccountState::Ready {
            MailRowState::Normal
        } else {
            MailRowState::Stale
        };
        let is_cursor = index == state.cursor();
        let row = mail_row_fitted(
            MailRow {
                marks: MailMarks {
                    unread: item.unread,
                    answered: item.answered,
                    attachments: item.attachments,
                },
                sender: &item.sender,
                subject: &item.subject,
                account: if with_account {
                    &item.account_label
                } else {
                    ""
                },
                date: shown.map_or("", |text| text.date.as_str()),
                detail: shown.map_or("", |text| text.detail.as_str()),
                status: item.status,
                state: row_state,
                mark: Selection {
                    tagged: state.is_marked(item.id),
                    cursor: is_cursor,
                },
                lang: ctx.lang,
            },
            Some(list_width),
            true,
            ctx.palette,
            move |click| match click {
                RowClick::Tag | RowClick::Cursor => Message::RowPressed(index),
                RowClick::Open => Message::RowOpened(index),
            },
        );
        let built = context_area(row, Message::OpenMenuAt(index));
        list = list.push(if is_cursor {
            container(built).id(FOCUSED_ROW_ID).into()
        } else {
            built
        });
    }
    // The list ends at its own bottom edge: a row cut by it must not draw into the status bar.
    container(page_scroll_floating(LIST_ID, list.into(), Padding::ZERO))
        .height(Length::Fill)
        .clip(true)
        .into()
}

/// The list takes half the window, less the rule between the panels.
fn list_panel_width(ctx: ViewCtx<'_>) -> f32 {
    (ctx.window.width - 1.0) / 2.0
}

/// The open folder is a source of the filing that is not paused.
pub(in crate::view) fn has_plan(state: &State, ctx: ViewCtx<'_>) -> bool {
    match state.scope() {
        Scope::Folder { account, folder } => ctx
            .plan_sources
            .iter()
            .filter(|setting| setting.paused.is_none() && !setting.source.targets.is_empty())
            .any(|setting| setting.source.account == *account && setting.source.folder == *folder),
        Scope::AllInboxes => false,
    }
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let (title, counts) = title_and_counts(state, ctx);
    let titles = column![
        bold_line(title, font_size::TITLE, palette.text),
        kit::dim(counts, palette),
    ]
    .spacing(spacing::XS);
    let has_plan = has_plan(state, ctx);
    let mut head_line = row![titles, Space::new().width(Length::Fill)]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center);
    if !state.marked().is_empty() {
        head_line = head_line.push(kit::dim(
            fill(
                ctx.lang,
                Msg::MailViewHeadMarked,
                &[("{count}", &state.marked().len().to_string())],
            ),
            palette,
        ));
    }
    head_line = head_line.push(kit::dim(ctx.lang.text(Msg::MailViewSortNewest), palette));
    if has_plan {
        let show_plan = ctx.lang.text(Msg::MailViewShowPlan);
        head_line = head_line.push(if state.current().is_none() {
            kit::enter_button(show_plan, Some(Message::ShowPlan), Tone::Secondary, palette)
        } else {
            kit::button(show_plan, Some(Message::ShowPlan), Tone::Secondary, palette)
        });
    }
    let head = container(head_line).padding(spacing::L).width(Length::Fill);
    let mut page = column![head];
    if let Some(sync) = notice::syncing(state, ctx) {
        page = page.push(sync);
    }
    if let Some(trouble) = notice::trouble(state, ctx) {
        page = page.push(trouble);
    }
    if let Some(missing) = notice::no_index(state, ctx) {
        page = page.push(missing);
    } else if state.items().is_empty() {
        // The box over the list says why it is empty.
        if state.trouble().is_none() {
            let words = if state.is_loading() {
                Msg::MailViewLoading
            } else {
                Msg::MailViewEmptyFolder
            };
            page =
                page.push(container(kit::dim(ctx.lang.text(words), palette)).padding(spacing::L));
        }
    } else {
        page = page.push(mail_column_titles(
            MailColumnTitles {
                sender: ctx.lang.text(Msg::MailViewColumnSender),
                subject: ctx.lang.text(Msg::MailViewColumnSubject),
                account: if shows_account(state) {
                    ctx.lang.text(Msg::MailViewColumnAccount)
                } else {
                    ""
                },
                date: ctx.lang.text(Msg::MailViewColumnDate),
                hermes: ctx.lang.text(Msg::MailViewColumnHermes),
            },
            palette,
        ));
        page = page.push(rows(state, ctx));
    }
    page.height(Length::Fill).into()
}
