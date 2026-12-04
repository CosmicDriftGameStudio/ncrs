use ncrs_index::decode_mailbox_name;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_raw_name_is_kept_for_select() {
        let folder = FolderName::from_raw("Entw&APw-rfe");
        assert_eq!(
            (folder.raw.as_str(), folder.display.as_str()),
            ("Entw&APw-rfe", "Entwürfe")
        );
    }
}
