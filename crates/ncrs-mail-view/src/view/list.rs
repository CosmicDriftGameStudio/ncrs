//! The mail list: its title and counts, the box over it when an account is in trouble or still
//! loading, and one kit row per mail.

use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Padding};
use ncrs_config::keymap::KeyAction;
use ncrs_core::Selection;
use ncrs_i18n::Msg;
use ncrs_ui_kit::action_rows::context_area;
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::format::{clock_minutes, day_in, ellipsize_end, MONOSPACE_EM};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{
    mail_column_titles, mail_hint_row, mail_list_footer, mail_list_head, mail_row_fitted,
    MailColumnTitles, MailHintRow, MailListFooter, MailListHead, MailMarks, MailRow, MailRowState,
};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{filter_field, list_row, with_room};
use ncrs_ui_kit::page_scroll::page_scroll_floating;
use ncrs_ui_kit::theme::{font_size, spacing};

use super::notice;
use crate::ctx::ViewCtx;
use crate::message::{Message, Scope};
use crate::source::AccountState;
use crate::state::{Failure, Pane, State};
use crate::texts::{
    account_label, accounts_phrase, failure_text, fill, folder_label, path_text, reads_everything,
    since_phrase,
};
use crate::update::LIST_ID;

pub(in crate::view) fn title_and_counts(state: &State, ctx: ViewCtx<'_>) -> (String, String) {
    let since = since_phrase(ctx.since, ctx.lang);
    let unread = state.scope_unread().to_string();
    match state.scope() {
        Scope::AllInboxes => (
            ctx.lang.text(Msg::MailViewAllInboxes).to_owned(),
            fill(
                ctx.lang,
                Msg::MailViewHeadAll,
                &[
                    (
                        "{accounts}",
                        &accounts_phrase(state.scope_accounts().len(), ctx.lang),
                    ),
                    ("{unread}", &unread),
                    ("{since}", &since),
                ],
            ),
        ),
        Scope::Folder { account, folder } => {
            let mailbox = state.mailbox_of(account, folder);
            (
                path_text(
                    account_label(state.mailboxes(), account),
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
                        ("{unread}", &unread),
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
    let mut list = Column::new();
    let cursor = state.current_place();
    for &place in &state.shown_rows {
        let Some(item) = state.items().get(place) else {
            continue;
        };
        let id = item.id;
        let shown = state.shown.rows.get(place);
        let row_state = if item.gone_since.is_some() {
            MailRowState::Deleted
        } else if state.account_state(&item.account) == AccountState::Ready {
            MailRowState::Normal
        } else {
            MailRowState::Stale
        };
        let is_cursor = cursor == Some(place);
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
            Some(ctx.list_width),
            ctx.panel_active && state.filing().is_none(),
            ctx.palette,
            move |click| {
                Message::Page(match click {
                    RowClick::Cursor => PageMessage::Pressed(id),
                    RowClick::Tag => PageMessage::Ticked(id),
                    RowClick::Open => PageMessage::Opened(id),
                })
            },
        );
        let built = context_area(row, Message::Page(PageMessage::MenuAt(id)));
        list = list.push(list_row(built, is_cursor));
    }
    // The list ends at its own bottom edge: a row cut by it must not draw into the status bar.
    container(with_room(
        page_scroll_floating(
            LIST_ID,
            list.into(),
            Padding {
                bottom: spacing::M,
                ..Padding::ZERO
            },
        ),
        Message::Page,
    ))
    .height(Length::Fill)
    .clip(true)
    .into()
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

fn hint_row<'a>(state: &State, ctx: ViewCtx<'a>, plan: bool) -> Option<Element<'a, Message>> {
    let planned = state.count_with_status(HermesFileState::Planned);
    let waiting = state.count_with_status(HermesFileState::Inquiry);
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
    let shown = state
        .current_place()
        .and_then(|place| state.shown.rows.get(place));
    let marked = state.marked_count();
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
    } else if marked == 0 {
        String::new()
    } else {
        fill(
            ctx.lang,
            Msg::MailViewHeadMarked,
            &[("{count}", &marked.to_string())],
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
    let line_chars = ((ctx.list_width - 2.0 * spacing::L) / char_width) as usize;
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

/// The filter shows while it has the keys or holds text.
pub(in crate::view) fn filter_shown(state: &State) -> bool {
    state.page().mode() == KeyMode::Field || !state.page().filter().is_empty()
}

fn filter_line<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    filter_shown(state).then(|| {
        let field = filter_field(
            ctx.lang.text(Msg::MailViewFilterPlaceholder),
            state.page().filter(),
            Message::Page,
            ctx.palette,
        );
        // The figures in the head stay those of the mailbox; this one is the filter's.
        let mut count = fill(
            ctx.lang,
            Msg::MailViewFilterCount,
            &[
                ("{shown}", &state.shown_rows.len().to_string()),
                ("{total}", &state.items().len().to_string()),
            ],
        );
        if let Some(key) = ctx.keymap.shortcut_label_of(KeyAction::Search) {
            count.push_str(" \u{b7} ");
            count.push_str(&fill(
                ctx.lang,
                Msg::MailViewFilterOlder,
                &[("{key}", &key)],
            ));
        }
        container(
            row![field, kit::dim_line(count, ctx.palette)]
                .spacing(spacing::M)
                .align_y(iced::alignment::Vertical::Center),
        )
        .padding([spacing::XS, spacing::PANE_INSET])
        .into()
    })
}

/// Why no mail is listed, and what helps.
fn nothing_listed<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    // A filter without a match also ends up here, with mails listed: they outrank an old error.
    let failed = state
        .list_failed
        .as_ref()
        .filter(|_| state.items().is_empty());
    let words = if !state.items().is_empty() {
        fill(
            ctx.lang,
            Msg::MailViewEmptyFilter,
            &[("{filter}", state.page().filter())],
        )
    } else if let Some(error) = failed {
        failure_text(&Failure::Source(error.clone()), ctx.lang)
    } else if state.is_loading() {
        ctx.lang.text(Msg::MailViewLoading).to_owned()
    } else {
        ctx.lang.text(Msg::MailViewEmptyFolder).to_owned()
    };
    let retry = failed.is_some().then(|| {
        kit::button(
            ctx.lang.text(Msg::MailViewRetry),
            Some(Message::Retry),
            Tone::Secondary,
            ctx.palette,
        )
    });
    container(column![kit::dim(words, ctx.palette), retry].spacing(spacing::M))
        .padding(spacing::L)
        .into()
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
    // One child for both: a child that comes and goes would shift the list and lose its scroll.
    let mut page = column![column![head, filter_line(state, ctx)]];
    if let Some(trouble) = notice::trouble(state, ctx) {
        page = page.push(trouble);
    }
    if let Some(missing) = notice::no_index(state, ctx) {
        page = page.push(missing);
    } else if state.items().is_empty() {
        // An account out of reach has its strip over the list; a list that failed says so itself.
        if state.list_failed.is_some() || state.trouble().is_none() {
            page = page.push(nothing_listed(state, ctx));
        }
    } else if state.shown_rows.is_empty() {
        page = page
            .push(container(nothing_listed(state, ctx)).height(Length::Fill))
            .push(footer(state, ctx));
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
