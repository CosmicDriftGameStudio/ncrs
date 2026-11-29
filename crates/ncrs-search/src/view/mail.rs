//! The mail parts of the search view: the origin choice, the account and
//! mailbox filters, and the rows of the mails found.

use std::time::SystemTime;

use iced::widget::{container, row};
use iced::{alignment, Element, Length};
use ncrs_core::Selection;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{amount_text, KindCatalog, Origin};
use ncrs_ui_kit::file_row::{tag_star, RowClick};
use ncrs_ui_kit::format::{ellipsize_middle, iso_day_in, size_compact, stamp_short_of};
use ncrs_ui_kit::hermes_kit::MenuItem;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::hit_card::{
    hit_card, hit_detail_line, hit_detail_link, hit_ink, HitCard, HitIcon, HitSpan,
};
use ncrs_ui_kit::mail_kit::{segment_choice, SegmentChoice, SegmentOption};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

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

const PATH_CHARS: usize = 70;
const FACT_SEPARATOR: &str = " \u{b7} ";

/// The name of a sender without the address behind it.
pub fn sender_name(sender: &str) -> &str {
    sender
        .split_once(" <")
        .map_or(sender, |(name, _)| name)
        .trim()
}

/// The chips of a mail: the tags of its attachments, else the kind Hermes
/// recognised on one.
fn mail_chips(found: &FoundMail, kinds: Option<&KindCatalog>, lang: Language) -> Vec<String> {
    let hit = &found.hit;
    let label = |tag: &String| match kinds {
        Some(catalog) => lang.kind_label(catalog, tag).into_owned(),
        None => tag.clone(),
    };
    if !hit.tags.is_empty() {
        return hit.tags.iter().map(label).collect();
    }
    hit.recognised
        .iter()
        .filter_map(|recognised| recognised.kind.as_ref())
        .map(|kind| match kinds {
            Some(catalog) => lang.kind_label(catalog, kind).into_owned(),
            None => kind.clone(),
        })
        .collect()
}

/// The third line of a mail behind its chips: what Hermes recognised, and
/// the attachment with where it was filed to. Only a mail with none of that
/// shows the text around the words.
pub fn mail_facts(found: &FoundMail, lang: Language) -> Vec<HitSpan> {
    let hit = &found.hit;
    let mut parts: Vec<String> = Vec::new();
    if let Some(recognised) = &hit.recognised {
        parts.extend(
            recognised
                .date
                .map(|date| date.format("%Y-%m-%d").to_string()),
        );
        parts.extend(recognised.amount.as_ref().map(amount_text));
    }
    let mut spans = Vec::new();
    let mut lead = parts.join(FACT_SEPARATOR);
    if hit.attachment_names.is_empty() {
        if lead.is_empty() {
            lead.clone_from(&found.snippet);
        }
        spans.push(HitSpan::Plain(lead));
        return spans;
    }
    if !lead.is_empty() {
        lead.push_str(FACT_SEPARATOR);
    }
    let names = hit.attachment_names.join(", ");
    match &hit.filed_to {
        Some(path) => {
            lead.push_str(lang.text(Msg::SearchAttachmentLabel));
            lead.push(' ');
            spans.push(HitSpan::Plain(lead));
            spans.push(HitSpan::Good(
                state_label(HermesFileState::Filed, lang).to_owned(),
            ));
            spans.push(HitSpan::Plain(format!(
                " \u{2192} {}",
                ellipsize_middle(&path.display().to_string(), PATH_CHARS)
            )));
        }
        None => {
            lead.push_str(&match hit.attachment_names.len() {
                1 => fill_template(
                    lang.text(Msg::SearchMailAttachmentOne),
                    &[("{names}", &names)],
                ),
                count => fill_template(
                    lang.text(Msg::SearchMailAttachmentOther),
                    &[("{count}", &count.to_string()), ("{names}", &names)],
                ),
            });
            spans.push(HitSpan::Plain(lead));
        }
    }
    spans
}

