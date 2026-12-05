//! What the user answered to the questions of the running transfer so far, and
//! what the open question knows about the folders that meet.

use ncrs_fs::transfer::OnConflict;

use crate::transfer::same_names::Overlap;

/// What happened to the entry the question was about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Kept,
    KeptBoth,
    Replaced,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub name: String,
    pub folder: bool,
    pub outcome: Outcome,
}

/// The answers of this transfer, in the order given.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Decisions {
    pub rows: Vec<Decision>,
    pub list_open: bool,
}

impl Decisions {
    pub fn record(&mut self, name: String, folder: bool, answer: OnConflict) {
        let outcome = match answer {
            OnConflict::Overwrite | OnConflict::OverwriteIfNewer => Outcome::Replaced,
            OnConflict::KeepBoth => Outcome::KeptBoth,
            OnConflict::Skip | OnConflict::Fail => Outcome::Kept,
        };
        self.rows.push(Decision {
            name,
            folder,
            outcome,
        });
    }

    pub fn count(&self, folder: bool, outcome: Outcome) -> usize {
        self.rows
            .iter()
            .filter(|row| row.folder == folder && row.outcome == outcome)
            .count()
    }
}

/// What the open conflict dialog adds to the name: where in the row of
/// conflicts it stands and what the two folders have in common.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConflictContext {
    /// How many names of the selection the target had at the start; 0 when
    /// that was not counted.
    pub total: usize,
    /// The folders that meet, once the walk is done.
    pub overlap: Option<Overlap>,
    /// The walk was tried and gave up, or has not come back yet.
    pub overlap_missing: bool,
    pub list_open: bool,
    /// The numbered name the coming entry would get when both are kept; only
    /// where the target is a local folder.
    pub keep_both_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_counted_by_what_happened_and_by_files_and_folders() {
        let mut decisions = Decisions::default();
        decisions.record("a.txt".into(), false, OnConflict::Skip);
        decisions.record("b.txt".into(), false, OnConflict::OverwriteIfNewer);
        decisions.record("c.txt".into(), false, OnConflict::KeepBoth);
        decisions.record("d".into(), true, OnConflict::Overwrite);
        assert_eq!(decisions.count(false, Outcome::Kept), 1);
        assert_eq!(decisions.count(false, Outcome::Replaced), 1);
        assert_eq!(decisions.count(false, Outcome::KeptBoth), 1);
        assert_eq!(decisions.count(true, Outcome::Replaced), 1);
        assert_eq!(decisions.count(true, Outcome::Kept), 0);
    }
}
