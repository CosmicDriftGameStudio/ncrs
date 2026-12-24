//! What the reports page and its dialogs show.

use std::path::{Component, Path};

use iced::widget::{container, Column, Row};
use iced::{alignment, Element, Length};
use ncrs_filing::query_work::{copies_of, QueryHit};
use ncrs_i18n::{Language, Msg};
use ncrs_index::{KindCatalog, QuerySpec};
use ncrs_ui_kit::confirm::{confirm_dialog, ConfirmFocus};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame};
use ncrs_ui_kit::hermes_kit::{self as page_kit, MenuItem, RowAction, RowTwo, GAP_S, TEXT_BODY};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::setting_rows::{RowButton, SettingRow};
use ncrs_ui_kit::theme::size::FIELD_WIDE;
use ncrs_ui_kit::ui::Ui;

use super::{
    templates, totals, Dialog, EditFocus, Message, Problem, SavedQueries, NAME_ID, VISIBLE_HITS,
};
use crate::message::Message as PageMessage;
use crate::page_list::{danger_entry, entry, Board, BoardLine, Item, Line, ENTER_KEY};
use crate::ui::question;
use crate::view::ViewCtx;

/// Characters of a file name in the list of hits, with the amount beside it,
/// and of the target folder, in the value column of the medium dialog.
const HIT_NAME_CHARS: usize = 48;
const EXPORT_FOLDER_CHARS: usize = 36;

/// The reports with the button under them.
pub fn board<'a>(page: &SavedQueries, ui: Ui<'_>) -> Board<'a> {
    let lang = ui.lang;
    let unless_busy = |message| (!page.busy).then_some(PageMessage::SavedQueries(message));
    let button =
        |label, message| RowButton::new(lang.text(label), unless_busy(message), Tone::Secondary);
    let reports = page.rows.iter().enumerate().map(|(index, query)| {
        let row = SettingRow::listed_buttons(
            query.name.clone(),
            Some(criteria_text(&query.spec, &page.kinds.catalog, lang)),
            page.hit_counts.get(&query.id).map(|&hits| {
                let text = lang.one_or(hits, Msg::SavedQueriesHitsOne, Msg::SavedQueriesHitsOther);
                lang.fill(text, &[("count", &format::grouped(hits as u64, lang))])
            }),
            vec![
                button(Msg::HermesPagesChange, Message::Edit(index)),
                button(Msg::SavedQueriesExport, Message::StartExport(index)),
                button(Msg::SettingsRemove, Message::AskDelete(index)),
            ],
            ui.palette,
        );
        let edit = unless_busy(Message::Edit(index));
        let export = unless_busy(Message::StartExport(index));
        let remove = unless_busy(Message::AskDelete(index));
        let line = BoardLine::row(Line::Report(query.id), 0)
            .enter(edit.clone())
            .menu(vec![
                vec![
                    entry(Msg::HermesPagesChange, ENTER_KEY, edit),
                    entry(Msg::SavedQueriesExport, "", export),
                ],
                vec![danger_entry(Msg::SettingsRemove, remove)],
            ]);
        Item::of(row, line)
    });
    let mut items: Vec<_> = reports.collect();
    let note = match &page.shown.exported {
        Some(done) => Some(lang.fill(
            Msg::SavedQueriesExportedNote,
            &[
                ("copied", &done.copied),
                ("existing", &done.skipped_existing),
                ("missing", &done.skipped_missing),
                ("csv", &file_name(&done.csv_path)),
            ],
        )),
        None if !items.is_empty() => None,
        None if page.busy => Some(lang.text(Msg::SavedQueriesLoading).to_owned()),
        None => Some(lang.text(Msg::SavedQueriesEmpty).to_owned()),
    };
    let problem = problem_text(page, lang).filter(|_| page.dialog().is_none());
    let add = [button(Msg::SavedQueriesNew, Message::New)];
    let new_line = BoardLine::of_buttons(Line::NewReport, &add);
    items.push(Item::of(
        SettingRow::adding_buttons(note, problem, add.into(), ui.palette),
        new_line,
    ));
    let mut board = Board::default();
    board.push(None, String::new(), items);
    board
}

