//! The reports (saved queries) page of the settings: searches over the index
//! kept under a name, each with the hits it finds today. Changing one, the
//! export and the question before deleting open a small dialog. The criteria
//! are only shown; they are changed in the search. Pure view over
//! [`SavedQueries`].
//!
//! Nothing is copied before the export dialog has shown where to and how many.

use iced::widget::{Column, Row};
use iced::{alignment, Element, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{KindCatalog, QuerySpec};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::hermes_kit::{self as page_kit, MenuItem, RowAction, RowTwo, GAP_S, TEXT_BODY};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};

use crate::message::{Message, SavedQueriesMessage};
use crate::saved_queries::{EditFocus, ExportStep, Problem, Results, SavedQueries, VISIBLE_HITS};

fn query_hits_text(hits: u64, lang: Language) -> String {
    if hits == 1 {
        lang.text(Msg::SavedQueriesHitsOne).to_owned()
    } else {
        fill_template(
            lang.text(Msg::SavedQueriesHitsOther),
            &[("{count}", &format::grouped(hits, lang))],
        )
    }
}

pub const NAME_ID: &str = "saved-query-name";

/// The room of the list of templates in the dialog of a new report.
const TEMPLATE_WIDTH: f32 = ncrs_ui_kit::theme::size::FIELD_WIDE;

/// Characters of a file name in the list of hits, with the amount beside it,
/// and of the target folder, in the value column of the medium dialog.
const HIT_NAME_CHARS: usize = 48;
const EXPORT_FOLDER_CHARS: usize = 36;

fn send(message: SavedQueriesMessage) -> Message {
    Message::SavedQueries(message)
}

/// The sections of the page: the reports with the button under them.
pub fn groups<'a>(
    state: &'a SavedQueries,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let kinds = &state.kinds().catalog;
    let idle = !state.is_busy();
    let mut rows: Vec<SettingRow<'a, Message>> = state
        .rows()
        .iter()
        .enumerate()
        .map(|(index, query)| {
            SettingRow::listed_buttons(
                query.name.clone(),
                Some(criteria_text(&query.spec, lang, kinds)),
                state
                    .hit_count(query.id)
                    .map(|count| query_hits_text(u64::try_from(count).unwrap_or(u64::MAX), lang)),
                vec![
                    RowButton::new(
                        lang.text(Msg::HermesPagesChange),
                        idle.then(|| send(SavedQueriesMessage::Edit(index))),
                        Tone::Secondary,
                    ),
                    RowButton::new(
                        lang.text(Msg::SavedQueriesExport),
                        idle.then(|| send(SavedQueriesMessage::StartExport(index))),
                        Tone::Secondary,
                    ),
                    RowButton::new(
                        lang.text(Msg::SettingsRemove),
                        idle.then(|| send(SavedQueriesMessage::AskDelete(index))),
                        Tone::Secondary,
                    ),
                ],
                palette,
            )
        })
        .collect();
    let note = match state.exported() {
        Some(done) => {
            let csv_name = done
                .csv_path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            Some(fill_template(
                lang.text(Msg::SavedQueriesExportedNote),
                &[
                    ("{copied}", &done.copied.to_string()),
                    ("{existing}", &done.skipped_existing.to_string()),
                    ("{missing}", &done.skipped_missing.to_string()),
                    ("{csv}", &csv_name),
                ],
            ))
        }
        None if state.rows().is_empty() => Some(
            lang.text(if state.is_busy() {
                Msg::SavedQueriesLoading
            } else {
                Msg::SavedQueriesEmpty
            })
            .to_owned(),
        ),
        None => None,
    };
    let problem = if state.dialog_is_open() {
        None
    } else {
        state.problem().map(|found| problem_text(found, lang))
    };
    rows.push(SettingRow::adding_buttons(
        note,
        problem,
        vec![RowButton::new(
            lang.text(Msg::SavedQueriesNew),
            idle.then(|| send(SavedQueriesMessage::New)),
            Tone::Secondary,
        )],
        palette,
    ));
    vec![Group {
        intro: None,
        title: String::new(),
        rows,
    }]
}

/// The list of the templates over the form of a new report; the first entry
/// is no template.
fn template_row<'a>(
    state: &SavedQueries,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut items = vec![MenuItem::new(
        lang.text(Msg::SavedQueriesTemplateNone),
        send(SavedQueriesMessage::Template(0)),
    )];
    items.extend(
        state
            .templates()
            .iter()
            .enumerate()
            .map(|(position, template)| {
                MenuItem::new(
                    template.name(lang),
                    send(SavedQueriesMessage::Template(position + 1)),
                )
            }),
    );
    page_kit::form_row(
        lang.text(Msg::SavedQueriesTemplate),
        page_kit::dropdown(TEMPLATE_WIDTH, &items, state.template_choice(), palette),
        None,
        palette,
    )
}

