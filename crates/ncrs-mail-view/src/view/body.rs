//! What lies under the attachments of a mail read big: the pill for blocked images, the text
//! or the source, and the table of the sender's earlier mails.

use iced::widget::{column, container};
use iced::{Element, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::day_in;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit;
use ncrs_ui_kit::mail_kit::{mail_earlier_table, MailEarlierRow};
use ncrs_ui_kit::page_text::page_source;
use ncrs_ui_kit::theme::spacing;

use super::mail_parts::{images_pill, sender_name, words};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::source::MailBody;
use crate::state::State;
use crate::texts::{account_label, fill, folder_label, path_text};

pub(in crate::view) fn text<'a>(
    state: &'a State,
    ctx: ViewCtx<'a>,
    hidden: bool,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut block = column![].spacing(spacing::M);
    match state.body().filter(|_| !hidden) {
        Some(loaded) => {
            let content = if state.show_source {
                page_source(loaded.source_text.as_str(), palette)
            } else {
                words(loaded, ctx)
            };
            block = block.push(images_pill(state, loaded, ctx)).push(content);
        }
        None if hidden => {}
        None => {
            block = block.push(kit::dim(ctx.lang.text(Msg::MailViewLoadingMail), palette));
        }
    }
    container(block)
        .padding(spacing::PAGE_INSET)
        .width(Length::Fill)
        .into()
}

pub(in crate::view) fn earlier<'a>(
    state: &'a State,
    loaded: &'a MailBody,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let title = fill(
        ctx.lang,
        Msg::MailViewEarlierTitle,
        &[("{sender}", &sender_name(&loaded.from))],
    );
    let all_filed = loaded
        .earlier
        .iter()
        .all(|earlier| earlier.filed_state == Some(HermesFileState::Filed));
    let hint = if all_filed {
        ctx.lang.text(Msg::MailViewReadEarlierAllFiled)
    } else {
        ""
    };
    let texts: Vec<(String, String, String)> = loaded
        .earlier
        .iter()
        .map(|earlier| {
            let date = day_in(earlier.sent_at, ctx.lang);
            let place = match earlier.gone_since {
                Some(since) => fill(
                    ctx.lang,
                    Msg::MailViewReadEarlierGone,
                    &[("{date}", &day_in(Some(since), ctx.lang))],
                ),
                None if earlier.account.is_empty() => String::new(),
                None => path_text(
                    account_label(state.mailboxes(), &earlier.account),
                    folder_label(state.mailboxes(), &earlier.account, &earlier.folder),
                ),
            };
            let file = match (&earlier.filed_file, earlier.gone_since) {
                (Some(name), Some(_)) => {
                    format!("{name} \u{b7} {}", ctx.lang.text(Msg::MailViewReadStored))
                }
                (Some(name), None) => name.clone(),
                (None, Some(_)) => ctx.lang.text(Msg::MailViewReadStored).to_owned(),
                (None, None) => String::new(),
            };
            (date, place, file)
        })
        .collect();
    let rows = loaded
        .earlier
        .iter()
        .zip(texts.iter())
        .enumerate()
        .map(
            |(position, (earlier, (date, place, file)))| MailEarlierRow {
                state: earlier.filed_state,
                date,
                subject: &earlier.subject,
                place,
                place_is_gone: earlier.gone_since.is_some(),
                file,
                link: None,
                on_open: Message::OpenEarlier(position),
                is_cursor: state.earlier_cursor() == Some(position),
            },
        )
        .collect();
    mail_earlier_table(&title, hint, rows, ctx.palette)
}