fn problem_text(page: &SavedQueries, lang: Language) -> Option<String> {
    Some(match page.shown.problem.as_ref()? {
        Problem::NameMissing => lang.text(Msg::SavedQueriesProblemName).to_owned(),
        Problem::Failed(detail) => lang.fill(Msg::SavedQueriesProblemFailed, &[("detail", detail)]),
    })
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// What a query asks for, as name and value, in the order of the filters.
fn criteria(spec: &QuerySpec, kinds: &KindCatalog, lang: Language) -> Vec<(&'static str, String)> {
    let chosen_kind = spec.kind.as_ref();
    let mut found = vec![
        (
            Msg::SavedQueriesFieldKind,
            chosen_kind.map(|kind| lang.kind_label(kinds, kind).into_owned()),
        ),
        (
            Msg::SavedQueriesFieldYear,
            spec.year.map(|year| year.to_string()),
        ),
        (Msg::SavedQueriesFieldSender, spec.sender.clone()),
    ];
    let tags = spec.tags.iter().cloned();
    found.extend(tags.map(|tag| (Msg::SavedQueriesFieldTags, Some(tag))));
    found.push((Msg::SavedQueriesFieldFullText, spec.full_text.clone()));
    let asked = found.into_iter();
    asked
        .filter_map(|(label, value)| Some((lang.text(label), value?)))
        .collect()
}

/// What a query asks for in one line, short enough for a row.
fn criteria_text(spec: &QuerySpec, kinds: &KindCatalog, lang: Language) -> String {
    let asked = criteria(spec, kinds, lang).into_iter();
    let parts: Vec<_> = asked
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    if parts.is_empty() {
        lang.text(Msg::SavedQueriesCriteriaAll).to_owned()
    } else {
        parts.join(" · ")
    }
}

/// The dialog that is up: the question before a report is deleted, the export, or the name and
/// criteria of a report.
pub fn dialog<'a>(
    page: &SavedQueries,
    focus: ConfirmFocus,
    cx: &ViewCtx<'_>,
) -> Option<Element<'a, PageMessage>> {
    let ui = cx.ui();
    let cancel = Message::CancelStep;
    let (title, size, body, buttons) = match page.dialog()? {
        Dialog::Delete => {
            let name = page.selected().map_or("", |query| query.name.as_str());
            let text = ui
                .lang
                .fill(Msg::SavedQueriesDeleteQuestion, &[("name", &name)]);
            let send = PageMessage::SavedQueries;
            let asked = question::confirm(
                ui.lang.text(Msg::SavedQueriesDeleteConfirm).to_owned(),
                text,
                (Msg::SavedQueriesCancel, send(cancel)),
                (
                    Msg::SavedQueriesDeleteConfirm,
                    send(Message::ConfirmDelete),
                    Tone::Danger,
                ),
                (focus, cx.window_size, ui.lang),
            );
            return Some(confirm_dialog(asked, ui.palette));
        }
        Dialog::Export(folder) => {
            let export = page.can_export().then_some(Message::Export);
            let answer = |label, message, tone, side| {
                let caption = ui.lang.text(label);
                question::answer(caption, message, tone, focus == side, ui.palette)
            };
            (
                Msg::SavedQueriesExportTitle,
                DialogSize::Medium,
                export_form(page, folder, ui),
                vec![
                    answer(
                        Msg::SavedQueriesCancel,
                        Some(cancel.clone()),
                        Tone::Secondary,
                        ConfirmFocus::Cancel,
                    ),
                    answer(
                        Msg::SavedQueriesExportConfirm,
                        export,
                        Tone::Primary,
                        ConfirmFocus::Confirm,
                    ),
                ],
            )
        }
        Dialog::Edit => {
            let can_save = !page.busy && !page.name.trim().is_empty() && page.has_change();
            let title = if page.unsaved.is_some() {
                Msg::SavedQueriesDialogNew
            } else {
                Msg::SavedQueriesDialogEdit
            };
            let save = kit::key_button(
                ui.lang.text(Msg::SavedQueriesSave),
                "\u{2318}\u{21b5}",
                can_save.then_some(Message::Save),
                Tone::filled_if(can_save),
                ui.palette,
            );
            let leave = ui.button(
                Msg::SavedQueriesCancel,
                Some(cancel.clone()),
                Tone::Secondary,
            );
            let body = edit_form(page, cx.home, ui);
            (title, DialogSize::Board, body, vec![leave, save])
        }
    };
    let (heading, window) = (ui.lang.text(title), cx.window_size);
    let frame = Frame::new(heading, body, size, window, ui.lang, ui.palette)
        .buttons(buttons)
        .on_close(cancel)
        .into_element();
    Some(frame.map(PageMessage::SavedQueries))
}