/// What a query asks for, as name and value, in the order of the filters.
fn criteria(spec: &QuerySpec, lang: Language, kinds: &KindCatalog) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    if let Some(kind) = &spec.kind {
        found.push((
            lang.text(Msg::SavedQueriesFieldKind),
            lang.kind_label(kinds, kind).into_owned(),
        ));
    }
    if let Some(year) = spec.year {
        found.push((lang.text(Msg::SavedQueriesFieldYear), year.to_string()));
    }
    if let Some(sender) = &spec.sender {
        found.push((lang.text(Msg::SavedQueriesFieldSender), sender.clone()));
    }
    found.extend(
        spec.tags
            .iter()
            .map(|tag| (lang.text(Msg::SavedQueriesFieldTags), tag.clone())),
    );
    if let Some(full_text) = &spec.full_text {
        found.push((lang.text(Msg::SavedQueriesFieldFullText), full_text.clone()));
    }
    found
}

/// What a query asks for in one line, short enough for a row.
pub fn criteria_text(spec: &QuerySpec, lang: Language, kinds: &KindCatalog) -> String {
    let parts: Vec<String> = criteria(spec, lang, kinds)
        .into_iter()
        .map(|(label, value)| format!("{label}: {value}"))
        .collect();
    if parts.is_empty() {
        lang.text(Msg::SavedQueriesCriteriaAll).to_owned()
    } else {
        parts.join(" · ")
    }
}

/// The dialog that is up: the question before a report is deleted, the
/// export, or the name and criteria of a report.
pub fn dialog<'a>(
    state: &'a SavedQueries,
    home: &std::path::Path,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    if state.is_confirming_delete() {
        return Some(delete_dialog(state, window, lang, palette));
    }
    if let Some(step) = state.export_step() {
        return Some(export_dialog(state, step, window, lang, palette));
    }
    state
        .edit_is_open()
        .then(|| edit_dialog(state, home, window, lang, palette))
}

fn cancel_button<'a>(lang: Language, palette: &Palette) -> Element<'a, Message> {
    kit::button(
        lang.text(Msg::SavedQueriesCancel),
        Some(send(SavedQueriesMessage::CancelStep)),
        Tone::Secondary,
        palette,
    )
}

fn delete_dialog<'a>(
    state: &SavedQueries,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let name = state.selected().map_or("", |query| query.name.as_str());
    let question = fill_template(
        lang.text(Msg::SavedQueriesDeleteQuestion),
        &[("{name}", name)],
    );
    Frame::new(
        lang.text(Msg::SavedQueriesDeleteConfirm),
        kit::paragraph(question, palette),
        DialogSize::Small,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        cancel_button(lang, palette),
        kit::button(
            lang.text(Msg::SavedQueriesDeleteConfirm),
            (!state.is_busy()).then(|| send(SavedQueriesMessage::ConfirmDelete)),
            Tone::Danger,
            palette,
        ),
    ])
    .on_close(send(SavedQueriesMessage::CancelStep))
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

/// How many files the export copies; when some hits are gone, it says so.
fn copies_text(state: &SavedQueries, lang: Language) -> String {
    let copies = state.copies();
    let missing = state.results().map_or(0, Results::missing);
    if missing == 0 {
        return copies.to_string();
    }
    fill_template(
        lang.text(Msg::SavedQueriesExportCountOf),
        &[
            ("{copies}", &copies.to_string()),
            (
                "{hits}",
                &state
                    .results()
                    .map_or(0, |results| results.hits.len())
                    .to_string(),
            ),
            ("{missing}", &missing.to_string()),
        ],
    )
}

