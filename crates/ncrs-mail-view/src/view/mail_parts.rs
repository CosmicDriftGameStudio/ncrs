//! What the mail in the other panel and the mail read big show alike.

use std::path::PathBuf;

use iced::widget::{row, Row};
use iced::{alignment, Element};
use ncrs_core::{Column as FileColumn, DateFormat, EntryDetails, FileEntry, Selection, SizeFormat};
use ncrs_i18n::Msg;
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::compare_cell::CompareCell;
use ncrs_ui_kit::file_row::{file_row, RowClick, RowExtras, SizeProgress};
use ncrs_ui_kit::git_mark::GitCell;
use ncrs_ui_kit::kit::{self, Icon};
use ncrs_ui_kit::mail_kit::{mail_images_pill, MailFact};
use ncrs_ui_kit::page_text::page_paragraph;
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::source::{AttachmentItem, AttachmentProblem, MailBody};
use crate::state::State;
use crate::texts::fill;

/// No date and no Hermes column: the size follows the name, and the state follows the size.
const ATTACHMENT_COLUMNS: [FileColumn; 2] = [FileColumn::Icon, FileColumn::Name];

pub(in crate::view) fn plain_fact<'a>(
    label: Msg,
    value: &'a str,
    ctx: ViewCtx<'a>,
) -> MailFact<'a> {
    MailFact {
        label: ctx.lang.text(label),
        value,
        chip: "",
        alert: "",
    }
}

pub(in crate::view) fn attachment_row<'a>(
    item: &AttachmentItem,
    under_cursor: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let entry = FileEntry {
        name: item.file_name.clone().into(),
        path: PathBuf::from(&item.file_name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: item.size,
        modified: None,
        folder_size: None,
        details: EntryDetails::default(),
    };
    let open = item.filed_as.clone().map(Message::ShowFile);
    file_row(
        &entry,
        Selection {
            cursor: under_cursor,
            ..Selection::default()
        },
        true,
        ctx.palette,
        move |click| match (click, open.clone()) {
            (RowClick::Open, Some(message)) => message,
            _ => Message::Noop,
        },
        Row::new(),
        RowExtras {
            columns: ColumnLayout {
                columns: &ATTACHMENT_COLUMNS,
                widths: &[],
                dragged: None,
                date_format: DateFormat::Iso,
                size_format: SizeFormat::Readable,
                lang: ctx.lang,
                git: false,
            },
            special: None,
            hermes: None,
            compare: CompareCell::default(),
            hit_scope: None,
            third_line: None,
            has_note: false,
            git: GitCell::default(),
            size_progress: SizeProgress::default(),
        },
    )
}

/// Why an attachment could not be read; `None` when it could.
pub(in crate::view) fn encrypted_line<'a>(
    item: &AttachmentItem,
    ctx: ViewCtx<'a>,
) -> Option<Row<'a, Message>> {
    (item.problem == Some(AttachmentProblem::Encrypted)).then(|| {
        row![
            kit::icon(Icon::TriangleAlert, ctx.palette.error),
            kit::error_line(
                fill(
                    ctx.lang,
                    Msg::MailViewAttachmentEncrypted,
                    &[("{name}", &item.file_name)],
                ),
                ctx.palette,
            ),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
    })
}

/// The name the sender goes by: the words before the address, else the address.
pub(in crate::view) fn sender_name(from: &str) -> String {
    let name = from.split('<').next().unwrap_or_default().trim();
    if name.is_empty() {
        crate::update::sender_address(from)
    } else {
        name.trim_matches('"').to_owned()
    }
}

/// The pill over the text while the mail would load remote images and neither "once" nor
/// "always" was said.
pub(in crate::view) fn images_pill<'a>(
    state: &State,
    body: &MailBody,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let sender = crate::update::sender_address(&body.from);
    let allowed = state.images_once == Some(body.id) || state.images_always.contains(&sender);
    if body.remote_images == 0 || allowed {
        return None;
    }
    let always = fill(
        ctx.lang,
        Msg::MailViewImagesAlways,
        &[("{sender}", &sender_name(&body.from))],
    );
    let blocked = fill(
        ctx.lang,
        Msg::MailViewReadImagesBlocked,
        &[("{count}", &body.remote_images.to_string())],
    );
    Some(mail_images_pill(
        &blocked,
        (
            ctx.lang.text(Msg::MailViewImagesOnce),
            Message::LoadImagesOnce,
        ),
        (&always, Message::LoadImagesAlways),
        ctx.palette,
    ))
}

pub(in crate::view) fn words<'a>(body: &'a MailBody, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    if body.text.trim().is_empty() {
        kit::dim(ctx.lang.text(Msg::MailViewNoText), ctx.palette)
    } else {
        page_paragraph(body.text.as_str(), font_size::BODY, ctx.palette.text)
    }
}
