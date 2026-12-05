//! "Einsortieren…": the places the filing would take the marked mails to, and the ways out.

use iced::widget::Column;
use iced::Element;
use ncrs_i18n::Msg;
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{account_label, fill, folder_label, path_text};
use crate::update::{FilingAsk, FilingOption, FilingRow};
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};

const ESCAPE_KEY: &str = "Esc";

/// The width the "Ziele" tree has: the panel is half the window, set in by the padding of the body.
pub(in crate::view) fn goals_width(ctx: ViewCtx<'_>) -> f32 {
    ctx.window.width / 2.0 - 2.0 * spacing::L
}

fn counted(ctx: ViewCtx<'_>, one: Msg, many: Msg, count: usize) -> String {
    let msg = if count == 1 { one } else { many };
    fill(ctx.lang, msg, &[("{count}", &count.to_string())])
}

pub(in crate::view) fn mails_counted(ctx: ViewCtx<'_>, count: usize) -> String {
    counted(
        ctx,
        Msg::MailViewCountMailsOne,
        Msg::MailViewCountMails,
        count,
    )
}

pub(in crate::view) fn files_counted(ctx: ViewCtx<'_>, count: usize) -> String {
    counted(
        ctx,
        Msg::MailViewCountFilesOne,
        Msg::MailViewCountFiles,
        count,
    )
}

fn trust_text(option: &FilingOption, ctx: ViewCtx<'_>) -> String {
    match option.stage {
        RuleStage::Automatic => fill(
            ctx.lang,
            Msg::MailViewFilingAutomatic,
            &[("{name}", &option.rule_name)],
        ),
        RuleStage::WithOk => fill(
            ctx.lang,
            Msg::MailViewFilingTrust,
            &[
                ("{name}", &option.rule_name),
                (
                    "{left}",
                    &UNCHANGED_OKS_FOR_AUTOMATIC
                        .saturating_sub(option.unchanged_oks)
                        .to_string(),
                ),
            ],
        ),
    }
}

fn row_of<'a>(
    index: usize,
    ask: &FilingAsk,
    label: String,
    trail: Vec<String>,
    count: Option<String>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    tree_row(
        TreeRow {
            depth: 0,
            open: None,
            label,
            chosen: index == ask.cursor,
            dim: false,
            lead: None,
            trail: count
                .map(|plus| (plus, ctx.palette.success))
                .into_iter()
                .chain(trail.into_iter().map(|text| (text, ctx.palette.dim_text)))
                .collect(),
            on_press: Message::MenuCursor(index),
        },
        ctx.palette,
    )
}

fn rows<'a>(ask: &FilingAsk, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let mut list = Column::new().spacing(spacing::XS / 2.0);
    for (index, row) in ask.rows().into_iter().enumerate() {
        let (label, trail, count) = match row {
            FilingRow::Suggestion(at) => {
                let Some(option) = ask.options.get(at) else {
                    continue;
                };
                (
                    path_text(
                        account_label(state.mailboxes(), option.account()),
                        folder_label(state.mailboxes(), option.account(), &option.folder),
                    ),
                    vec![trust_text(option, ctx)],
                    Some(format!("+{}", mails_counted(ctx, option.mails.len()))),
                )
            }
            FilingRow::Choose => (
                ctx.lang.text(Msg::MailViewFilingChoose).to_owned(),
                Vec::new(),
                None,
            ),
            FilingRow::RuleFromMail => (
                ctx.lang.text(Msg::MailViewFilingMakeRule).to_owned(),
                Vec::new(),
                None,
            ),
            FilingRow::Leave => (
                ctx.lang.text(Msg::MailViewPlanLeave).to_owned(),
                Vec::new(),
                None,
            ),
        };
        list = list.push(row_of(index, ask, label, trail, count, ctx));
    }
    list.into()
}

pub fn dialog<'a>(ask: &'a FilingAsk, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let body = if ask.loading {
        ctx.lang.text(Msg::MailViewFilingLoading).to_owned()
    } else if ask.options.is_empty() {
        ctx.lang.text(Msg::MailViewFilingNone).to_owned()
    } else if ask.mails.len() > 1 {
        fill(
            ctx.lang,
            Msg::MailViewFilingBodyMany,
            &[("{count}", &ask.mails.len().to_string())],
        )
    } else {
        fill(
            ctx.lang,
            Msg::MailViewFilingBody,
            &[("{subject}", &ask.subject)],
        )
    };
    confirm_dialog(
        Confirm {
            title: ctx.lang.text(Msg::MailViewFilingTitle).to_owned(),
            body,
            note: None,
            list: Some(rows(ask, state, ctx)),
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: ctx.lang.text(Msg::MailViewFilingConfirm),
                key: None,
            },
            tone: Tone::Primary,
            focus: ConfirmFocus::Confirm,
            on_cancel: Message::CloseMenu,
            on_confirm: Message::MenuEnter,
            window: ctx.window,
            lang: ctx.lang,
            size: DialogSize::Large,
            hint: None,
        },
        ctx.palette,
    )
}
