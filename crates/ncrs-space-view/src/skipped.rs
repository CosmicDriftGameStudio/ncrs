//! What Hermes says about the folders a run left alone: one line per reason, with a count when
//! several folders of one kind were skipped for the same reason.

use std::path::Path;

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_space::{CatalogId, RunLog, Skip};

use crate::rows::{DisplayRow, RowKind};
use crate::texts::skip_text;

/// The kind of folder, as the plural noun of the sentence.
fn kind_msg(rows: &[DisplayRow], path: &Path) -> Msg {
    let owner = rows
        .iter()
        .find(|row| row.members.iter().any(|m| m == path));
    match owner.map(|found| &found.kind) {
        Some(RowKind::Catalog(CatalogId::CargoTarget | CatalogId::CargoTargetHome)) => {
            Msg::SpacePaneKindRustBuilds
        }
        Some(RowKind::Worktree(_)) => Msg::SpacePaneKindWorktrees,
        _ => Msg::SpacePaneKindFolders,
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The sentences about the skipped folders, in the order the run met them. Folders of one kind
/// that were skipped for the same reason (the same program running, or the same words) are one
/// sentence with their count; a single folder keeps its name.
pub fn skipped_lines(rows: &[DisplayRow], log: &RunLog, lang: Language) -> Vec<String> {
    let mut groups: Vec<(Msg, String, Option<String>, Vec<&Path>)> = Vec::new();
    for logged in &log.rows {
        let Err(skip) = &logged.outcome else {
            continue;
        };
        let kind = kind_msg(rows, &logged.path);
        let (tool, why) = match skip {
            Skip::ToolRunning(holder) => (Some(holder.name.clone()), String::new()),
            _ => (None, skip_text(skip, lang)),
        };
        match groups
            .iter_mut()
            .find(|group| group.0 == kind && group.1 == why && group.2 == tool)
        {
            Some(group) => group.3.push(&logged.path),
            None => groups.push((kind, why, tool, vec![&logged.path])),
        }
    }
    groups
        .into_iter()
        .map(
            |(kind, why, tool_name, paths)| match (paths.as_slice(), tool_name) {
                ([only], Some(tool)) => fill_template(
                    lang.text(Msg::SpacePaneSkippedTool),
                    &[("{name}", &folder_name(only)), ("{tool}", &tool)],
                ),
                ([only], None) => fill_template(
                    lang.text(Msg::SpacePaneSkipped),
                    &[("{name}", &folder_name(only)), ("{why}", &why)],
                ),
                (many, Some(tool)) => fill_template(
                    lang.text(Msg::SpacePaneSkippedToolMany),
                    &[
                        ("{count}", &many.len().to_string()),
                        ("{kind}", lang.text(kind)),
                        ("{tool}", &tool),
                    ],
                ),
                (many, None) => fill_template(
                    lang.text(Msg::SpacePaneSkippedMany),
                    &[
                        ("{count}", &many.len().to_string()),
                        ("{kind}", lang.text(kind)),
                        ("{why}", &why),
                    ],
                ),
            },
        )
        .collect()
}
