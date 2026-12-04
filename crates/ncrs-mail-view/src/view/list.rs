//! The mail list: its title and counts, the box over it when an account is in trouble or still
//! loading, and one kit row per mail.

use iced::widget::{column, container, Column};
use iced::{Element, Length, Padding};
use ncrs_core::Selection;
use ncrs_i18n::Msg;
use ncrs_ui_kit::action_rows::context_area;
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::format::{clock_minutes, day_in, ellipsize_end, MONOSPACE_EM};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit;
use ncrs_ui_kit::mail_kit::{
    mail_column_titles, mail_hint_row, mail_list_footer, mail_list_head, mail_row_fitted,
    MailColumnTitles, MailHintRow, MailListFooter, MailListHead, MailMarks, MailRow, MailRowState,
};
use ncrs_ui_kit::page_scroll::page_scroll_floating;
use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
use ncrs_ui_kit::theme::{font_size, spacing};

use super::notice;
use crate::ctx::ViewCtx;
use crate::message::{Message, Scope};
use crate::source::AccountState;
use crate::state::Pane;
use crate::state::State;
use crate::texts::{
    accounts_phrase, fill, folder_label, path_text, reads_everything, since_phrase,
};
use crate::update::LIST_ID;

pub(in crate::view) fn title_and_counts(state: &State, ctx: ViewCtx<'_>) -> (String, String) {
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
                state_note: shown.map_or("", |text| text.note.as_str()),
                stand: shown.map_or("", |text| text.stand.as_str()),
                status: item.status,
                state: row_state,
                mark: Selection {
                    tagged: state.is_marked(item.id),
                    cursor: is_cursor,
                },
                lang: ctx.lang,
            },
            Some(list_width),
            ctx.panel_active && state.filing().is_none(),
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
    container(page_scroll_floating(
        LIST_ID,
        list.into(),
        Padding {
            bottom: spacing::M,
            ..Padding::ZERO
        },
    ))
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
    let active = ctx
        .plan_sources
        .iter()
        .filter(|setting| setting.paused.is_none() && !setting.source.targets.is_empty())
        .map(|setting| &setting.source);
    state.plan_among(active).is_some()
}

fn trouble_strip<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    notice::trouble(state, ctx)
}

fn count_of(state: &State, status: HermesFileState) -> usize {
    state
        .items()
        .iter()
        .filter(|item| item.status == Some(status))
        .count()
}

fn hint_row<'a>(state: &State, ctx: ViewCtx<'a>, plan: bool) -> Option<Element<'a, Message>> {
    let planned = count_of(state, HermesFileState::Planned);
    let waiting = count_of(state, HermesFileState::Inquiry);
    let done = state.filed_by_plan().map(|(count, at)| {
        fill(
            ctx.lang,
            Msg::MailViewHintFiledByPlan,
            &[
                ("{count}", &count.to_string()),
                ("{time}", &clock_minutes(Some(at))),
            ],
        )
    });
    if planned + waiting == 0 && done.is_none() {
        return None;
    }
    let words = |count: usize, msg: Msg| {
        if count == 0 {
            String::new()
        } else {
            fill(ctx.lang, msg, &[("{count}", &count.to_string())])
        }
    };
    Some(mail_hint_row(
        MailHintRow {
            planned: &words(planned, Msg::MailViewHintPlanned),
            waiting: &words(waiting, Msg::MailViewHintWaiting),
            done: done.as_deref().unwrap_or_default(),
            activity_link: done.is_some().then(|| {
                (
                    ctx.lang.text(Msg::MailViewHintActivity),
                    Message::ShowActivity,
                )
            }),
            plan_link: (plan && done.is_none()).then_some((
                ctx.lang.text(Msg::MailViewShowPlan),
                "",
                Message::ShowPlan,
            )),
        },
        ctx.palette,
    ))
}

/// The state word, its separators and the gaps before the cut text, in characters.
const STATE_WORD_CHARS: usize = 18;

