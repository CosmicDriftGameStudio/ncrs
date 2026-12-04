//! The names the target has already, compared with what comes: the box of the
//! confirmation of a copy or move.

use iced::widget::column;
use iced::Element;

use ncrs_core::DateFormat;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::kit::{self, FactsCell, FactsColumn, FactsRow};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

use super::same_names::{Facts, Mark, SameName};
use crate::message::OpsMessage;

/// How many names the box shows; the rest is in the list.
const SHOWN_ROWS: usize = 6;

/// How many files the sentence about older replacements names.
const NAMED_FILES: usize = 3;

pub fn mark_text(mark: Mark, lang: Language) -> &'static str {
    lang.text(match mark {
        Mark::TargetNewer => Msg::TransferMarkTargetNewer,
        Mark::TargetOlder => Msg::TransferMarkTargetOlder,
        Mark::Same => Msg::TransferMarkSame,
    })
}

/// Size and date of one side.
pub fn facts_text(side: Option<Facts>, lang: Language) -> String {
    let Some(facts) = side else {
        return String::new();
    };
    let date = format::time_in(facts.modified, DateFormat::Iso, lang);
    match facts.size {
        Some(bytes) => format!("{} · {}", format::size_shown(bytes, lang), date),
        None => date,
    }
}

/// The mark a name carries, and the ink it is drawn in: only "newer in the
/// target" has the accent, the rest is quiet.
fn mark_cell(mark: Option<Mark>, lang: Language, palette: &Palette) -> FactsCell {
    match mark {
        Some(found) => FactsCell::colored(
            mark_text(found, lang),
            kit::mark_ink(found == Mark::TargetNewer, palette),
        ),
        None => FactsCell::plain(""),
    }
}

/// "Folder · 61 files".
fn folder_text(files: usize, lang: Language) -> String {
    fill_template(
        lang.text(Msg::TransferSameFolder),
        &[("{files}", &files.to_string())],
    )
}

/// What the folders that meet have in common, with the accent when the target
/// holds newer files.
fn overlap_cell(same: &SameName, lang: Language, palette: &Palette) -> FactsCell {
    match &same.overlap {
        Some(found) => FactsCell::colored(
            fill_template(
                lang.text(Msg::TransferSameFolderOverlap),
                &[
                    ("{both}", &found.both.to_string()),
                    ("{newer}", &found.target_newer.to_string()),
                ],
            ),
            kit::mark_ink(found.target_newer > 0, palette),
        ),
        None => FactsCell::colored(
            lang.text(Msg::TransferSameFolderUnknown),
            kit::mark_ink(false, palette),
        ),
    }
}

/// The cells "new", "in the target" and the mark of one name that is taken.
fn compare_cells(same: &SameName, lang: Language, palette: &Palette) -> [FactsCell; 3] {
    if same.is_folder_pair() {
        let files_of =
            |side: Option<usize>| side.map_or_else(String::new, |n| folder_text(n, lang));
        return [
            FactsCell::plain(files_of(
                same.overlap.as_ref().map(|found| found.source_files),
            )),
            FactsCell::plain(files_of(
                same.overlap.as_ref().map(|found| found.target_files),
            )),
            overlap_cell(same, lang, palette),
        ];
    }
    [
        FactsCell::plain(facts_text(same.source, lang)),
        FactsCell::plain(facts_text(same.target, lang)),
        mark_cell(same.mark(), lang, palette),
    ]
}

