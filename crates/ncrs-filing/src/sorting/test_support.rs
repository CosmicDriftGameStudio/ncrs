//! The sorting fixture of the tests of this crate and, behind `test-support`,
//! of the app: an index in a temporary folder with two targets.
#![allow(
    clippy::unwrap_used,
    reason = "test fixtures: a failing setup is the signal"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use ncrs_config::config::TargetSetting;
use ncrs_fs::transfer::Counting;
use ncrs_fs::{FolderBackend, JournaledTrash};
use ncrs_index::{
    Condition, ConditionKind, Document, DocumentFields, FieldOrigin, Index, RuleConditions, RuleId,
    RuleOrigin, RuleSpec, TargetId,
};
use ncrs_intake::{
    canonical_path, LocationTransfer, OnNoText, OnSeveralTargets, PlainText, SortSource,
    SortTarget, TextChain,
};
use ncrs_pipeline::{Load, OwnDetails};
use tempfile::TempDir;

use super::*;
use crate::reading_support::ReadProgress;

#[derive(Debug)]
pub struct Setup {
    pub root: PathBuf,
    pub access: SortingAccess,
    pub _dir: TempDir,
}

pub fn id(name: &str) -> TargetId {
    TargetId::new(name).unwrap()
}

impl Default for Setup {
    fn default() -> Self {
        Self::new()
    }
}

impl Setup {
    /// Targets `t1` and `t2` in folders `T1` and `T2`, both on the system disk.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_path(dir.path()).unwrap();
        let index = Index::create_plain(&root.join("index.db")).unwrap();
        index
            .connection()
            .execute_batch("PRAGMA synchronous = OFF; PRAGMA journal_mode = MEMORY")
            .unwrap();
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let mut setup = Self {
            access: SortingAccess {
                slot: Arc::new(Mutex::new(Some(index))),
                sources: Vec::new(),
                targets: Vec::new(),
                text_chain: Arc::new(TextChain::new().with_source(PlainText)),
                own: OwnDetails::default(),
                load: Load::default(),
                trash: Arc::new(JournaledTrash::new(
                    root.join("trash.toml"),
                    FolderBackend(bin),
                )),
                index_work: Default::default(),
            },
            root,
            _dir: dir,
        };
        setup.add_target("t1", "T1", Some(false));
        setup.add_target("t2", "T2", Some(false));
        setup
    }

    pub fn add_target(&mut self, name: &str, folder: &str, own_volume: Option<bool>) {
        let path = self.path(folder);
        fs::create_dir_all(&path).unwrap();
        self.access.targets.push(TargetSetting {
            target: SortTarget {
                id: id(name),
                name: name.to_owned(),
                path,
                own_volume,
            },
            paused: None,
        });
    }

    /// Joined part by part: a `/` kept inside a Windows path would fall
    /// outside the index's subtree range, which separates with `\`.
    pub fn path(&self, relative: &str) -> PathBuf {
        relative
            .split('/')
            .fold(self.root.clone(), |path, part| path.join(part))
    }

    /// A file nobody has written to for a while.
    pub fn write(&self, relative: &str, content: &str) -> PathBuf {
        self.write_at(relative, content, 600)
    }

    pub fn write_at(&self, relative: &str, content: &str, seconds_ago: u64) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(seconds_ago))
            .unwrap();
        path
    }

    pub fn source(&self, folder: &str, targets: &[&str]) -> SortSource {
        let path = self.path(folder);
        fs::create_dir_all(&path).unwrap();
        SortSource {
            path,
            include: String::new(),
            exclude: String::new(),
            targets: targets.iter().map(|name| id(name)).collect(),
            watch: true,
            transfer: LocationTransfer::Move,
            no_text: OnNoText::Ask,
            several: OnSeveralTargets::Ask,
            own_volume: None,
        }
    }

    /// Files whatever mentions `word` by the number after "Ref".
    pub fn rule(&self, target: &str, word: &str, pattern: &str) -> RuleId {
        self.rule_on(target, ConditionKind::Substring, word, pattern)
    }

    pub fn rule_on(&self, target: &str, kind: ConditionKind, value: &str, pattern: &str) -> RuleId {
        self.index_mut(|index| {
            index
                .create_rule_in(
                    &rule_spec(kind, value, pattern),
                    RuleOrigin::default(),
                    &id(target),
                )
                .unwrap()
        })
    }

    pub fn index<T>(&self, work: impl FnOnce(&Index) -> T) -> T {
        self.access.with_index(|index| Ok(work(index))).unwrap()
    }

    pub fn index_mut<T>(&self, work: impl FnOnce(&mut Index) -> T) -> T {
        self.access.with_index(|index| Ok(work(index))).unwrap()
    }

    pub fn document(&self, path: &Path) -> Document {
        self.index(|index| index.document_by_path(path).unwrap().unwrap())
    }

    pub fn set_fields(&self, path: &Path, fields: &DocumentFields, origin: FieldOrigin) {
        let document = self.document(path).id;
        self.index_mut(|index| {
            index
                .set_document_fields(document, fields, |_| origin.clone())
                .unwrap();
        });
    }

    pub fn plan(&self, source: &SortSource) -> SortPlan {
        self.plan_with(source, ReadUnknown::Yes)
    }

    pub fn plan_with(&self, source: &SortSource, read: ReadUnknown) -> SortPlan {
        let request = PlanRequest {
            source: source.clone(),
            files: PlanFiles::All,
            read,
        };
        plan(&self.access, &request, &ReadProgress::default(), None).unwrap()
    }

    pub fn plan_at(&self, source: &SortSource, now: SystemTime) -> SortPlan {
        let request = PlanRequest {
            source: source.clone(),
            files: PlanFiles::All,
            read: ReadUnknown::Yes,
        };
        let how = PlanHow {
            now: Some(now),
            ..PlanHow::default()
        };
        plan_as(&self.access, &request, how).unwrap().0
    }

    pub fn watch(&self, source: &SortSource) -> WatchedReport {
        run_watched(
            &self.access,
            source,
            &WatchedFiles::All,
            None,
            "watched",
            &mut Counting,
        )
        .unwrap()
    }

    pub fn runs(&self) -> usize {
        self.access.recent_runs(100).unwrap().len()
    }
}

pub fn rule_spec(kind: ConditionKind, value: &str, pattern: &str) -> RuleSpec {
    RuleSpec {
        name: None,
        conditions: RuleConditions::all_of(vec![Condition::new(kind, value)]),
        extract_number: Some(r"Ref (\w+)".to_owned()),
        extract_date: None,
        extract_amount: None,
        kind: None,
        tags: BTreeSet::new(),
        filing_pattern: pattern.to_owned(),
        confirmed: true,
        enabled: true,
    }
}
