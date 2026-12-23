//! The names the target has already, compared with what comes: the box of the
//! confirmation of a copy or move.

use iced::widget::column;
use iced::Element;

use ncrs_core::DateFormat;
use ncrs_i18n::{Language, Msg};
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

fn date_text(facts: Facts, lang: Language) -> String {
    format::time_in(facts.modified, DateFormat::Iso, lang)
}

/// Size and date of one side.
fn facts_text(side: Option<Facts>, lang: Language) -> String {
    let Some(facts) = side else {
        return String::new();
    };
    let date = date_text(facts, lang);
    match facts.size {
        Some(bytes) => format!("{} · {date}", format::size_shown(bytes, lang)),
        None => date,
    }
}

/// The cells "new", "in the target" and the mark of one name that is taken.
/// Only "newer in the target" has the accent, the rest is quiet.
fn compare_cells(same: &SameName, lang: Language, palette: &Palette) -> [FactsCell; 3] {
    let marked = |text: String, newer| FactsCell::colored(text, kit::mark_ink(newer, palette));
    let plain = |text: String| FactsCell::plain(text);
    if !same.is_folder_pair() {
        let mark = same.mark().map_or_else(
            || plain(String::new()),
            |found| {
                marked(
                    mark_text(found, lang).to_owned(),
                    found == Mark::TargetNewer,
                )
            },
        );
        return [
            plain(facts_text(same.source, lang)),
            plain(facts_text(same.target, lang)),
            mark,
        ];
    }
    let Some(found) = &same.overlap else {
        let unknown = lang.text(Msg::TransferSameFolderUnknown).to_owned();
        return [
            plain(String::new()),
            plain(String::new()),
            marked(unknown, false),
        ];
    };
    let folder = |files| plain(lang.fill(Msg::TransferSameFolder, &[("files", &files)]));
    let shared = lang.fill(
        Msg::TransferSameFolderOverlap,
        &[("both", &found.both), ("newer", &found.target_newer)],
    );
    [
        folder(found.source_files),
        folder(found.target_files),
        marked(shared, found.target_newer > 0),
    ]
}

/// The rows of the open list: the names the target has first, set apart by a
/// rule from the rest, with size, date and what the target holds.
pub fn list_rows(
    dialog: &super::TransferDialog,
    lang: Language,
    palette: &Palette,
) -> Vec<FactsRow> {
    let (mut rows, mut free) = (Vec::new(), Vec::new());
    let facts = dialog
        .source_facts
        .iter()
        .copied()
        .chain(std::iter::repeat(None));
    for (name, source) in dialog.names().take(super::LISTED_NAMES).zip(facts) {
        let same = dialog.same_names.iter().find(|same| same.name == name);
        let in_target = same.map(|found| {
            let [_, there, mark] = compare_cells(found, lang, palette);
            if found.is_folder_pair() {
                return mark;
            }
            let joined = format!("{}  {}", there.text, mark.text);
            FactsCell::colored(joined, mark.color.unwrap_or(palette.dim_text))
        });
        let size = source.and_then(|side| side.size);
        let row = FactsRow {
            cells: vec![
                FactsCell::cut(format::shown_name(&name)),
                FactsCell::plain(size.map_or_else(String::new, |n| format::size_shown(n, lang))),
                FactsCell::plain(source.map_or_else(String::new, |side| date_text(side, lang))),
                in_target.unwrap_or_else(|| FactsCell::plain("")),
            ],
            rule_below: false,
        };
        if same.is_some() {
            rows.push(row);
        } else {
            free.push(row);
        }
    }
    if let Some(last_taken) = rows.last_mut() {
        last_taken.rule_below = !free.is_empty();
    }
    rows.append(&mut free);
    rows
}

/// How many files Overwrite would replace by older ones, and where.
fn older_replacements(found: &[SameName], lang: Language) -> (usize, Vec<String>) {
    let mut count = 0;
    let mut named = Vec::new();
    for same in found {
        let is_folder = same.is_folder_pair();
        let newer = if is_folder {
            same.overlap
                .as_ref()
                .map_or(0, |inside| inside.target_newer)
        } else {
            usize::from(same.mark() == Some(Mark::TargetNewer))
        };
        count += newer;
        if newer > 0 && named.len() < NAMED_FILES {
            named.push(if is_folder {
                let values: [(&str, &dyn std::fmt::Display); 2] =
                    [("count", &newer), ("folder", &same.name)];
                lang.fill(Msg::TransferReplaceOlderIn, &values)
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
    let rows = found.iter().take(SHOWN_ROWS).map(|same| {
        let [new, there, mark] = compare_cells(same, lang, palette);
        FactsRow {
            cells: vec![FactsCell::cut(same.name.clone()), new, there, mark],
            rule_below: false,
        }
    });
    let left_out = found.len().saturating_sub(SHOWN_ROWS);
    let more = (left_out > 0).then(|| lang.fill(Msg::TransferSameMore, &[("count", &left_out)]));
    let (count, named) = older_replacements(found, lang);
    let older = (count > 0).then(|| {
        let values: [(&str, &dyn std::fmt::Display); 2] =
            [("count", &count), ("which", &named.join(", "))];
        kit::warning_line(lang.fill(Msg::TransferReplaceOlder, &values), palette)
    });
    let content = column![
        kit::paragraph(heading, palette),
        kit::facts_table(&columns, rows.collect(), palette)
    ]
    .push(more.map(|line| kit::dim_line(line, palette)))
    .push(older)
    .push(kit::dim_line(
        lang.text(Msg::TransferLegend).to_owned(),
        palette,
    ))
    .spacing(spacing::XS);
    kit::note_box_of(content, palette)
}
