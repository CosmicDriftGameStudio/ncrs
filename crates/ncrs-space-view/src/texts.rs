//! The words of rows, checks and results, shared by the list, the detail pane and the result.

use std::time::{Duration, SystemTime};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_space::decide::DecideKind;
use ncrs_space::{app_cache_name, cargo_project_name, catalog_msgs, CatalogId, Group, Skip};
use ncrs_ui_kit::format::size_compact_gb;
use ncrs_ui_kit::size_row::CheckTone;

use crate::rows::{DisplayRow, RowKind};

pub fn fill_size(msg: Msg, bytes: u64, lang: Language) -> String {
    fill_template(lang.text(msg), &[("{size}", &size_compact_gb(bytes, lang))])
}

pub fn fill_count(msg: Msg, count: usize, lang: Language) -> String {
    fill_template(lang.text(msg), &[("{count}", &count.to_string())])
}

pub fn fill_count_size(msg: Msg, count: usize, bytes: u64, lang: Language) -> String {
    fill_template(
        lang.text(msg),
        &[
            ("{count}", &count.to_string()),
            ("{size}", &size_compact_gb(bytes, lang)),
        ],
    )
}

/// `one` for exactly one thing, else `other`; both take `{count}` and `{size}`.
pub fn fill_plural(one: Msg, other: Msg, count: usize, bytes: u64, lang: Language) -> String {
    fill_count_size(if count == 1 { one } else { other }, count, bytes, lang)
}

/// What the row is called: the tool for a catalog folder, the branch for a worktree, the folder otherwise.
pub fn row_name(row: &DisplayRow, lang: Language) -> String {
    match &row.kind {
        RowKind::Catalog(id) => {
            let (name, _) = catalog_msgs(*id);
            let shown = match id {
                CatalogId::AppCache(app) => app_cache_name(app).to_owned(),
                CatalogId::CargoTarget => {
                    cargo_project_name(&row.path).unwrap_or_else(|| row.name())
                }
                _ => row.name(),
            };
            fill_template(lang.text(name), &[("{name}", &shown)])
        }
        RowKind::Downloads => lang.text(Msg::SpaceDecideDownloads).to_owned(),
        RowKind::Place(DecideKind::SessionLogs) => lang.text(Msg::SpacePlaceSessionLogs).to_owned(),
        RowKind::Place(DecideKind::Simulators) => lang.text(Msg::SpacePlaceSimulators).to_owned(),
        RowKind::Place(DecideKind::ModelCache) => fill_template(
            lang.text(Msg::SpacePlaceModelCache),
            &[("{name}", &row.name())],
        ),
        RowKind::Worktree(_) | RowKind::BigFolder | RowKind::Place(_) => row.name(),
    }
}

/// The name in the confirm list: the merged Rust-build row lists its folders, the later ones
/// without the project prefix the first one has (`ncrs-a, -eval`).
pub fn confirm_name(row: &DisplayRow, lang: Language) -> String {
    if !matches!(row.kind, RowKind::Catalog(CatalogId::CargoTargetHome)) || row.members.len() < 2 {
        return row_name(row, lang);
    }
    let names: Vec<String> = row
        .members
        .iter()
        .filter_map(|member| member.file_name())
        .map(|folder| folder.to_string_lossy().into_owned())
        .collect();
    let prefix = names
        .first()
        .and_then(|first| first.split('-').next())
        .unwrap_or_default();
    let shortened: Vec<&str> = names
        .iter()
        .enumerate()
        .map(|(place, folder)| match folder.strip_prefix(prefix) {
            Some(rest) if place > 0 && rest.starts_with('-') => rest,
            _ => folder.as_str(),
        })
        .collect();
    fill_template(
        lang.text(Msg::SpaceRowOldBuilds),
        &[("{names}", &shortened.join(", "))],
    )
}

/// The reason and the check of a folder of a known kind.
fn place_msgs(kind: &DecideKind) -> (Msg, Msg) {
    match kind {
        DecideKind::SessionLogs => (
            Msg::SpaceDecideSessionLogsWhy,
            Msg::SpaceDecidePlaceSessionLogsCheck,
        ),
        DecideKind::Simulators => (
            Msg::SpaceDecideSimulatorsWhy,
            Msg::SpaceDecidePlaceSimulatorsCheck,
        ),
        DecideKind::Backups => (
            Msg::SpaceDecideBackupsWhy,
            Msg::SpaceDecidePlaceBackupsCheck,
        ),
        DecideKind::ModelCache => (
            Msg::SpaceDecideModelCacheWhy,
            Msg::SpaceDecidePlaceModelCacheCheck,
        ),
        _ => (Msg::SpaceDecideOtherWhy, Msg::SpaceDecideOtherCheck),
    }
}

