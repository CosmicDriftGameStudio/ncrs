//! What the user answered to the questions of the running transfer so far.

use ncrs_fs::transfer::OnConflict;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub name: String,
    pub folder: bool,
    pub answer: OnConflict,
}

/// The answers of this transfer, in the order given.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Decisions {
    pub rows: Vec<Decision>,
    pub list_open: bool,
}

impl Decisions {
    pub fn count(&self, folder: bool, answer: OnConflict) -> usize {
        self.rows
            .iter()
            .filter(|row| row.folder == folder && row.answer == answer)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_counted_by_what_happened_and_by_files_and_folders() {
        let mut decisions = Decisions::default();
        for (name, folder, answer) in [
            ("a.txt", false, OnConflict::Skip),
            ("b.txt", false, OnConflict::Overwrite),
            ("c.txt", false, OnConflict::KeepBoth),
            ("d", true, OnConflict::Overwrite),
        ] {
            decisions.rows.push(Decision {
                name: name.into(),
                folder,
                answer,
            });
        }
        assert_eq!(decisions.count(false, OnConflict::Skip), 1);
        assert_eq!(decisions.count(false, OnConflict::Overwrite), 1);
        assert_eq!(decisions.count(false, OnConflict::KeepBoth), 1);
        assert_eq!(decisions.count(true, OnConflict::Overwrite), 1);
        assert_eq!(decisions.count(true, OnConflict::Skip), 0);
    }
}
