//! The questions the watched sources leave. They live in the index; which
//! source one belongs to is told from where its file lies.

use std::path::{Path, PathBuf};

use ncrs_fs::search::PathFilter;
use ncrs_fs::transfer::Progress;
use ncrs_index::{DocumentId, ReviewReason, TargetId};
use ncrs_intake::SortSource;

use super::access::SortingAccess;
use super::decider::places_of;
use super::error::SortError;
use super::plan_run::{filter_of, plan_as, source_root, PlanFiles, PlanRequest, WATCHED};
use super::read_unknown::ReadUnknown;
use super::run::{close_question, run_as, RunEntry, RunPlace, RunRequest, SortReport};
use super::run_log::RunStart;
use super::{RowPlace, RowState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub document: DocumentId,
    pub path: PathBuf,
    pub kind: QuestionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionKind {
    NoText,
    /// The places the rules name now; none when no rule names one any more.
    SeveralTargets(Vec<RowPlace>),
}

/// The open questions about files that are still in the source. A source that
/// cannot be reached has none for now.
pub fn open_questions(
    access: &SortingAccess,
    source: &SortSource,
) -> Result<Vec<Question>, SortError> {
    let open = asked(access, source)?;
    let several: Vec<PathBuf> = open
        .iter()
        .filter(|found| found.reason == ReviewReason::SeveralTargets)
        .map(|found| found.path.clone())
        .collect();
    let rows = if several.is_empty() {
        Vec::new()
    } else {
        let request = PlanRequest {
            source: source.clone(),
            files: PlanFiles::Listed(several),
            read: ReadUnknown::No,
        };
        plan_as(access, &request, WATCHED)?.0.rows
    };
    let places_at = |path: &Path| {
        let found_row = rows.iter().find(|row| row.path == path);
        found_row.map_or_else(Vec::new, |row| places_of(&row.state).to_vec())
    };
    Ok(open
        .into_iter()
        .map(|found| Question {
            kind: if found.reason == ReviewReason::NoText {
                QuestionKind::NoText
            } else {
                QuestionKind::SeveralTargets(places_at(&found.path))
            },
            document: found.document,
            path: found.path,
        })
        .collect())
}

/// How many `open_questions` there are; decides nothing anew.
pub fn question_count(access: &SortingAccess, source: &SortSource) -> Result<usize, SortError> {
    Ok(asked(access, source)?.len())
}

/// The file stays where it is and is not asked about again.
pub fn leave(access: &SortingAccess, document: DocumentId) -> Result<(), SortError> {
    access.with_index(|index| close_question(index, document))
}

/// Files the document of a question into `places`; the question is closed only
/// when every place worked. `name` is what the history calls the run.
pub fn answer<P: Progress>(
    access: &SortingAccess,
    source: &SortSource,
    document: DocumentId,
    places: Vec<(TargetId, PathBuf)>,
    name: &str,
    progress: &mut P,
) -> Result<SortReport, SortError> {
    let found = access
        .with_index(|index| Ok(index.document(document)?))?
        .ok_or_else(|| SortError::Failed("the document is gone".to_owned()))?;
    // Only the rule's count hangs on this: a plan that cannot be made leaves
    // the places without a rule, and the run tells what is wrong.
    let offer = PlanRequest {
        source: source.clone(),
        files: PlanFiles::Listed(vec![found.path.clone()]),
        read: ReadUnknown::No,
    };
    let rows = plan_as(access, &offer, WATCHED).map_or_else(|_| Vec::new(), |(plan, _)| plan.rows);
    let state = rows
        .iter()
        .find(|row| row.path == found.path)
        .map_or(&RowState::NoRule, |row| &row.state);
    let run_places = places
        .into_iter()
        .map(|(target, relative)| RunPlace::chosen(target, relative, state))
        .collect();
    let request = RunRequest {
        name: name.to_owned(),
        source: source.clone(),
        entries: vec![RunEntry {
            path: found.path,
            hash: found.hash,
            document: Some(document),
            places: run_places,
        }],
        transfer: source.transfer,
    };
    run_as(access, &request, RunStart::Answer, progress)
}

struct Asked {
    document: DocumentId,
    path: PathBuf,
    reason: ReviewReason,
}

fn asked(access: &SortingAccess, source: &SortSource) -> Result<Vec<Asked>, SortError> {
    let Ok(root) = source_root(source) else {
        return Ok(Vec::new());
    };
    let filter = filter_of(source, &root)?;
    let nested = access.targets_below(&root);
    let mut open = access.with_index(|index| {
        let mut open = Vec::new();
        for entry in index.open_reviews()? {
            if !matches!(
                entry.reason,
                ReviewReason::NoText | ReviewReason::SeveralTargets
            ) {
                continue;
            }
            if let Some(document) = index.document(entry.document_id)? {
                open.push(Asked {
                    document: document.id,
                    path: document.path,
                    reason: entry.reason,
                });
            }
        }
        Ok(open)
    })?;
    open.retain(|found| belongs(&filter, &nested, &found.path));
    Ok(open)
}

fn belongs(filter: &PathFilter, nested: &[PathBuf], path: &Path) -> bool {
    filter.admits_file(path)
        && !nested.iter().any(|folder| path.starts_with(folder))
        && path.is_file()
}