/// The rows of the open list: the names the target has first, set apart by a
/// rule from the rest, with size, date and what the target holds.
pub fn list_rows(
    dialog: &super::TransferDialog,
    lang: Language,
    palette: &Palette,
) -> Vec<FactsRow> {
    let same_of = |name: &str| dialog.same_names().iter().find(|same| same.name == name);
    let (taken, free): (Vec<_>, Vec<_>) = dialog
        .names()
        .take(super::LISTED_NAMES)
        .enumerate()
        .partition(|(_, name)| same_of(name).is_some());
    let last_taken = taken.len().saturating_sub(1);
    let has_free = !free.is_empty();
    let row_of = |index: usize, name: String, rule_below: bool| {
        let facts = dialog.source_facts(index);
        let size = facts
            .and_then(|side| side.size)
            .map(|bytes| format::size_shown(bytes, lang))
            .unwrap_or_default();
        let date = facts.map_or_else(String::new, |side| {
            format::time_in(side.modified, DateFormat::Iso, lang)
        });
        let in_target = match same_of(&name) {
            Some(same) if same.is_folder_pair() => overlap_cell(same, lang, palette),
            Some(same) => {
                let [_, there, mark] = compare_cells(same, lang, palette);
                let joined = format!("{}  {}", there.text, mark.text);
                FactsCell::colored(joined, mark.color.unwrap_or(palette.dim_text))
            }
            None => FactsCell::plain(""),
        };
        FactsRow {
            cells: vec![
                FactsCell::cut(format::shown_name(&name)),
                FactsCell::plain(size),
                FactsCell::plain(date),
                in_target,
            ],
            rule_below,
        }
    };
    let mut rows = Vec::new();
    for (place, (index, name)) in taken.into_iter().enumerate() {
        rows.push(row_of(index, name, place == last_taken && has_free));
    }
    for (index, name) in free {
        rows.push(row_of(index, name, false));
    }
    rows
}

/// How many files Overwrite would replace by older ones, and where.
fn older_replacements(found: &[SameName], lang: Language) -> (usize, Vec<String>) {
    let mut count = 0;
    let mut named = Vec::new();
    for same in found {
        let newer = match (&same.overlap, same.is_folder_pair()) {
            (Some(overlap), true) => overlap.target_newer,
            (_, false) => usize::from(same.mark() == Some(Mark::TargetNewer)),
            (None, true) => 0,
        };
        if newer == 0 {
            continue;
        }
        count += newer;
        if named.len() < NAMED_FILES {
            named.push(if same.is_folder_pair() {
                fill_template(
                    lang.text(Msg::TransferReplaceOlderIn),
                    &[("{count}", &newer.to_string()), ("{folder}", &same.name)],
                )
            } else {
                same.name.clone()
            });
        }
    }
    (count, named)
}

pub fn same_names_box<'a>(
    found: &[SameName],
    heading: String,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let columns = [
        FactsColumn::left(lang.text(Msg::ColumnName), 3),
        FactsColumn::left(lang.text(Msg::TransferColNew), 4),
        FactsColumn::left(lang.text(Msg::TransferColTarget), 4),
        FactsColumn::left("", 4),
    ];
    let rows = found
        .iter()
        .take(SHOWN_ROWS)
        .map(|same| {
            let [new, there, mark] = compare_cells(same, lang, palette);
            FactsRow {
                cells: vec![FactsCell::cut(same.name.clone()), new, there, mark],
                rule_below: false,
            }
        })
        .collect();
    let mut content = column![
        kit::paragraph(heading, palette),
        kit::facts_table(&columns, rows, palette)
    ]
    .spacing(spacing::XS);
    let left_out = found.len().saturating_sub(SHOWN_ROWS);
    if left_out > 0 {
        content = content.push(kit::dim_line(
            fill_template(
                lang.text(Msg::TransferSameMore),
                &[("{count}", &left_out.to_string())],
            ),
            palette,
        ));
    }
    let (count, named) = older_replacements(found, lang);
    if count > 0 {
        let which = named.join(", ");
        content = content.push(kit::warning_line(
            fill_template(
                lang.text(Msg::TransferReplaceOlder),
                &[("{count}", &count.to_string()), ("{which}", &which)],
            ),
            palette,
        ));
    }
    content = content.push(kit::dim_line(
        lang.text(Msg::TransferLegend).to_owned(),
        palette,
    ));
    kit::note_box_of(content, palette)
}