/// The problem, then the rows of a form.
fn form<'a>(
    page: &SavedQueries,
    rows: Vec<Element<'a, Message>>,
    ui: Ui<'_>,
) -> Element<'a, Message> {
    let problem = problem_text(page, ui.lang).map(|text| page_kit::error_line(text, ui.palette));
    Column::with_children(problem.into_iter().chain(rows))
        .spacing(GAP_S)
        .into()
}

fn export_form<'a>(page: &SavedQueries, folder: &Path, ui: Ui<'_>) -> Element<'a, Message> {
    let mono = |text: String| page_kit::mono(text, TEXT_BODY, ui.palette.text);
    let pick = Message::PickFolder;
    let folder_text = format::ellipsize_middle(&folder.display().to_string(), EXPORT_FOLDER_CHARS);
    let target = Column::new()
        .spacing(GAP_S)
        .push(mono(folder_text))
        .push(ui.button(Msg::SavedQueriesChooseFolder, Some(pick), Tone::Secondary));
    let (hits, copies) = (page.hits().len(), copies_of(page.hits()));
    // When some hits are gone, it says so.
    let count = if copies == hits {
        copies.to_string()
    } else {
        let missing = hits - copies;
        ui.lang.fill(
            Msg::SavedQueriesExportCountOf,
            &[("copies", &copies), ("hits", &hits), ("missing", &missing)],
        )
    };
    let csv_name = mono(ui.lang.text(Msg::SavedQueriesExportCsvName).to_owned());
    let csv_hint = ui.hint(Msg::SavedQueriesExportCsvExplain);
    let rows = vec![
        ui.row(Msg::SavedQueriesExportFolder, target),
        ui.row(
            Msg::SavedQueriesExportCount,
            page_kit::sentence(count, ui.palette),
        ),
        ui.row_with_hint(Msg::SavedQueriesExportCsv, csv_name, Some(csv_hint)),
        ui.hint(Msg::SavedQueriesExportPromise),
    ];
    form(page, rows, ui)
}

fn edit_form<'a>(page: &SavedQueries, home: &Path, ui: Ui<'_>) -> Element<'a, Message> {
    let mut rows = Vec::new();
    if page.unsaved.is_some() {
        let templates = templates(page.this_year, ui.lang).into_iter().enumerate();
        let items: Vec<_> = templates
            .map(|(choice, (name, _))| MenuItem::new(ui.lang.text(name), Message::Template(choice)))
            .collect();
        let list = page_kit::dropdown(FIELD_WIDE, &items, page.template_choice, ui.palette);
        rows.push(ui.row(Msg::SavedQueriesTemplate, list));
    }
    let name = page_kit::text_field(
        ui.lang.text(Msg::SavedQueriesNamePlaceholder),
        &page.name,
        NAME_ID,
        Some(Message::NameChanged),
        Message::Save,
        ui.palette,
    );
    let nameless = page.name.trim().is_empty();
    let name_hint = nameless.then(|| ui.hint(Msg::SavedQueriesNameHint));
    rows.push(ui.row_with_hint(Msg::ColumnName, name, name_hint));
    if let Some(spec) = page.spec() {
        let control = criteria_control(spec, &page.kinds.catalog, ui);
        rows.push(ui.row(Msg::SavedQueriesColumnCriteria, control));
    }
    let result = ui.lang.text(Msg::SavedQueriesResult);
    rows.push(page_kit::section(result, ui.palette));
    if page.shown.hits.is_some() {
        rows.extend(result_rows(page.hits(), ui));
        rows.extend(hit_rows(page, home, ui));
        if page.hits().iter().any(QueryHit::is_gone) {
            rows.extend(absent_drive_row(page.hits(), ui));
            rows.push(remove_missing_box(page, ui));
        }
    } else if page.shown.problem.is_none() {
        rows.push(ui.hint(Msg::SavedQueriesLoading));
    }
    form(page, rows, ui)
}