fn export_dialog<'a>(
    state: &SavedQueries,
    step: &ExportStep,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut body = Column::new().spacing(GAP_S);
    if let Some(problem) = state.problem() {
        body = body.push(page_kit::error_line(problem_text(problem, lang), palette));
    }
    body = body
        .push(page_kit::form_row(
            lang.text(Msg::SavedQueriesExportFolder),
            Column::new()
                .spacing(GAP_S)
                .push(page_kit::mono(
                    format::ellipsize_middle(
                        &step.folder.display().to_string(),
                        EXPORT_FOLDER_CHARS,
                    ),
                    TEXT_BODY,
                    palette.text,
                ))
                .push(kit::button(
                    lang.text(Msg::SavedQueriesChooseFolder),
                    Some(send(SavedQueriesMessage::PickFolder)),
                    Tone::Secondary,
                    palette,
                ))
                .into(),
            None,
            palette,
        ))
        .push(page_kit::form_row(
            lang.text(Msg::SavedQueriesExportCount),
            page_kit::sentence(copies_text(state, lang), palette),
            None,
            palette,
        ))
        .push(page_kit::form_row(
            lang.text(Msg::SavedQueriesExportCsv),
            page_kit::mono(
                lang.text(Msg::SavedQueriesExportCsvName).to_owned(),
                TEXT_BODY,
                palette.text,
            ),
            Some(page_kit::hint(
                lang.text(Msg::SavedQueriesExportCsvExplain),
                palette,
            )),
            palette,
        ))
        .push(page_kit::hint(
            lang.text(Msg::SavedQueriesExportPromise),
            palette,
        ));
    Frame::new(
        lang.text(Msg::SavedQueriesExportTitle),
        body,
        DialogSize::Medium,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        cancel_button(lang, palette),
        kit::button(
            lang.text(Msg::SavedQueriesExportConfirm),
            (!state.is_busy() && state.copies() > 0).then(|| send(SavedQueriesMessage::Export)),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(send(SavedQueriesMessage::CancelStep))
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

fn edit_dialog<'a>(
    state: &SavedQueries,
    home: &std::path::Path,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let creating = state.unsaved().is_some();
    let mut body = Column::new().spacing(GAP_S);
    if let Some(problem) = state.problem() {
        body = body.push(page_kit::error_line(problem_text(problem, lang), palette));
    }
    if creating {
        body = body.push(template_row(state, lang, palette));
    }
    body = body.push(page_kit::form_row(
        lang.text(Msg::ColumnName),
        page_kit::text_field(
            lang.text(Msg::SavedQueriesNamePlaceholder),
            state.name(),
            NAME_ID,
            Some(|typed| send(SavedQueriesMessage::NameChanged(typed))),
            send(SavedQueriesMessage::Save),
            palette,
        ),
        state
            .name()
            .trim()
            .is_empty()
            .then(|| page_kit::hint(lang.text(Msg::SavedQueriesNameHint), palette)),
        palette,
    ));
    if let Some(spec) = state.selected_spec() {
        body = body.push(page_kit::form_row(
            lang.text(Msg::SavedQueriesColumnCriteria),
            criteria_control(spec, lang, state, palette),
            None,
            palette,
        ));
    }
    body = body.push(page_kit::section(
        lang.text(Msg::SavedQueriesResult),
        palette,
    ));
    match state.results() {
        Some(results) => {
            for element in result_rows(results, lang, palette) {
                body = body.push(element);
            }
            for element in hit_rows(state, results, home, lang, palette) {
                body = body.push(element);
            }
            if results.gone() > 0 {
                if let Some(row) = absent_drive_row(results, lang, palette) {
                    body = body.push(row);
                }
                for element in remove_missing_rows(state, results, lang, palette) {
                    body = body.push(element);
                }
            }
        }
        None if state.problem().is_none() => {
            body = body.push(page_kit::hint(lang.text(Msg::SavedQueriesLoading), palette));
        }
        None => {}
    }
    let can_save = !state.is_busy() && !state.name().trim().is_empty() && state.has_change();
    Frame::new(
        lang.text(if creating {
            Msg::SavedQueriesDialogNew
        } else {
            Msg::SavedQueriesDialogEdit
        }),
        body,
        DialogSize::Board,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        cancel_button(lang, palette),
        kit::key_button(
            lang.text(Msg::SavedQueriesSave),
            "\u{2318}\u{23ce}",
            can_save.then(|| send(SavedQueriesMessage::Save)),
            if can_save {
                Tone::Primary
            } else {
                Tone::Secondary
            },
            palette,
        ),
    ])
    .on_close(send(SavedQueriesMessage::CancelStep))
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

fn criteria_control<'a>(
    spec: &QuerySpec,
    lang: Language,
    state: &SavedQueries,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = criteria(spec, lang, &state.kinds().catalog)
        .into_iter()
        .map(|(label, value)| page_kit::criterion(label, &value, palette))
        .collect();
    if items.is_empty() {
        items.push(page_kit::value_dim(
            lang.text(Msg::SavedQueriesCriteriaAll),
            palette,
        ));
    }
    items.push(kit::button(
        lang.text(Msg::SavedQueriesEditInSearch),
        Some(send(SavedQueriesMessage::EditInSearch)),
        Tone::Secondary,
        palette,
    ));
    Row::with_children(items)
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .into()
}

