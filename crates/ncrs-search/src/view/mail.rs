//! The mail parts of the search view: the origin choice, the account and
//! mailbox filters, and the rows of the mails found.

use chrono::{DateTime, Utc};
use iced::widget::container;
use iced::{alignment, Element, Length};
use ncrs_core::Selection;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{amount_text, Origin};
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::format::ellipsize_middle;
use ncrs_ui_kit::hermes_kit::MenuItem;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::mail_kit::{
    mail_row, segment_choice, MailMarks, MailRow, MailRowState, SegmentChoice, SegmentOption,
};
use ncrs_ui_kit::palette::Palette;

use super::{FilterControl, FIELD_ROW_HEIGHT};
use crate::filters::{FoundMail, MailFacet, MailFacetValue, MailFilters};
use crate::message::SearchMessage;
use crate::view_state::{SearchField, SearchView};

/// The choice between files, mails and both, with how many each has.
pub fn origin_row<'a>(
    search: &SearchView,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let mails = search.mail.shown_count();
    let files = search.files_counted();
    let options: Vec<SegmentOption<'a, SearchMessage>> = Origin::CHOICES
        .into_iter()
        .map(|origin| SegmentOption {
            label: lang.text(match origin {
                Origin::All => Msg::SearchOriginAll,
                Origin::Files => Msg::SearchOriginFiles,
                Origin::Mails => Msg::SearchOriginMails,
            }),
            count: match origin {
                Origin::All => files.map(|known| known + mails),
                Origin::Files => files,
                Origin::Mails => Some(mails),
            },
            on_press: SearchMessage::SetOrigin(origin),
        })
        .collect();
    let selected = Origin::CHOICES
        .iter()
        .position(|origin| *origin == search.origin)
        .unwrap_or_default();
    container(segment_choice(
        SegmentChoice {
            title: "",
            options,
            selected,
            key_hint: None,
            focused: search.focused == SearchField::Origin,
        },
        palette,
    ))
    .height(FIELD_ROW_HEIGHT)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The mails whose account and mailbox the filters offer: only while mails
/// are listed.
pub fn mails_to_filter(search: &SearchView) -> Option<&MailFilters> {
    (search.origin.includes_mails() && search.mail.has_found()).then_some(&search.mail)
}

/// Account and mailbox of the mails found.
pub fn mail_filter_controls(mail: &MailFilters) -> Vec<FilterControl> {
    let counts = mail.counts();
    let selection = mail.selection();
    let item = |label: &str, count: usize, value: MailFacetValue| {
        let mark = if selection.holds(&value) { "✓ " } else { "" };
        MenuItem::new(
            format!("{mark}{label} ({count})"),
            SearchMessage::ToggleMailFacet(value),
        )
    };
    vec![
        FilterControl {
            label: Msg::SearchFacetAccount,
            clear: SearchMessage::ClearMailFacet(MailFacet::Account),
            chosen: selection.account.clone(),
            items: counts
                .accounts
                .iter()
                .map(|(name, count)| item(name, *count, MailFacetValue::Account(name.clone())))
                .collect(),
        },
        FilterControl {
            label: Msg::SearchFacetMailbox,
            clear: SearchMessage::ClearMailFacet(MailFacet::Mailbox),
            chosen: selection.mailbox.clone(),
            items: counts
                .mailboxes
                .iter()
                .map(|(name, count)| item(name, *count, MailFacetValue::Mailbox(name.clone())))
                .collect(),
        },
    ]
}

/// How many mails are listed; nothing without any.
pub fn mails_summary(search: &SearchView, lang: Language) -> Option<String> {
    let count = search.mail_count();
    let msg = match count {
        0 => return None,
        1 => Msg::SearchSummaryMailsOne,
        _ => Msg::SearchSummaryMails,
    };
    Some(fill_template(
        lang.text(msg),
        &[("{count}", &count.to_string())],
    ))
}

fn mail_date(sent: DateTime<Utc>) -> String {
    sent.format("%Y-%m-%d").to_string()
}

const PATH_CHARS: usize = 60;