fn criteria_control<'a>(spec: &QuerySpec, kinds: &KindCatalog, ui: Ui<'_>) -> Element<'a, Message> {
    let asked = criteria(spec, kinds, ui.lang).into_iter();
    let mut items: Vec<_> = asked
        .map(|(name, value)| page_kit::criterion(name, &value, ui.palette))
        .collect();
    if items.is_empty() {
        let all = ui.lang.text(Msg::SavedQueriesCriteriaAll);
        items.push(page_kit::value_dim(all, ui.palette));
    }
    let search = Message::EditInSearch;
    items.push(ui.button(Msg::SavedQueriesEditInSearch, Some(search), Tone::Secondary));
    Row::with_children(items)
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .into()
}

/// The figures: hits, their sum and the files that are gone.
fn result_rows<'a>(hits: &[QueryHit], ui: Ui<'_>) -> Vec<Element<'a, Message>> {
    let lang = ui.lang;
    let count = page_kit::value(hits.len().to_string(), ui.palette);
    let mut rows = vec![ui.row(Msg::SavedQueriesSummaryHits, count)];
    let sums: Vec<_> = totals(hits)
        .iter()
        .map(|amount| format::amount_shown(amount, lang))
        .collect();
    if !sums.is_empty() {
        let sum = page_kit::value(sums.join(" · "), ui.palette);
        rows.push(ui.row(Msg::SavedQueriesSummarySum, sum));
    }
    let away = hits.iter().filter(|hit| hit.is_on_absent_drive()).count();
    let gone = hits.iter().filter(|hit| hit.is_gone()).count();
    let missing = away + gone;
    if missing > 0 {
        // What the missing hits say about themselves, once, behind the figure.
        let why = match (away, gone) {
            (0, 1) => Msg::SavedQueriesMissingWhyGoneOne,
            (0, _) => Msg::SavedQueriesMissingWhyGone,
            _ => Msg::SavedQueriesMissingWhy,
        };
        let missing_count = page_kit::count_with_note(
            missing.to_string(),
            ui.palette.error,
            lang.fill(why, &[("gone", &gone), ("away", &away)]),
            lang.text(Msg::SavedQueriesStillCounted).to_owned(),
            ui.palette,
        );
        let (one, other) = (
            Msg::SavedQueriesSummaryMissingOne,
            Msg::SavedQueriesSummaryMissingOther,
        );
        rows.push(ui.row(lang.one_or(missing, one, other), missing_count));
    }
    rows
}

/// The first hits, or the missing ones while there are any. The cursor row is filled, a marked
/// one carries a tick before its name.
fn hit_rows<'a>(page: &SavedQueries, home: &Path, ui: Ui<'_>) -> Vec<Element<'a, Message>> {
    let lang = ui.lang;
    let has_keys = page.shown.focus == EditFocus::Hits;
    let cursor = page.hit_under_cursor().filter(|_| has_keys);
    let action_room = page.listed().any(QueryHit::is_gone);
    let mut rows: Vec<_> = page
        .listed()
        .map(|hit| {
            let marked = page.shown.marked.contains(&hit.path);
            let tick = if marked { "\u{2713} " } else { "" };
            let name = format::ellipsize_middle(&file_name(&hit.path), HIT_NAME_CHARS);
            let hit_amount = hit.fields.amount.as_ref();
            let is_credit = hit_amount.is_some_and(|amount| amount.minor_units < 0);
            let content = RowTwo {
                primary: format!("{tick}{name}"),
                secondary: about(hit, lang),
                right: hit_amount.map(|amount| format::amount_shown(amount, lang)),
                right_second: is_credit.then(|| lang.text(Msg::SavedQueriesHitCredit).to_owned()),
                middle: hit.missing.then(|| missing_place(hit, home, lang)),
                action: hit.is_gone().then(|| RowAction {
                    label: lang.text(Msg::SavedQueriesHitShowFolder).to_owned(),
                    on_press: Message::ShowFolderOf(hit.path.clone()),
                }),
                action_room,
            };
            let selected = cursor.is_some_and(|at| std::ptr::eq(at, hit));
            page_kit::list_row_two(content, selected, ui.palette)
        })
        .collect();
    let left_out = page.listable().skip(VISIBLE_HITS).count();
    if left_out > 0 {
        let more = lang.fill(Msg::SavedQueriesHitsMore, &[("count", &left_out)]);
        rows.push(page_kit::hint(more, ui.palette));
    }
    rows
}

