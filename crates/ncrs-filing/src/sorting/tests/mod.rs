use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ncrs_fs::transfer::Counting;
use ncrs_index::{ConditionKind, DocumentFields, FieldOrigin, Index, RuleId, RuleOrigin};
use ncrs_intake::{LocationTransfer, OnNoText, OnSeveralTargets, SortSource, TextChain};

use super::test_support::{id, rule_spec, Setup};
use super::watched::Volume;
use super::*;
use crate::reading_support::ReadProgress;

mod filing;
mod mail;
mod mail_suggest;
mod planning;
mod rule_hits;
mod suggest;
mod watching;

impl Setup {
    /// Everything the plan has a place for.
    fn run(&self, source: &SortSource) -> Result<SortReport, SortError> {
        let plan = self.plan(source);
        run(&self.access, &request_of(source, &plan), &mut Counting)
    }

    /// `watch` of a source whose drive is there or not.
    fn watch_drive(&self, source: &SortSource, is_mounted: impl Fn() -> bool) -> WatchedReport {
        self.watch_volume(
            source,
            Volume {
                is_mounted: |_: &Path| is_mounted(),
                is_own: super::ready::is_on_own_volume,
            },
        )
    }

    /// The first look at the source, then what the pipeline does with the
    /// files written since.
    fn watch_after_reading(&self, source: &SortSource) -> WatchedReport {
        self.plan(source);
        self.watch(source)
    }

    fn watch_volume(
        &self,
        source: &SortSource,
        volume: Volume<impl Fn(&Path) -> bool, impl Fn(&Path) -> Option<bool>>,
    ) -> WatchedReport {
        super::watched::watch_with(
            &self.access,
            source,
            &WatchedFiles::All,
            None,
            "watched",
            &mut Counting,
            volume,
        )
        .unwrap()
    }
}

fn request_of(source: &SortSource, plan: &SortPlan) -> RunRequest {
    let entries = plan
        .rows
        .iter()
        .filter_map(|row| {
            let places = match &row.state {
                RowState::Place(place) => std::slice::from_ref(place),
                RowState::Several(places) => places.as_slice(),
                _ => return None,
            };
            Some(RunEntry {
                path: row.path.clone(),
                hash: row.hash?,
                document: row.document,
                places: places.iter().map(RunPlace::from).collect(),
            })
        })
        .collect();
    RunRequest {
        name: "sorted".to_owned(),
        source: source.clone(),
        entries,
        transfer: source.transfer,
    }
}

/// A place typed in, which no rule named.
fn typed(target: &str, relative: impl Into<PathBuf>) -> RunPlace {
    RunPlace {
        target: id(target),
        relative: relative.into(),
        rule: None,
    }
}

fn state_of<'a>(plan: &'a SortPlan, name: &str) -> &'a RowState {
    let row = plan.rows.iter().find(|row| row.relative.ends_with(name));
    &row.unwrap_or_else(|| panic!("no row for {name} in {plan:?}"))
        .state
}

fn place_of<'a>(plan: &'a SortPlan, name: &str) -> &'a RowPlace {
    match state_of(plan, name) {
        RowState::Place(place) => place,
        other => panic!("expected a place, got {other:?}"),
    }
}

fn filed(report: &WatchedReport) -> usize {
    match report {
        WatchedReport::Done { run, .. } => run.done(),
        other => panic!("expected a run, got {other:?}"),
    }
}

fn asked(report: &WatchedReport) -> usize {
    match report {
        WatchedReport::Done { asked, .. } => *asked,
        other => panic!("expected a run, got {other:?}"),
    }
}
