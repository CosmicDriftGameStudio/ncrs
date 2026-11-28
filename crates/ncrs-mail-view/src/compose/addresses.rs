//! Addresses as people type them: `Name <a@b>`, `"Name, Dr." <a@b>` or a bare address,
//! separated by commas or semicolons.

/// One recipient: the name when there is one, and the address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub name: Option<String>,
    pub address: String,
}

fn is_separator(character: char) -> bool {
    character == ',' || character == ';'
}

/// The pieces between the separators outside quotes and angle brackets.
fn pieces(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut in_quotes = false;
    let mut in_angle = false;
    let mut start = 0;
    for (place, character) in text.char_indices() {
        match character {
            '"' => in_quotes = !in_quotes,
            '<' if !in_quotes => in_angle = true,
            '>' if !in_quotes => in_angle = false,
            separator if is_separator(separator) && !in_quotes && !in_angle => {
                found.push(text.get(start..place).unwrap_or_default());
                start = place + separator.len_utf8();
            }
            _ => {}
        }
    }
    found.push(text.get(start..).unwrap_or_default());
    found
}

fn looks_like_address(address: &str) -> bool {
    let Some((local, domain)) = address.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !address.chars().any(char::is_whitespace)
}

fn parse_piece(piece: &str) -> Option<Parsed> {
    let trimmed = piece.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let (Some(open), Some(close)) = (trimmed.rfind('<'), trimmed.rfind('>')) {
        if open < close {
            let name = trimmed
                .get(..open)
                .unwrap_or_default()
                .trim()
                .trim_matches('"')
                .trim()
                .to_owned();
            let address = trimmed.get(open + 1..close).unwrap_or_default().trim();
            return Some(Parsed {
                name: (!name.is_empty()).then_some(name),
                address: address.to_owned(),
            });
        }
    }
    Some(Parsed {
        name: None,
        address: trimmed.to_owned(),
    })
}

/// Every recipient of `text`; the first piece that is not an address is the error.
pub fn parse_list(text: &str) -> Result<Vec<Parsed>, String> {
    let mut found = Vec::new();
    for piece in pieces(text) {
        let Some(parsed) = parse_piece(piece) else {
            continue;
        };
        if !looks_like_address(&parsed.address) {
            return Err(piece.trim().to_owned());
        }
        found.push(parsed);
    }
    Ok(found)
}

/// Every piece that is an address; what is not one is left out.
pub fn parse_lenient(text: &str) -> Vec<Parsed> {
    pieces(text)
        .into_iter()
        .filter_map(parse_piece)
        .filter(|parsed| looks_like_address(&parsed.address))
        .collect()
}

/// What is typed after the last separator: the part that is proposals are made for.
pub fn fragment(text: &str) -> &str {
    pieces(text).last().map_or("", |last| last.trim())
}

/// `text` with its last piece replaced by the recipient and a separator after it.
pub fn with_picked(text: &str, name: &str, address: &str) -> String {
    let kept: Vec<&str> = pieces(text);
    let before: Vec<String> = kept
        .iter()
        .take(kept.len().saturating_sub(1))
        .map(|piece| piece.trim().to_owned())
        .filter(|piece| !piece.is_empty())
        .collect();
    let shown = shown_recipient(name, address);
    let mut joined = before.join(", ");
    if !joined.is_empty() {
        joined.push_str(", ");
    }
    joined.push_str(&shown);
    joined.push_str(", ");
    joined
}

/// `Name <a@b>`, the name in quotes when it holds a separator; the bare address without a name.
pub fn shown_recipient(raw_name: &str, address: &str) -> String {
    // The name comes from a stranger's mail; a quote or angle bracket in it
    // would let the parser read extra recipients out of it.
    let cleaned: String = raw_name
        .chars()
        .filter(|character| !matches!(character, '"' | '\\' | '<' | '>') && !character.is_control())
        .collect();
    let name = cleaned.trim();
    if name.is_empty() {
        return address.to_owned();
    }
    if name.chars().any(is_separator) {
        format!("\"{name}\" <{address}>")
    } else {
        format!("{name} <{address}>")
    }
}

/// The address a mail was sent from, whatever the head around it looks like, lower case.
pub fn bare_address(text: &str) -> String {
    parse_piece(text).map_or_else(String::new, |parsed| parsed.address.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_with_names_quotes_and_a_bare_address_is_split() {
        let found = parse_list(
            "Steuerbüro Lange <kanzlei@lange.example>, \"Meier, Dr.\" <m@x.example>; a@b.example",
        )
        .unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[1].name.as_deref(), Some("Meier, Dr."));
        assert_eq!(found[2].address, "a@b.example");
    }

    #[test]
    fn a_piece_that_is_no_address_is_named() {
        assert_eq!(parse_list("a@b.example, Lange"), Err("Lange".to_owned()));
    }

    #[test]
    fn picking_replaces_the_last_piece() {
        assert_eq!(
            with_picked(
                "a@b.example, Steu",
                "Steuerbüro Lange",
                "kanzlei@lange.example"
            ),
            "a@b.example, Steuerbüro Lange <kanzlei@lange.example>, "
        );
        assert_eq!(fragment("a@b.example, Steu"), "Steu");
    }

    #[test]
    fn a_sender_name_cannot_smuggle_in_another_recipient() {
        let shown = shown_recipient("x\", evil@attacker.example, \"", "kanzlei@lange.example");
        let found = parse_list(&shown).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].address, "kanzlei@lange.example");
    }
}