/// One mail as the kit's hit card: its subject, where it is, its tags and
/// what became of its attachment; for a mail the server no longer has, the
/// link to the text that was kept.
pub fn mail_result_row<'a>(
    search: &'a SearchView,
    found: &'a FoundMail,
    index: usize,
    panel_active: bool,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let hit = &found.hit;
    let height = search.row_height();
    let mark = Selection {
        tagged: false,
        cursor: search.cursor == Some(index),
    };
    let ink = hit_ink(mark, panel_active, palette);
    let place = fill_template(
        lang.text(Msg::SearchMailPlace),
        &[
            ("{account}", &hit.account),
            ("{folder}", &hit.folder),
            ("{sender}", sender_name(&hit.sender)),
        ],
    );
    let detail: Element<'a, SearchMessage> = match hit.gone_since {
        Some(since) => {
            let gone = fill_template(
                lang.text(Msg::SearchMailGone),
                &[(
                    "{date}",
                    &iso_day_in(&since.format("%Y-%m-%d").to_string(), lang),
                )],
            );
            row![
                hit_detail_line(
                    &format!("{place}{FACT_SEPARATOR}{gone}{FACT_SEPARATOR}"),
                    ink
                ),
                hit_detail_link(
                    lang.text(Msg::MailViewReadStored),
                    SearchMessage::RowActivated(index),
                    palette,
                ),
                hit_detail_line(FACT_SEPARATOR.trim(), ink),
                hit_detail_link(
                    lang.text(Msg::SearchMailRemoveFromIndex),
                    SearchMessage::RemoveMailFromIndex(index),
                    palette,
                ),
            ]
            .spacing(spacing::XS)
            .into()
        }
        None => hit_detail_line(&place, ink),
    };
    let state = if hit.filed_to.is_some() {
        Some(HermesFileState::Filed)
    } else if hit.attachment_names.is_empty() {
        None
    } else {
        Some(HermesFileState::Unread)
    };
    let kinds = search.filters.as_ref().map(|filters| filters.kinds());
    let card = hit_card(
        HitCard {
            prefix: tag_star(
                mark,
                panel_active,
                palette,
                height,
                SearchMessage::RowClicked(index),
            ),
            icon: HitIcon::Mail,
            name: hit.subject.clone(),
            size: hit
                .size
                .map(|bytes| size_compact(bytes, lang))
                .unwrap_or_default(),
            changed: stamp_short_of(hit.sent_at.map(SystemTime::from), search.now, lang),
            detail,
            chips: mail_chips(found, kinds, lang),
            facts: mail_facts(found, lang),
            state,
            came_by_mail: None,
            faded: hit.gone_since.is_some(),
            mark,
            height,
        },
        panel_active,
        palette,
        |click| match click {
            RowClick::Tag | RowClick::Cursor => SearchMessage::RowClicked(index),
            RowClick::Open => SearchMessage::RowActivated(index),
        },
    );
    container(card)
        .height(height)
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
                sender: "Ada <ada@example.org>".to_owned(),
                subject: "Invoice".to_owned(),
                sent_at: None,
                gone_since: None,
                snippet: None,
                size: None,
                tags: vec!["Strom".to_owned()],
                attachment_names: vec!["bill.pdf".to_owned()],
                filed_to: filed_to.map(PathBuf::from),
                recognised: Some(MailRecognised {
                    kind: Some("Invoice".to_owned()),
                    amount: None,
                    date: None,
                }),
            },
            snippet: "the text around the words".to_owned(),
        }
    }

    fn written(spans: &[HitSpan]) -> String {
        spans
            .iter()
            .map(|span| match span {
                HitSpan::Plain(text) | HitSpan::Good(text) | HitSpan::Match(text) => text.as_str(),
            })
            .collect()
    }

    #[test]
    fn a_filed_attachment_is_named_filed_in_green_with_its_place() {
        let spans = mail_facts(&found(Some("/docs/bill.pdf")), Language::English);

        assert!(
            spans.contains(&HitSpan::Good("Filed".to_owned())),
            "{spans:?}"
        );
        let line = written(&spans);
        assert!(line.contains("/docs/bill.pdf"), "{line}");
        assert!(!line.contains("the text around"), "{line}");
    }

    #[test]
    fn an_attachment_that_was_not_filed_says_nothing_about_a_place() {
        let line = written(&mail_facts(&found(None), Language::English));

        assert!(!line.contains("/docs"), "{line}");
        assert!(line.contains("bill.pdf"), "{line}");
    }

    #[test]
    fn a_mail_without_attachment_or_facts_shows_the_text_around_the_words() {
        let mut bare = found(None);
        bare.hit.attachment_names.clear();
        bare.hit.recognised = None;

        let line = written(&mail_facts(&bare, Language::English));

        assert_eq!(line, "the text around the words");
    }

    #[test]
    fn the_chips_of_a_mail_are_its_tags_else_the_recognised_kind() {
        let mut mail = found(None);
        assert_eq!(mail_chips(&mail, None, Language::English), ["Strom"]);

        mail.hit.tags.clear();
        assert_eq!(mail_chips(&mail, None, Language::English), ["Invoice"]);
    }

    #[test]
    fn a_sender_is_shown_without_the_address() {
        assert_eq!(sender_name("Ada <ada@example.org>"), "Ada");
        assert_eq!(sender_name("ada@example.org"), "ada@example.org");
    }
}