/// The second line of a hit: why it is missing, or its date and sender.
fn about(hit: &QueryHit, lang: Language) -> String {
    if hit.is_on_absent_drive() {
        return lang.text(Msg::SavedQueriesHitDriveAway).to_owned();
    }
    if hit.missing {
        return lang.text(Msg::SavedQueriesHitGoneReason).to_owned();
    }
    let dated = hit.fields.date;
    let day = dated.map(|date| format::iso_day_in(&date.to_string(), lang));
    let known: Vec<_> = day.into_iter().chain(hit.fields.sender.clone()).collect();
    if known.is_empty() {
        return lang.text(Msg::SavedQueriesHitNoFields).to_owned();
    }
    known.join(" · ")
}

/// The place of a missing hit as a column of two lines: where it was last (with `~` for the home
/// folder) and when it was last seen.
fn missing_place(hit: &QueryHit, home: &Path, lang: Language) -> (String, String) {
    let parent_shown = hit
        .path
        .parent()
        .map(|parent| format::shown_path(parent, home));
    let place = parent_shown.map(|folder| {
        if hit.is_on_absent_drive() {
            return folder;
        }
        lang.fill(Msg::SavedQueriesHitLastPlace, &[("folder", &folder)])
    });
    let seen = hit.missing_since.map(|since| {
        let day = format::iso_day_in(&since.date_naive().to_string(), lang);
        lang.fill(Msg::SavedQueriesHitLastSeen, &[("date", &day)])
    });
    (place.unwrap_or_default(), seen.unwrap_or_default())
}

/// The sentence about a drive that is not connected. It sits under the list of hits, above the
/// box, because the box lies at the end of a long page and its last line is often out of view.
fn absent_drive_row<'a>(hits: &[QueryHit], ui: Ui<'_>) -> Option<Element<'a, Message>> {
    let away = hits.iter().find(|hit| hit.is_on_absent_drive())?;
    // The drive is the second folder of the path, as in `/Volumes/name`.
    let mut folders = away.path.components();
    let is_name = |part: &Component<'_>| matches!(part, Component::Normal(_));
    let volume = folders.by_ref().filter(is_name).nth(1);
    let drive = volume.map_or("".into(), |part| part.as_os_str().to_string_lossy());
    let text = Msg::SavedQueriesDriveStillCounts;
    let sentence = ui.lang.fill(text, &[("drive", &drive)]);
    Some(page_kit::hint(sentence, ui.palette))
}

/// What may happen to the files that are gone: look where they were, or take them out with the
/// save.
fn remove_missing_box<'a>(page: &SavedQueries, ui: Ui<'_>) -> Element<'a, Message> {
    let (lang, palette) = (ui.lang, ui.palette);
    let around_key = |before, key, after| {
        page_kit::hint_around_key(before, key, lang.text(after).to_owned(), palette)
    };
    let gone = page.hits().iter().filter(|hit| hit.is_gone()).count();
    let (one, other) = (
        Msg::SavedQueriesGoneBoxTitleOne,
        Msg::SavedQueriesGoneBoxTitle,
    );
    let title = lang.fill(lang.one_or(gone, one, other), &[("count", &gone)]);
    let has_keys = page.shown.focus == EditFocus::Check;
    let pointer = if has_keys { "\u{25b8} " } else { "" };
    let counted = page.counted_gone().len();
    let remove = lang.fill(Msg::SavedQueriesRemoveMissing, &[("count", &counted)]);
    let tick_box = kit::labelled_checkbox(
        Check::from(page.shown.remove_missing),
        Some(Message::ToggleRemoveMissing),
        Some(&format!("{pointer}{remove}")),
        palette,
    );
    let mark = lang.text(Msg::SavedQueriesMarkHintLead);
    let space_bar = lang.text(Msg::SpaceKeyNameSpace);
    let notes = Column::new()
        .push(ui.hint(Msg::SavedQueriesRemoveMissingNote))
        .push(around_key(mark, space_bar, Msg::SavedQueriesMarkHint))
        .spacing(GAP_S);
    let look = around_key("", "\u{21b5}", Msg::SavedQueriesLookFirst);
    let rows = Column::new()
        .push(page_kit::sentence(title, palette))
        .push(ui.row(Msg::SavedQueriesLookLabel, look))
        .push(ui.row_with_hint(Msg::SavedQueriesCleanLabel, tick_box, Some(notes)))
        .spacing(GAP_S);
    container(rows)
        .padding(GAP_S)
        .width(Length::Fill)
        .style(ncrs_ui_kit::theme::outlined(palette))
        .into()
}
