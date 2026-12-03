//! The second line of a mail in the list for a mail whose attachment was filed: what Hermes
//! recognised, the rule and where the file went, and where the mail went.

use std::path::Path;

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::{ellipsize_keeping_folder, home_relative};

const SEPARATOR: &str = " \u{b7} ";
/// A long target path keeps its end, so the folder the file lies in stays readable.
const PLACE_CHARS: usize = 48;

pub(in crate::live) struct SecondLine<'a> {
    pub recognized: Vec<String>,
    pub rule_name: Option<&'a str>,
    pub file: &'a Path,
    pub mail_moved_to: Option<(&'a str, &'a str)>,
}

pub(in crate::live) fn second_line(facts: &SecondLine<'_>, home: &Path, lang: Language) -> String {
    let mut parts = Vec::new();
    if !facts.recognized.is_empty() {
        parts.push(fill_template(
            lang.text(Msg::MailViewRecognized),
            &[("{details}", &facts.recognized.join(SEPARATOR))],
        ));
    }
    let (rule_text, place) = match (facts.rule_name, facts.file.parent()) {
        (Some(name), Some(folder)) => (
            Some(fill_template(
                lang.text(Msg::MailViewStateRule),
                &[("{name}", name)],
            )),
            folder,
        ),
        _ => (None, facts.file),
    };
    let arrow = format!(
        "\u{2192} {}",
        ellipsize_keeping_folder(&home_relative(place, home), PLACE_CHARS)
    );
    parts.push(match rule_text {
        Some(text) => format!("{text} {arrow}"),
        None => arrow,
    });
    if let Some((account, folder)) = facts.mail_moved_to {
        parts.push(fill_template(
            lang.text(Msg::ActivityPageMailMovedTo),
            &[("{account}", account), ("{folder}", folder)],
        ));
    }
    parts.join(SEPARATOR)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ncrs_i18n::Language;
    use ncrs_ui_kit::snapshot_support::native_separators;

    use super::{second_line, SecondLine};

    const HOME: &str = "/Users/m";
    const FILE: &str = "/Users/m/Documents/Rechnungen/2026/2026-11-21 Hetzner Rechnung.pdf";

    #[test]
    fn a_file_filed_by_hand_shows_where_it_lies() {
        let line = second_line(
            &SecondLine {
                recognized: Vec::new(),
                rule_name: None,
                file: Path::new(&native_separators(FILE)),
                mail_moved_to: None,
            },
            Path::new(&native_separators(HOME)),
            Language::German,
        );
        assert_eq!(
            line,
            native_separators("\u{2192} ~/Documents/Rechnungen/2026/2026-11-21 H\u{2026}ung.pdf")
        );
    }

    #[test]
    fn a_short_place_is_shown_whole() {
        let line = second_line(
            &SecondLine {
                recognized: Vec::new(),
                rule_name: None,
                file: Path::new(&native_separators("/Users/m/Documents/Scan.pdf")),
                mail_moved_to: None,
            },
            Path::new(&native_separators(HOME)),
            Language::German,
        );
        assert_eq!(line, native_separators("\u{2192} ~/Documents/Scan.pdf"));
    }

    #[test]
    fn a_rule_names_the_folder_and_the_mail_move_closes_the_line() {
        let line = second_line(
            &SecondLine {
                recognized: vec!["Rechnung".to_owned(), "64,00 EUR".to_owned()],
                rule_name: Some("Telekom"),
                file: Path::new(&native_separators(FILE)),
                mail_moved_to: Some(("Privat", "Rechnungen")),
            },
            Path::new(&native_separators(HOME)),
            Language::German,
        );
        assert_eq!(
            line,
            native_separators("Erkannt: Rechnung \u{b7} 64,00 EUR \u{b7} Regel Telekom \u{2192} ~/Documents/Rechnungen/2026 \u{b7} Mail nach Privat \u{203a} Rechnungen")
        );
    }
}
