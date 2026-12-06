//! The lines under the pattern field that tell what its building blocks are.

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_intake::{block_label, FILE_NAME_PLACEHOLDERS, FILING_PLACEHOLDERS};

use crate::rule_form::chip_text;

fn what_it_is(name: &str) -> Option<Msg> {
    Some(match name {
        "year" => Msg::RulesBlockHintYear,
        "month" => Msg::RulesBlockHintMonth,
        "day" => Msg::RulesBlockHintDay,
        "date" => Msg::RulesBlockHintDate,
        "sender" => Msg::RulesBlockHintSender,
        "recipient" => Msg::RulesBlockHintRecipient,
        "number" => Msg::RulesBlockHintNumber,
        "kind" => Msg::RulesBlockHintKind,
        "original" => Msg::RulesBlockHintOriginal,
        _ => return None,
    })
}

/// "Datum: Datum aus dem Dokument, z. B. 2026-11-03 · im Muster {date}".
pub(in crate::ui) fn block_hint(name: &str, lang: Language) -> Option<String> {
    let what = what_it_is(name)?;
    Some(fill_template(
        lang.text(Msg::RulesBlockHint),
        &[
            ("{label}", block_label(name, lang).unwrap_or(name)),
            ("{what}", lang.text(what)),
            ("{block}", &chip_text(name)),
        ],
    ))
}

/// The blocks the pattern uses with the word for each: "im Feld: Jahr = {year} · Art = {kind}".
pub(in crate::ui) fn blocks_legend(pattern: &str, lang: Language) -> Option<String> {
    let used: Vec<String> = FILING_PLACEHOLDERS
        .iter()
        .chain(&FILE_NAME_PLACEHOLDERS)
        .filter(|&&name| pattern.contains(&chip_text(name)))
        .map(|&name| {
            format!(
                "{} = {}",
                block_label(name, lang).unwrap_or(name),
                chip_text(name)
            )
        })
        .collect();
    (!used.is_empty()).then(|| {
        fill_template(
            lang.text(Msg::RulesBlockLegend),
            &[("{blocks}", &used.join(" · "))],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_names_the_word_the_example_and_the_stored_block() {
        assert_eq!(
            block_hint("date", Language::German).as_deref(),
            Some("Datum: Datum aus dem Dokument, z. B. 2026-11-03 · im Muster {date}")
        );
    }

    #[test]
    fn the_legend_lists_only_the_blocks_in_use() {
        assert_eq!(
            blocks_legend("{year}/{date}_{kind}", Language::German).as_deref(),
            Some("im Feld: Jahr = {year} · Datum = {date} · Art = {kind}")
        );
        assert_eq!(blocks_legend("Rechnungen", Language::German), None);
    }
}