fn footer<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let current = state.current();
    let shown = state.shown.rows.get(state.cursor());
    let file = state.body().and_then(|body| {
        body.attachments
            .iter()
            .find_map(|part| part.filed_as.clone())
    });
    let right = if state.sync().is_some() {
        if reads_everything(ctx.since) {
            ctx.lang.text(Msg::MailViewSyncOlderAll).to_owned()
        } else {
            fill(
                ctx.lang,
                Msg::MailViewSyncOlder,
                &[("{since}", &day_in(Some(ctx.since), ctx.lang))],
            )
        }
    } else if state.marked().is_empty() {
        String::new()
    } else {
        fill(
            ctx.lang,
            Msg::MailViewHeadMarked,
            &[("{count}", &state.marked().len().to_string())],
        )
    };
    let row_note = shown.map_or("", |text| text.note.as_str());
    let filed_detail = [
        state.shown.state_line.as_str(),
        state.shown.footer_attachment.as_str(),
    ]
    .iter()
    .filter(|part| !part.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" \u{b7} ");
    let full_detail = if filed_detail.is_empty() {
        shown.map_or("", |text| text.detail.as_str())
    } else {
        filed_detail.as_str()
    };
    let note = if filed_detail.is_empty() {
        row_note
    } else {
        ""
    };
    let link_chars = file.as_ref().map_or(0, |_| {
        ctx.lang.text(Msg::MailViewFooterShowFile).chars().count()
    });
    let char_width = font_size::SMALL * MONOSPACE_EM;
    let line_chars = ((list_panel_width(ctx) - 2.0 * spacing::L) / char_width) as usize;
    let detail_room = line_chars.saturating_sub(
        right.chars().count() + note.chars().count() + link_chars + STATE_WORD_CHARS,
    );
    let detail = ellipsize_end(full_detail, detail_room);
    let plain = if state.sync().is_some() {
        current.map_or_else(String::new, |item| plain_summary(item, state, ctx))
    } else {
        String::new()
    };
    mail_list_footer(
        MailListFooter {
            plain: &plain,
            state: current.and_then(|item| item.status),
            note,
            detail: detail.as_str(),
            file_link: file.filter(|_| plain.is_empty()).map(|path| {
                (
                    ctx.lang.text(Msg::MailViewFooterShowFile),
                    Message::ShowFile(path),
                )
            }),
            marked: &right,
            lang: ctx.lang,
        },
        ctx.palette,
    )
}

/// What the footer says while the list is still loading: who wrote what, with how many attachments.
fn plain_summary(item: &crate::source::MailItem, state: &State, ctx: ViewCtx<'_>) -> String {
    let mut text = format!("{} \u{b7} {}", item.sender, item.subject);
    if item.attachments == 0 {
        return text;
    }
    let phrase = if item.attachments == 1 {
        ctx.lang.text(Msg::MailViewComposeAttachmentsOne).to_owned()
    } else {
        fill(
            ctx.lang,
            Msg::MailViewComposeAttachmentsMany,
            &[("{count}", &item.attachments.to_string())],
        )
    };
    text.push_str(" \u{b7} ");
    text.push_str(&phrase);
    if let Some(body) = state.body() {
        let total: u64 = body.attachments.iter().map(|part| part.size).sum();
        let kind = match body.attachments.as_slice() {
            [only] => std::path::Path::new(&only.file_name)
                .extension()
                .map(|ext| ext.to_string_lossy().to_uppercase()),
            _ => None,
        };
        let size = ncrs_ui_kit::format::size_compact(total, ctx.lang);
        let inner = kind.map_or(size.clone(), |shown_kind| format!("{shown_kind}, {size}"));
        text.push_str(&format!(" ({inner})"));
    }
    text
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let (title, all_counts) = title_and_counts(state, ctx);
    let loading = if state.sync().is_some() {
        fill(
            ctx.lang,
            Msg::MailViewLoadingChip,
            &[("{since}", &since_phrase(ctx.since, ctx.lang))],
        )
    } else {
        String::new()
    };
    let syncing = super::sync_head::sync_head_text(state, ctx);
    let counts = if syncing.is_some() {
        String::new()
    } else {
        all_counts
    };
    let head = mail_list_head(
        MailListHead {
            title: &title,
            counts: &counts,
            loading: &loading,
            right: syncing
                .as_deref()
                .unwrap_or_else(|| ctx.lang.text(Msg::MailViewSortNewest)),
            active: state.focus() == Pane::List,
        },
        palette,
    );
    let mut page = column![head];
    if let Some(trouble) = trouble_strip(state, ctx) {
        page = page.push(trouble);
    }
    if let Some(missing) = notice::no_index(state, ctx) {
        page = page.push(missing);
    } else if state.items().is_empty() {
        // The strip over the list says why it is empty.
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
        if let Some(hint) = hint_row(state, ctx, has_plan(state, ctx)) {
            page = page.push(hint);
        }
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
        page = page.push(footer(state, ctx));
    }
    page.height(Length::Fill).into()
}
