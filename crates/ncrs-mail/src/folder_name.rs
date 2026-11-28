use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use base64::Engine as _;

const ENGINE: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// A folder as the server names it and as the user reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderName {
    /// What `SELECT` takes.
    pub raw: String,
    pub display: String,
}

impl FolderName {
    pub fn from_raw(raw: &str) -> Self {
        Self {
            raw: raw.to_owned(),
            display: decode_mailbox_name(raw),
        }
    }
}

/// Modified UTF-7 of RFC 3501, 5.1.3. A part that does not decode stays as the server wrote it.
pub fn decode_mailbox_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((plain, after)) = rest.split_once('&') {
        out.push_str(plain);
        out.push_str(&decode_shift(after, &mut rest));
    }
    out.push_str(rest);
    out
}

/// The text of the shift that starts at `after` (the part behind a `&`), and
/// in `rest` what is left behind it.
fn decode_shift<'text>(after: &'text str, rest: &mut &'text str) -> String {
    match after.split_once('-') {
        Some(("", tail)) => {
            *rest = tail;
            "&".to_owned()
        }
        Some((encoded, tail)) => match decode_utf16_base64(encoded) {
            Some(text) => {
                *rest = tail;
                text
            }
            None => {
                *rest = after;
                "&".to_owned()
            }
        },
        None => {
            *rest = after;
            "&".to_owned()
        }
    }
}

fn decode_utf16_base64(encoded: &str) -> Option<String> {
    let bytes = ENGINE.decode(encoded.replace(',', "/")).ok()?;
    if bytes.len() % 2 != 0 {
        return None;
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units = pairs
        .iter()
        .map(|[high, low]| (u16::from(*high) << 8) | u16::from(*low));
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn umlauts_and_the_ampersand_are_decoded() {
        assert_eq!(decode_mailbox_name("Entw&APw-rfe"), "Entwürfe");
        assert_eq!(decode_mailbox_name("&-"), "&");
        assert_eq!(decode_mailbox_name("Tom &- Jerry"), "Tom & Jerry");
        assert_eq!(decode_mailbox_name("&2D3eAA-"), "\u{1F600}");
        assert_eq!(decode_mailbox_name("INBOX/Sent"), "INBOX/Sent");
    }

    #[test]
    fn a_broken_shift_stays_as_written() {
        assert_eq!(decode_mailbox_name("a&b"), "a&b");
        assert_eq!(decode_mailbox_name("a&!!!-b"), "a&!!!-b");
    }

    #[test]
    fn the_raw_name_is_kept_for_select() {
        let folder = FolderName::from_raw("Entw&APw-rfe");
        assert_eq!(
            (folder.raw.as_str(), folder.display.as_str()),
            ("Entw&APw-rfe", "Entwürfe")
        );
    }
}
