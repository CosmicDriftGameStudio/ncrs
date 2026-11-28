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
use crate::texts::{fill, folder_label};
use crate::update::{FilingAsk, FilingOption, FilingRow};
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};

const ESCAPE_KEY: &str = "Esc";

fn trust_text(option: &FilingOption, ctx: ViewCtx<'_>) -> String {
    match option.stage {
        RuleStage::Automatic => ctx.lang.text(Msg::MailViewFilingAutomatic).to_owned(),
        RuleStage::WithOk => fill(
            ctx.lang,
            Msg::MailViewFilingTrust,
            &[
                (
                    "{count}",
                    &option
                        .unchanged_oks
                        .min(UNCHANGED_OKS_FOR_AUTOMATIC)
                        .to_string(),
                ),
                ("{total}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string()),
            ],
        ),
    }
}

fn row_of<'a>(
    index: usize,
    ask: &FilingAsk,
    label: String,
    trail: Vec<String>,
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
            trail: trail
                .into_iter()
                .map(|text| (text, ctx.palette.dim_text))
                .collect(),
            on_press: Message::MenuCursor(index),
        },
        ctx.palette,
    )
}

fn rows<'a>(ask: &FilingAsk, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let mut list = Column::new().spacing(spacing::XS / 2.0);
    let account = ask.mails.first().map_or("", |mail| mail.account.as_str());
    for (index, row) in ask.rows().into_iter().enumerate() {
        let (label, trail) = match row {
            FilingRow::Suggestion(at) => {
                let Some(option) = ask.options.get(at) else {
                    continue;
                };
                (
                    folder_label(state.mailboxes(), account, &option.folder).to_owned(),
                    vec![option.rule_name.clone(), trust_text(option, ctx)],
                )
            }
            FilingRow::Choose => (
                ctx.lang.text(Msg::MailViewFilingChoose).to_owned(),
                Vec::new(),
            ),
            FilingRow::RuleFromMail => (
                ctx.lang.text(Msg::MailViewFilingMakeRule).to_owned(),
                Vec::new(),
            ),
        };
        list = list.push(row_of(index, ask, label, trail, ctx));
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
