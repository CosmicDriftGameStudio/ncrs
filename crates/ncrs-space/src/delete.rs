use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::catalog::{touches_protected, CatalogId};
use crate::checks::{check_entry, InUsePolicy, ProcessSource, Skip, UnknownUse};
use crate::log::{LogRow, RunLog};
use crate::scan::{Entry, EntryKind, Group};

/// Blocking. Checks each entry again right before it goes, then deletes it for good.
/// Only entries of the safe group are touched; `stop` is read between entries. An entry that
/// touches a `never_touch` folder now is skipped, whatever it did when it was scanned.
pub fn delete_safe(
    entries: &[Entry],
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
    never_touch: &[PathBuf],
    stop: &AtomicBool,
    on_row: impl FnMut(&LogRow),
) -> RunLog {
    delete_chosen(
        entries,
        probes,
        unknown,
        InUsePolicy::Respect,
        never_touch,
        stop,
        on_row,
    )
}

/// [`delete_safe`] that also takes the entries of the in-use group, which the user chose to
/// delete anyway when `in_use` is [`InUsePolicy::Override`]; with `Respect` they are skipped.
pub fn delete_chosen(
    entries: &[Entry],
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
    in_use: InUsePolicy,
    never_touch: &[PathBuf],
    stop: &AtomicBool,
    mut on_row: impl FnMut(&LogRow),
) -> RunLog {
    let mut log = RunLog::new(SystemTime::now());
    for entry in entries {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (outcome, use_checked) = delete_one(entry, probes, unknown, in_use, never_touch);
        let row = LogRow {
            path: entry.path.clone(),
            size: entry.size.bytes,
            outcome,
            last_used: entry.facts.last_used,
            use_checked,
            at: SystemTime::now(),
        };
        on_row(&row);
        log.rows.push(row);
    }
    log.finished = SystemTime::now();
    log
}

/// The outcome, and whether the in-use check got a real answer.
fn delete_one(
    entry: &Entry,
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
    in_use: InUsePolicy,
    never_touch: &[PathBuf],
) -> (Result<u64, Skip>, bool) {
    if !matches!(entry.group, Group::Safe | Group::InUse) {
        return (Err(Skip::Failed("not a safe entry".to_owned())), false);
    }
    // The scan checked this too, but a link swapped in since then would lead the delete into a
    // protected folder.
    if touches_protected(&entry.path, never_touch) {
        return (
            Err(Skip::Failed("a protected folder is in the way".to_owned())),
            false,
        );
    }
    match check_entry(entry, probes, unknown, in_use) {
        Ok(answered) => (remove(entry), answered),
        Err(skip) => (Err(skip), false),
    }
}

fn remove(entry: &Entry) -> Result<u64, Skip> {
    match &entry.kind {
        EntryKind::Catalog(CatalogId::UnavailableSimulators) => delete_unavailable_simulators()?,
        EntryKind::Catalog(_) => {
            ncrs_fs::remove_permanently(&entry.path).map_err(|error| Skip::from_io(&error))?;
        }
        EntryKind::Worktree(_) | EntryKind::Decide(_) => {
            return Err(Skip::Failed("not a safe entry".to_owned()));
        }
    }
    Ok(entry.size.bytes)
}

#[cfg(all(target_os = "macos", not(feature = "sandbox")))]
fn delete_unavailable_simulators() -> Result<(), Skip> {
    let status = std::process::Command::new("xcrun")
        .args(["simctl", "delete", "unavailable"])
        .status()
        .map_err(|error| Skip::from_io(&error))?;
    if status.success() {
        Ok(())
    } else {
        Err(Skip::Failed(format!("simctl: {status}")))
    }
}

#[cfg(not(all(target_os = "macos", not(feature = "sandbox"))))]
fn delete_unavailable_simulators() -> Result<(), Skip> {
    Err(Skip::Failed("simulators cannot be removed here".to_owned()))
}