/// The short reason in the row. A folder in use says who holds it.
pub fn row_reason(row: &DisplayRow, lang: Language) -> String {
    match &row.kind {
        RowKind::Catalog(id) => lang.text(catalog_msgs(*id).1).to_owned(),
        RowKind::Worktree(_) => lang.text(Msg::SpaceWorktreeRemoval).to_owned(),
        RowKind::Downloads => lang.text(Msg::SpaceDecideDownloadsWhy).to_owned(),
        RowKind::Place(kind) => lang.text(place_msgs(kind).0).to_owned(),
        RowKind::BigFolder => fill_template(
            lang.text(Msg::SpaceDecideOtherWhy),
            &[("{name}", &row.name())],
        ),
    }
}

/// The check column of the list in the short words of the board: what was or was not found out
/// about the row. The detail pane has the long form in `row_checks`.
pub fn row_check(
    row: &DisplayRow,
    processes_known: bool,
    lang: Language,
) -> Option<(CheckTone, String)> {
    if row.group == Group::InUse {
        return Some((CheckTone::Blocked, short_in_use_reason(row, lang)));
    }
    match &row.kind {
        RowKind::Catalog(_) | RowKind::Worktree(_) if !processes_known => None,
        RowKind::Catalog(id) => Some((CheckTone::Ok, short_tool_check(row, *id, lang))),
        RowKind::Worktree(_) => {
            Some((CheckTone::Ok, lang.text(Msg::SpaceWorktreeCheck).to_owned()))
        }
        RowKind::Downloads | RowKind::BigFolder | RowKind::Place(_) => {
            Some((CheckTone::Decide, short_decide_check(row, lang)))
        }
    }
}

fn short_tool_check(row: &DisplayRow, id: CatalogId, lang: Language) -> String {
    match id {
        CatalogId::CargoTarget
        | CatalogId::CargoTargetHome
        | CatalogId::CargoRegistryCache
        | CatalogId::DerivedData => lang.text(Msg::SpaceCheckNoBuild).to_owned(),
        CatalogId::UnavailableSimulators => {
            lang.text(Msg::SpaceCheckReportedUnavailable).to_owned()
        }
        _ => match id.tools().first() {
            Some(tool) => fill_template(lang.text(Msg::SpaceCheckNoTool), &[("{tool}", tool)]),
            None => row_checks(row, true, lang)
                .into_iter()
                .next()
                .unwrap_or_default(),
        },
    }
}

fn short_decide_check(row: &DisplayRow, lang: Language) -> String {
    let short = match &row.kind {
        RowKind::Place(DecideKind::Backups) => Msg::SpaceShortCheckBackups,
        RowKind::Place(DecideKind::SessionLogs) => Msg::SpaceShortCheckSessionLogs,
        RowKind::Place(DecideKind::Simulators) => Msg::SpaceShortCheckSimulators,
        RowKind::Place(DecideKind::ModelCache) => Msg::SpaceShortCheckModelCache,
        _ => {
            return row_checks(row, true, lang)
                .into_iter()
                .next()
                .unwrap_or_default()
        }
    };
    lang.text(short).to_owned()
}

fn short_in_use_reason(row: &DisplayRow, lang: Language) -> String {
    match row.held_by.first() {
        Some(holder) => fill_template(
            lang.text(Msg::SpaceShortCheckToolRunning),
            &[("{tool}", &holder.name)],
        ),
        None => lang.text(Msg::SpaceCheckUnknownUse).to_owned(),
    }
}

fn in_use_reason(row: &DisplayRow, lang: Language) -> String {
    match row.held_by.first() {
        Some(holder) => fill_template(
            lang.text(Msg::SpaceCheckToolRunning),
            &[("{tool}", &holder.name)],
        ),
        None => lang.text(Msg::SpaceCheckUnknownUse).to_owned(),
    }
}

