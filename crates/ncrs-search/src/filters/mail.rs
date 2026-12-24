//! The mails the index found for the words and the account and mailbox
//! chosen to narrow them. Like the file filters, the index is asked for the
//! words alone and the facets are applied here.

use std::collections::BTreeMap;

use ncrs_index::{MailHit, MailQuery};

use super::parse_snippet;

/// Most mails taken from one answer of the index.
pub const MAIL_HIT_LIMIT: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailFacet {
    Account,
    Mailbox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailFacetValue {
    Account(String),
    Mailbox(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailSelection {
    pub account: Option<String>,
    pub mailbox: Option<String>,
}

impl MailSelection {
    pub fn holds(&self, value: &MailFacetValue) -> bool {
        match value {
            MailFacetValue::Account(name) => self.account.as_ref() == Some(name),
            MailFacetValue::Mailbox(name) => self.mailbox.as_ref() == Some(name),
        }
    }

    fn toggle(&mut self, value: MailFacetValue) {
        let (chosen, name) = match value {
            MailFacetValue::Account(name) => (&mut self.account, name),
            MailFacetValue::Mailbox(name) => (&mut self.mailbox, name),
        };
        *chosen = (chosen.as_ref() != Some(&name)).then_some(name);
    }

    fn clear(&mut self, facet: MailFacet) {
        match facet {
            MailFacet::Account => self.account = None,
            MailFacet::Mailbox => self.mailbox = None,
        }
    }

    /// Whether the mail fits the chosen values, leaving `except` out.
    fn admits(&self, mail: &FoundMail, except: Option<MailFacet>) -> bool {
        let fits = |facet, chosen: &Option<String>, held: &str| {
            except == Some(facet) || chosen.as_deref().is_none_or(|name| name == held)
        };
        fits(MailFacet::Account, &self.account, &mail.hit.account)
            && fits(MailFacet::Mailbox, &self.mailbox, &mail.hit.folder)
    }
}

/// A mail of the answer with the text around the words and where the words stand in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundMail {
    pub hit: MailHit,
    pub snippet: String,
    /// Byte ranges of `snippet`.
    pub marks: Vec<std::ops::Range<usize>>,
}

/// Per facet the values found with the number of mails that have them, most
/// mails first; a chosen value stays in the list even when it is zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailFacetCounts {
    pub accounts: Vec<(String, usize)>,
    pub mailboxes: Vec<(String, usize)>,
}

fn tally<'a>(
    found: impl Iterator<Item = &'a str>,
    chosen: Option<&String>,
) -> Vec<(String, usize)> {
    let mut counted: BTreeMap<String, usize> = BTreeMap::new();
    for name in found.filter(|name| !name.is_empty()) {
        *counted.entry(name.to_owned()).or_insert(0) += 1;
    }
    if let Some(name) = chosen {
        counted.entry(name.clone()).or_insert(0);
    }
    let mut ordered: Vec<(String, usize)> = counted.into_iter().collect();
    ordered.sort_by(|(first_name, first), (second_name, second)| {
        second.cmp(first).then_with(|| first_name.cmp(second_name))
    });
    ordered
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MailFilters {
    words: String,
    found: Vec<FoundMail>,
    selection: MailSelection,
    /// The mails that fit the selection, as positions in `found`.
    shown: Vec<usize>,
    counts: MailFacetCounts,
    busy: bool,
    answered: bool,
    problem: Option<String>,
    /// Answers the question asked last; an older answer is stale.
    asked: u64,
}

impl MailFilters {
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn selection(&self) -> &MailSelection {
        &self.selection
    }

    pub fn counts(&self) -> &MailFacetCounts {
        &self.counts
    }

    /// Whether the index found any mail for the words, before the facets.
    pub fn has_found(&self) -> bool {
        !self.found.is_empty()
    }

    pub fn shown_count(&self) -> usize {
        self.shown.len()
    }

    /// The mail at this place of the list shown.
    pub fn shown_at(&self, place: usize) -> Option<&FoundMail> {
        self.found.get(*self.shown.get(place)?)
    }

    pub fn shown(&self) -> impl Iterator<Item = &FoundMail> {
        self.shown.iter().filter_map(|at| self.found.get(*at))
    }

    /// The question for `words`; blank words ask for nothing.
    pub fn ask(&mut self, words: &str) -> (u64, MailQuery) {
        self.asked = self.asked.wrapping_add(1);
        self.busy = true;
        self.problem = None;
        self.words = words.trim().to_owned();
        let query = MailQuery {
            text: self.words.clone(),
            account: None,
            folder: None,
            limit: MAIL_HIT_LIMIT,
        };
        (self.asked, query)
    }

    /// The index already answered exactly these words.
    pub fn has_answer_for(&self, words: &str) -> bool {
        self.answered && !self.busy && self.problem.is_none() && self.words == words.trim()
    }

    pub fn is_current(&self, asked: u64) -> bool {
        self.asked == asked
    }

    pub fn ran(&mut self, hits: Vec<MailHit>) {
        self.found = hits
            .into_iter()
            .map(|hit| {
                let parsed = hit.snippet.as_deref().map(parse_snippet);
                let (snippet, marks) =
                    parsed.map_or_else(Default::default, |snippet| (snippet.text, snippet.marks));
                FoundMail {
                    hit,
                    snippet,
                    marks,
                }
            })
            .collect();
        self.busy = false;
        self.answered = true;
        self.problem = None;
        self.refilter();
    }

    pub fn failed(&mut self, detail: String) {
        self.busy = false;
        self.answered = false;
        self.problem = Some(detail);
    }

    /// The index changed: the same words are asked again, and the mails stay listed until then.
    pub fn expire_answer(&mut self) {
        self.answered = false;
    }

    /// Forgets the answer, for a search that has no index to ask.
    pub fn clear_answer(&mut self) {
        self.busy = false;
        self.answered = false;
        self.problem = None;
        self.words.clear();
        self.found.clear();
        self.refilter();
    }

    pub fn toggle(&mut self, value: MailFacetValue) {
        self.selection.toggle(value);
        self.refilter();
    }

    pub fn clear(&mut self, facet: MailFacet) {
        self.selection.clear(facet);
        self.refilter();
    }

    fn refilter(&mut self) {
        let selection = &self.selection;
        self.shown = self
            .found
            .iter()
            .enumerate()
            .filter(|(_, mail)| selection.admits(mail, None))
            .map(|(at, _)| at)
            .collect();
        let among = |except| {
            self.found
                .iter()
                .filter(move |mail| selection.admits(mail, Some(except)))
        };
        self.counts = MailFacetCounts {
            accounts: tally(
                among(MailFacet::Account).map(|mail| mail.hit.account.as_str()),
                selection.account.as_ref(),
            ),
            mailboxes: tally(
                among(MailFacet::Mailbox).map(|mail| mail.hit.folder.as_str()),
                selection.mailbox.as_ref(),
            ),
        };
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code: a failing assertion is the signal"
    )]

    use chrono::{TimeZone as _, Utc};
    use ncrs_index::DocumentId;

    use super::*;

    fn hit(id: i64, account: &str, folder: &str) -> MailHit {
        MailHit {
            id: DocumentId::from_number(id),
            account: account.to_owned(),
            folder: folder.to_owned(),
            sender: "Ada".to_owned(),
            subject: format!("Mail {id}"),
            sent_at: Some(Utc.with_ymd_and_hms(2026, 5, 1, 8, 0, 0).unwrap()),
            gone_since: None,
            snippet: None,
            size: None,
            tags: Vec::new(),
            attachment_names: Vec::new(),
            filed_to: None,
            recognised: None,
        }
    }

    fn answered() -> MailFilters {
        let mut filters = MailFilters::default();
        filters.ask("rent");
        filters.ran(vec![
            hit(1, "work", "INBOX"),
            hit(2, "work", "Archive"),
            hit(3, "home", "INBOX"),
        ]);
        filters
    }

    fn ids(filters: &MailFilters) -> Vec<i64> {
        filters.shown().map(|mail| mail.hit.id.number()).collect()
    }

    #[test]
    fn the_account_narrows_the_mails_and_the_mailbox_counts_follow() {
        let mut filters = answered();

        filters.toggle(MailFacetValue::Account("work".to_owned()));

        assert_eq!(ids(&filters), [1, 2]);
        assert_eq!(
            filters.counts().mailboxes,
            [("Archive".to_owned(), 1), ("INBOX".to_owned(), 1)]
        );
        assert_eq!(
            filters.counts().accounts,
            [("work".to_owned(), 2), ("home".to_owned(), 1)],
            "the other accounts stay on offer"
        );
    }

    #[test]
    fn the_mailbox_narrows_across_accounts_and_a_second_toggle_drops_it() {
        let mut filters = answered();

        filters.toggle(MailFacetValue::Mailbox("INBOX".to_owned()));
        assert_eq!(ids(&filters), [1, 3]);

        filters.toggle(MailFacetValue::Mailbox("INBOX".to_owned()));
        assert_eq!(ids(&filters), [1, 2, 3]);
    }

    #[test]
    fn clearing_a_facet_brings_its_mails_back() {
        let mut filters = answered();
        filters.toggle(MailFacetValue::Account("home".to_owned()));
        filters.toggle(MailFacetValue::Mailbox("INBOX".to_owned()));

        filters.clear(MailFacet::Account);

        assert_eq!(ids(&filters), [1, 3]);
        assert!(filters
            .selection()
            .holds(&MailFacetValue::Mailbox("INBOX".to_owned())));
    }

    #[test]
    fn an_answer_stands_for_its_words_only() {
        let mut filters = answered();

        assert!(filters.has_answer_for(" rent "));
        assert!(!filters.has_answer_for("other"));
        let (asked, _query) = filters.ask("other");
        assert!(!filters.has_answer_for("other"), "busy until it answers");
        assert!(filters.is_current(asked));
    }

    #[test]
    fn a_chosen_value_without_mails_stays_in_the_list() {
        let mut filters = answered();
        filters.toggle(MailFacetValue::Mailbox("Gone".to_owned()));

        assert!(ids(&filters).is_empty());
        assert!(filters.counts().mailboxes.contains(&("Gone".to_owned(), 0)));
    }
}