/// The figures: hits, their sum and the files that are gone.
fn result_rows<'a>(
    results: &Results,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let mut rows = vec![page_kit::form_row(
        lang.text(Msg::SavedQueriesSummaryHits),
        page_kit::value(results.hits.len().to_string(), palette),
        None,
        palette,
    )];
    let totals = results.totals();
    if !totals.is_empty() {
        rows.push(page_kit::form_row(
            lang.text(Msg::SavedQueriesSummarySum),
            page_kit::value(
                totals
                    .iter()
                    .map(|amount| format::amount_shown(amount, lang))
                    .collect::<Vec<_>>()
                    .join(" · "),
                palette,
            ),
            None,
            palette,
        ));
    }
    let missing = results.missing();
    if missing > 0 {
        rows.push(page_kit::form_row(
            lang.text(if missing == 1 {
                Msg::SavedQueriesSummaryMissingOne
            } else {
                Msg::SavedQueriesSummaryMissingOther
            }),
            page_kit::count_with_note(
                missing.to_string(),
                palette.error,
                missing_why(results, missing, lang),
                lang.text(Msg::SavedQueriesStillCounted).to_owned(),
                palette,
            ),
            None,
            palette,
        ));
    }
    rows
}

/// The first hits, or the missing ones while those are asked for. The cursor row is filled, a
/// marked one carries a tick before its name.
fn hit_rows<'a>(
    state: &SavedQueries,
    results: &Results,
    home: &std::path::Path,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let listed = state.listed_hits();
    if listed.is_empty() {
        return Vec::new();
    }
    let cursor = state
        .hit_cursor()
        .filter(|_| state.edit_focus() == EditFocus::Hits);
    let mut rows = Vec::new();
    for (at, hit) in listed.iter().enumerate() {
        let file_name = hit
            .path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let name = format::ellipsize_middle(&file_name, HIT_NAME_CHARS);
        let date_and_sender = [
            hit.fields
                .date
                .map(|date| format::iso_day_in(&date.format("%Y-%m-%d").to_string(), lang)),
            hit.fields.sender.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let (right, right_second) = match hit.fields.amount.as_ref() {
            Some(amount) => (
                Some(format::amount_shown(amount, lang)),
                (amount.minor_units < 0).then(|| lang.text(Msg::SavedQueriesHitCredit).to_owned()),
            ),
            None => (None, None),
        };
        let selected = cursor == Some(at);
        let line = page_kit::list_row_two(
            RowTwo {
                primary: if state.is_marked(&hit.path) {
                    format!("\u{2713} {name}")
                } else {
                    name
                },
                secondary: if hit.is_on_absent_drive() {
                    lang.text(Msg::SavedQueriesHitDriveAway).to_owned()
                } else if hit.missing {
                    lang.text(Msg::SavedQueriesHitGoneReason).to_owned()
                } else if date_and_sender.is_empty() {
                    lang.text(Msg::SavedQueriesHitNoFields).to_owned()
                } else {
                    date_and_sender
                },
                right,
                right_second,
                middle: hit.missing.then(|| missing_place(hit, home, lang)),
                lead: None,
                muted: false,
                action: hit.is_gone().then(|| RowAction {
                    label: lang.text(Msg::SavedQueriesHitShowFolder).to_owned(),
                    on_press: send(SavedQueriesMessage::ShowFolderOf(hit.path.clone())),
                }),
                action_room: listed.iter().any(|other| other.is_gone()),
            },
            selected,
            None,
            palette,
        );
        rows.push(line);
    }
    let left_out = results
        .hits
        .iter()
        .filter(|hit| hit.missing || results.missing() == 0)
        .count()
        .saturating_sub(VISIBLE_HITS);
    if left_out > 0 {
        rows.push(page_kit::hint(
            fill_template(
                lang.text(Msg::SavedQueriesHitsMore),
                &[("{count}", &left_out.to_string())],
            ),
            palette,
        ));
    }
    rows
}

fn problem_text(problem: &Problem, lang: Language) -> String {
    match problem {
        Problem::NameMissing => lang.text(Msg::SavedQueriesProblemName).to_owned(),
        Problem::Failed(detail) => fill_template(
            lang.text(Msg::SavedQueriesProblemFailed),
            &[("{detail}", detail)],
        ),
    }
}