/// The second line of a mail hit: the text around the words, what Hermes
/// recognised on its attachment, the attachment and where it was filed to.
fn hermes_detail(found: &FoundMail, lang: Language) -> String {
    let hit = &found.hit;
    let mut parts: Vec<String> = Vec::new();
    if !found.snippet.is_empty() {
        parts.push(found.snippet.clone());
    }
    if let Some(recognised) = &hit.recognised {
        let facts: Vec<String> = [
            recognised.kind.clone(),
            recognised
                .date
                .map(|date| date.format("%Y-%m-%d").to_string()),
            recognised.amount.as_ref().map(amount_text),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !facts.is_empty() {
            parts.push(fill_template(
                lang.text(Msg::SearchMailRecognised),
                &[("{facts}", &facts.join(" \u{b7} "))],
            ));
        }
    }
    if !hit.attachment_names.is_empty() {
        let names = hit.attachment_names.join(", ");
        parts.push(match hit.attachment_names.len() {
            1 => fill_template(
                lang.text(Msg::SearchMailAttachmentOne),
                &[("{names}", &names)],
            ),
            count => fill_template(
                lang.text(Msg::SearchMailAttachmentOther),
                &[("{count}", &count.to_string()), ("{names}", &names)],
            ),
        });
    }
    if let Some(path) = &hit.filed_to {
        parts.push(fill_template(
            lang.text(Msg::SearchMailFiledTo),
            &[(
                "{path}",
                &ellipsize_middle(&path.display().to_string(), PATH_CHARS),
            )],
        ));
    }
    parts.join(" \u{b7} ")
}

/// One mail as the kit's mail row: sender, subject, mailbox and date, and
/// under them the text around the words, or that the server no longer has it.
/// The row is as high as a file row so the list scrolls in whole rows.
pub fn mail_result_row<'a>(
    search: &SearchView,
    found: &FoundMail,
    index: usize,
    panel_active: bool,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let hit = &found.hit;
    let date = hit.sent_at.map(mail_date).unwrap_or_default();
    let gone = hit.gone_since.map(|since| {
        fill_template(
            lang.text(Msg::SearchMailGone),
            &[("{date}", &mail_date(since))],
        )
    });
    let hermes_line = hermes_detail(found, lang);
    let detail = gone.as_deref().unwrap_or(&hermes_line);
    let row = mail_row(
        MailRow {
            marks: MailMarks::default(),
            sender: &hit.sender,
            subject: &hit.subject,
            account: &hit.folder,
            date: &date,
            detail,
            status: hit.filed_to.is_some().then_some(HermesFileState::Filed),
            state: if gone.is_some() {
                MailRowState::Deleted
            } else {
                MailRowState::Normal
            },
            mark: Selection {
                tagged: false,
                cursor: search.cursor == Some(index),
            },
            lang,
        },
        panel_active,
        palette,
        |click| match click {
            RowClick::Tag | RowClick::Cursor => SearchMessage::RowClicked(index),
            RowClick::Open => SearchMessage::RowActivated(index),
        },
    );
    container(row)
        .height(search.row_height())
        .width(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ncrs_index::{DocumentId, MailRecognised};

    use super::*;

    fn found(filed_to: Option<&str>) -> FoundMail {
        FoundMail {
            hit: ncrs_index::MailHit {
                id: DocumentId::from_number(1),
                account: "work".to_owned(),
                folder: "INBOX".to_owned(),
                sender: "Ada".to_owned(),
                subject: "Invoice".to_owned(),
                sent_at: None,
                gone_since: None,
                snippet: None,
                attachment_names: vec!["bill.pdf".to_owned()],
                filed_to: filed_to.map(PathBuf::from),
                recognised: Some(MailRecognised {
                    kind: Some("Invoice".to_owned()),
                    amount: None,
                    date: None,
                }),
            },
            snippet: String::new(),
        }
    }

    #[test]
    fn a_mail_hit_names_what_was_recognised_its_attachment_and_where_it_was_filed() {
        let line = hermes_detail(&found(Some("/docs/bill.pdf")), Language::English);

        assert!(line.contains("Invoice"), "{line}");
        assert!(line.contains("bill.pdf"), "{line}");
        assert!(line.contains("/docs/bill.pdf"), "{line}");
    }

    #[test]
    fn a_mail_hit_that_was_not_filed_says_nothing_about_a_place() {
        let line = hermes_detail(&found(None), Language::English);

        assert!(!line.contains("/docs"), "{line}");
        assert!(line.contains("bill.pdf"), "{line}");
    }
}
