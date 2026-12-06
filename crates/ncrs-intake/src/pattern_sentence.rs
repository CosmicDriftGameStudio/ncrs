//! A filing pattern as a sentence, and the block a mistyped name most likely meant.

use ncrs_i18n::{fill_template, Language, Msg};

use crate::pattern_words::block_name;
use crate::FILING_PLACEHOLDERS;

/// How far a typed block name may be from a real one and still be taken for it.
const MAX_TYPO_DISTANCE: usize = 2;

/// One part of a segment: the words of a block, or text typed into the pattern.
enum Piece {
    Block(&'static str),
    Text(String),
}

fn pieces(segment: &str, lang: Language) -> Vec<Piece> {
    let with_date = segment.replace("{year}{month}{day}", "{date}");
    let mut found = Vec::new();
    let mut rest = with_date.as_str();
    while let Some((before, from)) = rest.split_once('{') {
        push_text(&mut found, before);
        match from.split_once('}') {
            Some((name, after)) => {
                if let Some(label) = block_name(name, lang) {
                    found.push(Piece::Block(label));
                }
                rest = after;
            }
            None => rest = from,
        }
    }
    push_text(&mut found, rest);
    found
}

fn push_text(found: &mut Vec<Piece>, text: &str) {
    let trimmed = text.trim_matches(['_', '-', ' ', '}']);
    if !trimmed.is_empty() {
        found.push(Piece::Text(trimmed.to_owned()));
    }
}

fn joined(pieces: &[Piece], lang: Language) -> String {
    let words: Vec<&str> = pieces
        .iter()
        .map(|piece| match piece {
            Piece::Block(label) => label,
            Piece::Text(text) => text.as_str(),
        })
        .collect();
    match words.split_last() {
        Some((last, first)) if !first.is_empty() => format!(
            "{}{}{last}",
            first.join(", "),
            lang.text(Msg::FilingPiecesSentenceAnd)
        ),
        Some((last, _)) => (*last).to_owned(),
        None => String::new(),
    }
}

fn folder_phrase(segment: &str, lang: Language) -> Option<String> {
    let parts = pieces(segment, lang);
    match parts.as_slice() {
        [] => None,
        [Piece::Text(name)] => Some(fill_template(
            lang.text(Msg::FilingPiecesSentenceFolder),
            &[("{name}", name)],
        )),
        [Piece::Block(label)] => Some(fill_template(
            lang.text(Msg::FilingPiecesSentenceFolderPer),
            &[("{field}", label)],
        )),
        _ => Some(fill_template(
            lang.text(Msg::FilingPiecesSentenceFolderFrom),
            &[("{fields}", &joined(&parts, lang))],
        )),
    }
}

/// The pattern as a whole sentence, for example "Ordner Rechnungen, darin ein
/// Ordner je Jahr; der Dateiname aus Datum und Art." Empty for an empty pattern.
pub fn pattern_sentence(pattern: &str, lang: Language) -> String {
    let (folders, file_name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
    let mut outside_in = folders
        .split('/')
        .filter_map(|segment| folder_phrase(segment, lang))
        .collect::<Vec<_>>()
        .into_iter();
    let folder_part = outside_in.next().map(|first| {
        outside_in.fold(first, |outer, inner| {
            fill_template(
                lang.text(Msg::FilingPiecesSentenceInside),
                &[("{outer}", &outer), ("{inner}", &inner)],
            )
        })
    });
    let name_pieces = pieces(file_name, lang);
    let name_part = (!name_pieces.is_empty()).then(|| {
        fill_template(
            lang.text(Msg::FilingPiecesSentenceFileName),
            &[("{fields}", &joined(&name_pieces, lang))],
        )
    });
    let sentence = match (folder_part, name_part) {
        (Some(folder_text), Some(name)) => fill_template(
            lang.text(Msg::FilingPiecesSentenceWithFileName),
            &[("{folders}", &folder_text), ("{file_name}", &name)],
        ),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => return String::new(),
    };
    let mut chars = sentence.chars();
    let capitalized = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect::<String>())
        .unwrap_or_default();
    format!("{capitalized}.")
}

/// The block a typed name was most likely meant to be: the name or its label
/// in either language, up to a typo or two. `None` when nothing is near.
pub fn closest_block(typed: &str) -> Option<&'static str> {
    let needle = typed.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    FILING_PLACEHOLDERS
        .iter()
        .filter_map(|&name| {
            [
                Some(name),
                block_name(name, Language::German),
                block_name(name, Language::English),
            ]
            .into_iter()
            .flatten()
            .map(|candidate| distance(&needle, &candidate.to_lowercase()))
            .min()
            .map(|nearest| (nearest, name))
        })
        .filter(|(nearest, _)| {
            *nearest <= MAX_TYPO_DISTANCE.min(needle.chars().count().div_euclid(2))
        })
        .min_by_key(|(nearest, _)| *nearest)
        .map(|(_, name)| name)
}

/// Edits (insert, delete, change) between two words.
fn distance(left: &str, right: &str) -> usize {
    let right_chars: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right_chars.len()).collect();
    for (at, left_char) in left.chars().enumerate() {
        let mut next = vec![at + 1];
        for (right_char, (diagonal, above)) in
            right_chars.iter().zip(row.iter().zip(row.iter().skip(1)))
        {
            let cost = usize::from(left_char != *right_char);
            let left_cell = next.last().copied().unwrap_or(at + 1);
            next.push((diagonal + cost).min(above + 1).min(left_cell + 1));
        }
        row = next;
    }
    row.last().copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pattern_reads_as_a_sentence() {
        assert_eq!(
            pattern_sentence("Rechnungen/{year}/{date}_{kind}", Language::German),
            "Ordner Rechnungen, darin ein Ordner je Jahr; der Dateiname aus Datum und Art."
        );
        assert_eq!(
            pattern_sentence("{year}/{sender}/", Language::German),
            "Ein Ordner je Jahr, darin ein Ordner je Absender."
        );
        assert_eq!(
            pattern_sentence("{year}/{date}_{kind}", Language::German),
            "Ein Ordner je Jahr; der Dateiname aus Datum und Art."
        );
        assert_eq!(pattern_sentence("", Language::German), "");
    }

    #[test]
    fn no_pattern_leaves_a_brace_in_the_sentence() {
        for lang in [Language::English, Language::German] {
            for name in FILING_PLACEHOLDERS {
                let sentence = pattern_sentence(&format!("x{{{name}}}/{{{name}}}_{{nope}}"), lang);
                assert!(!sentence.contains(['{', '}']), "{sentence}");
            }
        }
    }

    #[test]
    fn a_mistyped_block_finds_the_block_it_meant() {
        assert_eq!(closest_block("absender"), Some("sender"));
        assert_eq!(closest_block("Jahr"), Some("year"));
        assert_eq!(closest_block("yeer"), Some("year"));
        assert_eq!(closest_block("Empfaenger"), Some("recipient"));
        assert_eq!(closest_block("zzzzzz"), None);
        assert_eq!(closest_block(""), None);
    }
}

#[cfg(test)]
mod original_name_tests {
    use super::*;

    #[test]
    fn the_sentence_names_the_original_name_without_braces() {
        for lang in [Language::English, Language::German] {
            let sentence = pattern_sentence("{year}/{date}_{original}", lang);
            assert!(!sentence.contains(['{', '}']), "{sentence}");
        }
        assert!(pattern_sentence("{year}/{original}", Language::German).contains("Originalname"));
    }
}
