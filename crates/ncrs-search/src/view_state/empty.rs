//! When a finished search found nothing: what the box of the empty result offers to do about it.

use super::SearchView;
use crate::engine::SearchError;
use crate::filters::Facet;
use crate::message::SearchMessage;

/// What the green button of the box of an empty result does, and what Enter does on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyFix {
    /// The text is not a valid regular expression: search it as typed.
    SearchLiterally,
    /// One filter is set: search without it.
    DropFacet(Facet),
    /// Several filters are set: search without them all.
    DropAllFilters,
}

impl SearchView {
    /// A finished search that looked at something and listed nothing.
    pub fn is_empty_result(&self) -> bool {
        let nothing_asked = self.names.trim().is_empty() && self.content_text().is_empty();
        let files_done = !self.origin.includes_files() || self.totals.is_some();
        self.row_count() == 0
            && !self.folder_missing
            && !nothing_asked
            && !self.running
            && !self.mail.is_busy()
            && files_done
    }

    /// The reason the checker gives when the text is not a valid regular expression.
    pub fn invalid_regex(&self) -> Option<&str> {
        match self.error.as_ref()? {
            SearchError::Regex(reason) => Some(reason),
            SearchError::Glob { .. } | SearchError::Empty => None,
        }
    }

    /// The filters set on the files, each with the facet it belongs to.
    pub fn chosen_facets(&self) -> Vec<Facet> {
        let Some(filters) = self.filters.as_ref().filter(|_| self.is_filtered()) else {
            return Vec::new();
        };
        let chosen = filters.selection();
        let mut facets = Vec::new();
        if chosen.kind.is_some() {
            facets.push(Facet::Kind);
        }
        if chosen.year.is_some() {
            facets.push(Facet::Year);
        }
        if chosen.sender.is_some() {
            facets.push(Facet::Sender);
        }
        if chosen.recipient.is_some() {
            facets.push(Facet::Recipient);
        }
        if !chosen.tags.is_empty() {
            facets.push(Facet::Tags);
        }
        facets
    }

    /// The one thing that most likely brings hits, `None` when the box has no such button.
    pub fn empty_fix(&self) -> Option<EmptyFix> {
        // Mails can be listed next to a pattern that does not compile: then there is no box.
        if self.row_count() > 0 {
            return None;
        }
        if self.invalid_regex().is_some() {
            return Some(EmptyFix::SearchLiterally);
        }
        if !self.is_empty_result() {
            return None;
        }
        match self.chosen_facets().as_slice() {
            [] => None,
            [only] => Some(EmptyFix::DropFacet(*only)),
            _ => Some(EmptyFix::DropAllFilters),
        }
    }
}

impl EmptyFix {
    /// What the button sends.
    pub fn message(self) -> SearchMessage {
        match self {
            Self::SearchLiterally => SearchMessage::ToggleRegex,
            Self::DropFacet(facet) => SearchMessage::ClearFacet(facet),
            Self::DropAllFilters => SearchMessage::ClearFilters,
        }
    }
}

/// What the checker says of a pattern that does not compile: the reason, and the pattern with
/// the column of the fault when the message has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexProblem {
    pub reason: String,
    pub pattern: Option<(String, usize)>,
}

/// Indent the checker puts before the pattern and the caret line.
const CHECKER_INDENT: usize = 4;

impl RegexProblem {
    /// Reads the message of the checker: `regex parse error:`, the pattern, a line with `^` under
    /// the fault, then `error: <reason>`. Any other text is the reason as it stands.
    pub fn parse(message: &str) -> Self {
        let lines: Vec<&str> = message.lines().collect();
        let reason = lines
            .iter()
            .rev()
            .find_map(|line| line.strip_prefix("error: "))
            .unwrap_or(message)
            .trim()
            .to_owned();
        let pattern = lines
            .iter()
            .position(|line| line.trim_start().starts_with('^'))
            .and_then(|caret| {
                let text = lines.get(caret.checked_sub(1)?)?.get(CHECKER_INDENT..)?;
                let column = lines.get(caret)?.find('^')?.checked_sub(CHECKER_INDENT)?;
                Some((text.to_owned(), column))
            });
        Self { reason, pattern }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_and_the_place_of_the_fault_come_out_of_the_checker_message() {
        let problem = RegexProblem::parse(
            "regex parse error:\n    Rech(nung\n         ^\nerror: unclosed group",
        );
        assert_eq!(problem.reason, "unclosed group");
        assert_eq!(problem.pattern, Some(("Rech(nung".to_owned(), 5)));
    }

    #[test]
    fn a_message_without_the_checker_layout_is_the_reason() {
        let problem = RegexProblem::parse("boom");
        assert_eq!(problem.reason, "boom");
        assert_eq!(problem.pattern, None);
    }
}