/// What the missing hits say about themselves, once, behind the figure.
fn missing_why(results: &Results, missing: usize, lang: Language) -> String {
    let away = results
        .hits
        .iter()
        .filter(|hit| hit.is_on_absent_drive())
        .count();
    let gone = missing - away;
    if away == 0 {
        return if gone == 1 {
            lang.text(Msg::SavedQueriesMissingWhyGoneOne).to_owned()
        } else {
            fill_template(
                lang.text(Msg::SavedQueriesMissingWhyGone),
                &[("{gone}", &gone.to_string())],
            )
        };
    }
    fill_template(
        lang.text(Msg::SavedQueriesMissingWhy),
        &[("{gone}", &gone.to_string()), ("{away}", &away.to_string())],
    )
}

/// The place of a missing hit as a column of two lines: where it was last (with `~` for the home
/// folder) and when it was last seen.
fn missing_place(
    hit: &ncrs_index::QueryHit,
    home: &std::path::Path,
    lang: Language,
) -> (String, String) {
    let place = hit.path.parent().map_or_else(String::new, |parent| {
        let folder = format::shown_path(parent, home);
        if hit.is_on_absent_drive() {
            return folder;
        }
        fill_template(
            lang.text(Msg::SavedQueriesHitLastPlace),
            &[("{folder}", &folder)],
        )
    });
    let seen = hit.missing_since.map_or_else(String::new, |since| {
        fill_template(
            lang.text(Msg::SavedQueriesHitLastSeen),
            &[(
                "{date}",
                &format::iso_day_in(&since.format("%Y-%m-%d").to_string(), lang),
            )],
        )
    });
    (place, seen)
}

/// The name of the drive a path on a drive that is not connected lies on.
fn drive_name(path: &std::path::Path) -> String {
    path.components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .nth(1)
        .unwrap_or_default()
}

/// The sentence about a drive that is not connected. It sits under the list of hits, above the
/// box, because the box lies at the end of a long page and its last line is often out of view.
fn absent_drive_row<'a>(
    results: &Results,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let away = results.hits.iter().find(|hit| hit.is_on_absent_drive())?;
    Some(page_kit::hint(
        fill_template(
            lang.text(Msg::SavedQueriesDriveStillCounts),
            &[("{drive}", &drive_name(&away.path))],
        ),
        palette,
    ))
}

/// What may happen to the files that are gone: look where they were, or take them out with the save.
fn remove_missing_rows<'a>(
    state: &SavedQueries,
    results: &Results,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let gone = results.gone();
    let rows = vec![
        page_kit::sentence(
            if gone == 1 {
                lang.text(Msg::SavedQueriesGoneBoxTitleOne).to_owned()
            } else {
                fill_template(
                    lang.text(Msg::SavedQueriesGoneBoxTitle),
                    &[("{count}", &gone.to_string())],
                )
            },
            palette,
        ),
        page_kit::form_row(
            lang.text(Msg::SavedQueriesLookLabel),
            page_kit::hint_around_key(
                "",
                "\u{23ce}",
                lang.text(Msg::SavedQueriesLookFirst).to_owned(),
                palette,
            ),
            None,
            palette,
        ),
        page_kit::form_row(
            lang.text(Msg::SavedQueriesCleanLabel),
            kit::labelled_checkbox(
                if state.remove_missing() {
                    Check::On
                } else {
                    Check::Off
                },
                Some(send(SavedQueriesMessage::ToggleRemoveMissing)),
                Some(&format!(
                    "{}{}",
                    if state.edit_focus() == EditFocus::Check {
                        "\u{25b8} "
                    } else {
                        ""
                    },
                    fill_template(
                        lang.text(Msg::SavedQueriesRemoveMissing),
                        &[("{count}", &state.counted_gone_len().to_string())],
                    )
                )),
                palette,
            ),
            Some(
                Column::new()
                    .push(page_kit::hint(
                        lang.text(Msg::SavedQueriesRemoveMissingNote),
                        palette,
                    ))
                    .push(page_kit::hint_around_key(
                        lang.text(Msg::SavedQueriesMarkHintLead),
                        "\u{2423}",
                        lang.text(Msg::SavedQueriesMarkHint).to_owned(),
                        palette,
                    ))
                    .spacing(GAP_S)
                    .into(),
            ),
            palette,
        ),
    ];
    vec![
        iced::widget::container(Column::with_children(rows).spacing(GAP_S))
            .padding(GAP_S)
            .width(iced::Length::Fill)
            .style(ncrs_ui_kit::theme::outlined(palette))
            .into(),
    ]
}