/// The checks the detail pane lists for a row; what could not be checked says so.
pub fn row_checks(row: &DisplayRow, processes_known: bool, lang: Language) -> Vec<String> {
    if row.group == Group::InUse {
        return vec![in_use_reason(row, lang)];
    }
    match &row.kind {
        RowKind::Catalog(id) => {
            if !processes_known {
                return vec![lang.text(Msg::SpaceCheckUnknownUse).to_owned()];
            }
            let mut checks = Vec::new();
            if *id == CatalogId::DerivedData {
                checks.push(lang.text(Msg::SpaceCheckNoBuild).to_owned());
            } else if !id.tools().is_empty() {
                checks.push(fill_template(
                    lang.text(Msg::SpaceCheckNoTool),
                    &[("{tool}", &id.tools().join("/"))],
                ));
            }
            if *id == CatalogId::UnavailableSimulators {
                checks.push(lang.text(Msg::SpaceCheckReportedUnavailable).to_owned());
            } else {
                checks.push(lang.text(Msg::SpaceCheckNoOpenFolder).to_owned());
            }
            checks
        }
        RowKind::Worktree(_) => vec![lang.text(Msg::SpaceWorktreeCheck).to_owned()],
        RowKind::Downloads => vec![lang.text(Msg::SpaceDecideDownloadsCheck).to_owned()],
        RowKind::Place(kind) => vec![lang.text(place_msgs(kind).1).to_owned()],
        RowKind::BigFolder => vec![lang.text(Msg::SpaceDecideOtherCheck).to_owned()],
    }
}

pub fn group_title(group: Group, lang: Language) -> String {
    lang.text(match group {
        Group::Safe => Msg::SpaceGroupSafe,
        Group::Worktrees => Msg::SpaceGroupWorktrees,
        Group::Decide => Msg::SpaceGroupDecide,
        Group::InUse => Msg::SpaceGroupInUse,
    })
    .to_owned()
}

pub fn skip_text(skip: &Skip, lang: Language) -> String {
    match skip {
        Skip::ToolRunning(holder) => fill_template(
            lang.text(Msg::SpaceSkipToolRunning),
            &[("{tool}", &holder.name)],
        ),
        Skip::FolderOpen(holder) => fill_template(
            lang.text(Msg::SpaceSkipFolderOpen),
            &[("{holder}", &holder.name)],
        ),
        Skip::UseUnknown => lang.text(Msg::SpaceSkipUseUnknown).to_owned(),
        Skip::Symlink => lang.text(Msg::SpaceSkipSymlink).to_owned(),
        Skip::OtherDrive => lang.text(Msg::SpaceSkipOtherDrive).to_owned(),
        Skip::Changed => lang.text(Msg::SpaceSkipChanged).to_owned(),
        Skip::Gone => lang.text(Msg::SpaceSkipGone).to_owned(),
        Skip::NotGranted => lang.text(Msg::SpaceSkipNotGranted).to_owned(),
        Skip::Failed(reason) => {
            fill_template(lang.text(Msg::SpaceSkipFailed), &[("{reason}", reason)])
        }
    }
}

/// [`skip_text`] for a sentence that already leads in with the folder being left alone: the
/// reason alone, without the "skipped:" prefix.
pub fn skip_reason_text(skip: &Skip, lang: Language) -> String {
    match skip {
        Skip::FolderOpen(holder) => fill_template(
            lang.text(Msg::SpaceSkipReasonFolderOpen),
            &[("{holder}", &holder.name)],
        ),
        Skip::UseUnknown => lang.text(Msg::SpaceSkipReasonUseUnknown).to_owned(),
        Skip::Symlink => lang.text(Msg::SpaceSkipReasonSymlink).to_owned(),
        Skip::OtherDrive => lang.text(Msg::SpaceSkipReasonOtherDrive).to_owned(),
        Skip::Changed => lang.text(Msg::SpaceSkipReasonChanged).to_owned(),
        Skip::NotGranted => lang.text(Msg::SpaceSkipReasonNotGranted).to_owned(),
        Skip::Failed(reason) => reason.clone(),
        Skip::ToolRunning(_) | Skip::Gone => skip_text(skip, lang),
    }
}

/// How long ago, in the short units every language shares: `12 s`, `5 min`, `3 h`, `2 d`.
pub fn ago_text(now: SystemTime, then: SystemTime) -> String {
    let seconds = now.duration_since(then).map_or(0, |ago| ago.as_secs());
    match seconds {
        0..=59 => format!("{seconds} s"),
        60..=3599 => format!("{} min", seconds.div_euclid(60)),
        3600..=86_399 => format!("{} h", seconds.div_euclid(3600)),
        _ => format!("{} d", seconds.div_euclid(86_400)),
    }
}

fn seconds_with_mark(took: Duration, lang: Language) -> String {
    let seconds = format!("{:.1}", took.as_secs_f64());
    match lang {
        Language::German | Language::GermanFuturama => seconds.replacen('.', ",", 1),
        Language::English | Language::EnglishFuturama => seconds,
    }
}

