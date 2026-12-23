//! The trial run of the rule dialog: the files of a source planned with the
//! rule in place of its stored version, never reading a file the index does
//! not know yet.

use std::path::PathBuf;

use ncrs_index::{Field, RuleId, TargetId};
use ncrs_intake::SortSource;

use super::RuleTry;
use crate::sorting::{
    plan_as, PlanFiles, PlanHow, PlanRequest, ReadUnknown, RowState, SortingAccess,
};

/// Rows a trial lists; the rest is counted.
pub const MAX_SORT_TRY_ROWS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortTryState {
    /// Goes here, below the target; the name has the extension of the file.
    Filed(PathBuf),
    /// The rule fits, but the pattern needs a value the file does not have;
    /// the file stays where it is.
    MissingValue(Field),
    /// The rule fits, but the path it gives is no name every system keeps.
    BadName,
    /// The rule fits, but another file has the place.
    NameTaken(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortTryRow {
    /// Below the source.
    pub relative: PathBuf,
    pub state: SortTryState,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SortTry {
    pub rows: Vec<SortTryRow>,
    /// Rows beyond [`MAX_SORT_TRY_ROWS`].
    pub more: usize,
    /// Files without text: they are asked about, not sorted.
    pub no_text: usize,
    /// Files the rule would file, listed or not.
    pub placed: usize,
    /// Files the rule fits but that stay where they are, listed or not.
    pub stays: usize,
}

/// Plans `source` with `candidate` as a rule of `target`. A source the rule
/// cannot reach (it does not file into `target`) has no rows.
pub fn try_in_target(
    access: &SortingAccess,
    source: &SortSource,
    target: &TargetId,
    candidate: RuleTry,
) -> Result<SortTry, String> {
    let request = PlanRequest {
        source: source.clone(),
        files: PlanFiles::All,
        read: ReadUnknown::No,
    };
    let how = PlanHow {
        candidate: Some((target, &candidate)),
        ..PlanHow::default()
    };
    let (plan, candidate_id) = plan_as(access, &request, how)?;
    let is_tried = |rule: RuleId| Some(rule) == candidate_id;
    let mut tried = SortTry::default();
    for row in plan.rows {
        let state = match row.state {
            RowState::NoText => {
                tried.no_text += 1;
                continue;
            }
            RowState::Place(place) if is_tried(place.rule) => SortTryState::Filed(place.relative),
            RowState::Several(places) => {
                match places.into_iter().find(|place| is_tried(place.rule)) {
                    Some(place) => SortTryState::Filed(place.relative),
                    None => continue,
                }
            }
            RowState::NameTaken { place, .. } if is_tried(place.rule) => {
                SortTryState::NameTaken(place.relative)
            }
            RowState::MissingValue { rule, field, .. } if is_tried(rule) => {
                SortTryState::MissingValue(field)
            }
            RowState::BadName { rule, .. } if is_tried(rule) => SortTryState::BadName,
            _ => continue,
        };
        match state {
            SortTryState::Filed(_) => tried.placed += 1,
            SortTryState::MissingValue(_) | SortTryState::BadName | SortTryState::NameTaken(_) => {
                tried.stays += 1;
            }
        }
        if tried.rows.len() < MAX_SORT_TRY_ROWS {
            tried.rows.push(SortTryRow {
                relative: row.relative,
                state,
            });
        } else {
            tried.more += 1;
        }
    }
    Ok(tried)
}