pub fn took_text(took: Duration, lang: Language) -> String {
    let seconds = took.as_secs();
    if seconds >= 60 {
        fill_template(
            lang.text(Msg::SpaceTookMinutes),
            &[
                ("{minutes}", &seconds.div_euclid(60).to_string()),
                ("{seconds}", &seconds.rem_euclid(60).to_string()),
            ],
        )
    } else {
        fill_template(
            lang.text(Msg::SpaceTookSeconds),
            &[("{seconds}", &seconds_with_mark(took, lang))],
        )
    }
}

/// Folders carry no equal weight, so the guess needs a few of them and some seconds to mean anything.
const TIME_LEFT_MIN_DONE: usize = 3;
const TIME_LEFT_MIN_ELAPSED: Duration = Duration::from_secs(5);

/// The time left of a measure, guessed from the pace so far; `None` while it is too early to
/// guess, when the clock went back, or when nothing is left.
pub fn time_left(
    started: SystemTime,
    now: SystemTime,
    done: usize,
    total: usize,
) -> Option<Duration> {
    if done < TIME_LEFT_MIN_DONE || done >= total {
        return None;
    }
    let elapsed = now.duration_since(started).ok()?;
    if elapsed < TIME_LEFT_MIN_ELAPSED {
        return None;
    }
    let left_millis = elapsed
        .as_millis()
        .saturating_mul((total - done) as u128)
        .div_euclid(done as u128);
    Some(Duration::from_millis(
        u64::try_from(left_millis).unwrap_or(u64::MAX),
    ))
}

/// The line next to the bar: how far the measure is, the time left when known, and the folder
/// it is on when known.
pub fn measure_step_text(
    done: usize,
    total: usize,
    left: Option<Duration>,
    current: Option<&str>,
    lang: Language,
) -> String {
    let minutes = left.map(|remaining| remaining.as_secs().div_ceil(60));
    let msg = match (minutes, current) {
        (None, None) => Msg::SpaceSummaryStep,
        (None, Some(_)) => Msg::SpaceSummaryStepAt,
        (Some(0 | 1), None) => Msg::SpaceSummaryStepLeftShort,
        (Some(0 | 1), Some(_)) => Msg::SpaceSummaryStepLeftShortAt,
        (Some(_), None) => Msg::SpaceSummaryStepLeft,
        (Some(_), Some(_)) => Msg::SpaceSummaryStepLeftAt,
    };
    fill_template(
        lang.text(msg),
        &[
            ("{done}", &done.to_string()),
            ("{total}", &total.to_string()),
            ("{minutes}", &minutes.unwrap_or_default().to_string()),
            ("{path}", current.unwrap_or_default()),
        ],
    )
}

/// The share of the drive a size is, in whole percent, at least 1 for anything there.
pub fn percent_of(bytes: u64, total: u64) -> u64 {
    if total == 0 || bytes == 0 {
        return 0;
    }
    bytes.saturating_mul(100).div_euclid(total).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_at_least_one_percent_unless_nothing_is_there() {
        assert_eq!(percent_of(0, 100), 0);
        assert_eq!(percent_of(1, 1000), 1);
        assert_eq!(percent_of(50, 100), 50);
        assert_eq!(percent_of(5, 0), 0);
    }

    #[test]
    fn the_time_left_waits_for_a_few_folders_and_seconds_and_follows_the_pace() {
        let started = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let later = |seconds| started + Duration::from_secs(seconds);
        assert_eq!(time_left(started, later(60), 2, 100), None);
        assert_eq!(time_left(started, later(4), 10, 100), None);
        assert_eq!(
            time_left(started, later(60), 10, 100),
            Some(Duration::from_secs(540))
        );
        assert_eq!(time_left(started, later(60), 100, 100), None);
        assert_eq!(
            time_left(started, started - Duration::from_secs(1), 10, 100),
            None
        );
    }

    #[test]
    fn a_time_under_a_minute_has_its_own_words_and_longer_ones_round_up() {
        let text = |seconds| {
            measure_step_text(
                5,
                9,
                Some(Duration::from_secs(seconds)),
                None,
                Language::English,
            )
        };
        assert_eq!(text(30), "Folder 5 of 9 · less than a minute left");
        assert_eq!(text(61), "Folder 5 of 9 · about 2 min left");
    }

    #[test]
    fn the_age_steps_through_the_units() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let ago = |seconds| ago_text(now, now - Duration::from_secs(seconds));
        assert_eq!(ago(5), "5 s");
        assert_eq!(ago(300), "5 min");
        assert_eq!(ago(7200), "2 h");
        assert_eq!(ago(172_800), "2 d");
    }
}
