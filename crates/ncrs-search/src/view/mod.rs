//! The search view that stands in for a panel: title, fields, summary line and
//! the result rows. Pure view over [`SearchView`]; every click becomes a
//! [`SearchMessage`].
use std::path::Path;
use std::time::SystemTime;

use iced::widget::Column;
use iced::widget::{column, container, mouse_area, text};
use iced::{Element, Length};

use ncrs_core::{DateFormat, Selection};
use ncrs_i18n::{fill_template, FuturamaName, Language, Msg};
use ncrs_index::{MailOrigin, QueryHit};
use ncrs_ui_kit::file_icon::icon_kind;
use ncrs_ui_kit::file_row::{tag_star, RowClick};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::hit_card::{
    hit_card, hit_card_titles, hit_detail_line, hit_ink, HitCard, HitIcon, HitSpan,
};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::engine::LineMatch;
use crate::filters::SearchFilters;
use crate::message::SearchMessage;
use crate::view_state::{FileResult, RowRef, SearchField, SearchView};

mod empty;
mod filters;
mod form;
mod mail;
mod status_keys;
mod summary;
use form::header;
use mail::mail_result_row;

pub const NAMES_ID: &str = "search-names";
pub const QUERY_ID: &str = "search-query";
pub const EXCLUDE_ID: &str = "search-exclude";
pub const FOLDER_ID: &str = "search-folder";
pub const ORIGIN_ID: &str = "search-origin";
/// No widget has it, so focusing it takes the keys from the fields.
pub const LIST_ID: &str = "search-list";

pub fn field_id(field: SearchField) -> &'static str {
    match field {
        SearchField::Names => NAMES_ID,
        SearchField::Folder => FOLDER_ID,
        SearchField::Query => QUERY_ID,
        SearchField::Exclude => EXCLUDE_ID,
        SearchField::Origin => ORIGIN_ID,
        SearchField::List => LIST_ID,
    }
}

const FIELD_ROW_HEIGHT: f32 = 28.0;

/// The search view of `search`, with `visible_rows` result rows.
pub fn view<'a>(
    search: &'a SearchView,
    visible_rows: usize,
    ctx: ViewCtx<'a>,
) -> Element<'a, SearchMessage> {
    let head = header(search, &ctx);
    let ViewCtx {
        lang,
        palette,
        home,
        is_active,
        side_is_remote,
        date_format,
        ..
    } = ctx;
    let listed =
        search.scroll_offset..(search.scroll_offset + visible_rows).min(search.row_count());
    let rows = listed.filter_map(|index| match search.row_at(index)? {
        RowRef::File(file) => {
            let result = search.results.get(file)?;
            result_row(search, result, index, is_active, date_format, lang, palette)
        }
        RowRef::Mail(place) => {
            let found = search.mail.shown_at(place)?;
            Some(mail_result_row(
                search, found, index, is_active, lang, palette, home,
            ))
        }
    });

    let boxed = search.row_count() == 0 && empty::shows_box(search);
    let body: Element<'a, SearchMessage> = if boxed {
        empty::empty_box(
            search,
            empty::BoxCtx {
                lang,
                palette,
                home,
                side_is_remote,
                mail_blocked: &ctx.mail_blocked,
            },
        )
    } else if search.row_count() == 0 {
        container(empty_note(search, lang, palette))
            .padding(spacing::CELL_PADDING_X)
            .into()
    } else {
        Column::with_children(rows).into()
    };

    let mut parts = column![head];
    if !boxed {
        parts = parts.push(hit_card_titles(
            lang.text(Msg::ColumnName),
            lang.text(Msg::ColumnSize),
            lang.text(Msg::ColumnModified),
            shows_hermes_column(search).then(|| lang.text(Msg::ColumnHermes)),
            palette,
        ));
    }
    let framed = parts.push(container(body).height(Length::Fill).width(Length::Fill));
    mouse_area(kit::panel_frame(framed, palette))
        .on_scroll(SearchMessage::Scrolled)
        .into()
}

/// The note in the list while nothing is listed and no box explains it: how to start, that the
/// folder is missing, or that the search is still on.
fn empty_note<'a>(
    search: &SearchView,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let mut lines = Column::new().spacing(spacing::LINE_GAP);
    if search.folder_missing {
        lines = lines.push(kit::error_line(
            lang.text(Msg::SearchFolderMissing),
            palette,
        ));
    } else {
        let nothing_asked = search.names.trim().is_empty() && search.content_text().is_empty();
        if nothing_asked {
            let hint = if search.in_files {
                Msg::SearchHintInFiles
            } else {
                Msg::SearchHint
            };
            lines = lines.push(
                text(lang.text(hint).to_owned())
                    .size(font_size::ROW)
                    .color(palette.dim_text),
            );
        }
    }
    if index_is_missing(search) {
        lines = lines.push(kit::text_link(
            lang.text(Msg::IndexSetupConfirm),
            SearchMessage::SetUpIndex,
            palette,
        ));
    }
    lines.into()
}

/// What the search view's tab in the title bar says.
pub fn title(search: &SearchView, lang: Language) -> String {
    title_at(search, lang, Path::new(""))
}

/// [`title`] with the folder of the search written relative to `home`.
pub fn title_at(search: &SearchView, lang: Language, home: &Path) -> String {
    let plain = title_without_theme(search, lang, home);
    match lang.futurama_name(FuturamaName::ActionSearch) {
        Some(theme) => format!("{plain} ({theme})"),
        None => plain,
    }
}

pub fn title_without_theme(search: &SearchView, lang: Language, home: &Path) -> String {
    fill_template(
        lang.text(Msg::SearchTitle),
        &[("{path}", last_folder_name(&folder_shown(search, home)))],
    )
}

/// The tab has little room, so it names only the last folder; the folder field has the full path.
fn last_folder_name(shown: &str) -> &str {
    shown
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(shown)
}

/// The folder field: a folder that was not typed is written as `~/…` below `home`.
fn folder_shown(search: &SearchView, home: &Path) -> String {
    if search.folder_text == search.root.display().to_string() {
        format::home_relative(&search.root, home)
    } else {
        search.folder_text.clone()
    }
}

/// The mail a file came by, from what the index knows of it.
fn file_from_mail<'a>(search: &'a SearchView, result: &FileResult) -> Option<&'a MailOrigin> {
    search
        .provenance_of(&result.path)
        .and_then(|found| found.from_mail.as_ref())
        .or_else(|| {
            let hit = search
                .filters
                .as_ref()
                .filter(|_| search.is_filtered())
                .and_then(|filters| filters.hit_at(&result.path))?;
            hit.from_mail.as_ref()
        })
}

/// What the Hermes column marks for the hit under the cursor, in words for the status bar.
/// `None` where the column marks nothing.
pub fn cursor_hermes_note(search: &SearchView, lang: Language) -> Option<String> {
    let index = search.cursor?;
    let marks: Vec<&str> = match search.row_at(index)? {
        RowRef::Mail(_) => {
            let hit = &search.mail_at(index)?.hit;
            if hit.filed_to.is_some() {
                vec![lang.text(Msg::SearchHermesNoteFiled)]
            } else if hit.attachment_names.is_empty() {
                Vec::new()
            } else {
                vec![lang.text(Msg::SearchHermesNoteUnread)]
            }
        }
        RowRef::File(_) => {
            let result = search.file_at(index)?;
            let filed = search
                .provenance_of(&result.path)
                .is_some_and(|found| found.filed);
            let by_mail = file_from_mail(search, result).is_some();
            let mut marks = Vec::new();
            if filed {
                marks.push(lang.text(Msg::SearchHermesNoteFiled));
            }
            if by_mail {
                marks.push(lang.text(Msg::SearchHermesNoteMail));
            }
            marks
        }
    };
    (!marks.is_empty()).then(|| {
        fill_template(
            lang.text(Msg::SearchHermesNote),
            &[("{marks}", &marks.join(" \u{b7} "))],
        )
    })
}

/// The search asked the index for words and found none open.
fn index_is_missing(search: &SearchView) -> bool {
    search
        .filters
        .as_ref()
        .and_then(SearchFilters::problem)
        .or_else(|| search.mail.problem())
        == Some(ncrs_core::INDEX_NOT_OPEN)
}

/// Whether a hit has a Hermes mark: a mail, a filed file or one that came by mail. Without one
/// the list leaves the column out and the names get its width.
fn shows_hermes_column(search: &SearchView) -> bool {
    (0..search.row_count()).any(|index| match search.row_at(index) {
        Some(RowRef::Mail(_)) => true,
        Some(RowRef::File(file)) => search.results.get(file).is_some_and(|result| {
            search
                .provenance_of(&result.path)
                .is_some_and(|found| found.filed)
                || file_from_mail(search, result).is_some()
        }),
        None => false,
    })
}

/// One hit as a row of the panel's file list: name, folder below the search
/// root, size and date, and under them what the hit matched.
fn result_row<'a>(
    search: &'a SearchView,
    result: &'a FileResult,
    index: usize,
    panel_active: bool,
    date_format: DateFormat,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, SearchMessage>> {
    let mark = Selection {
        tagged: search.is_tagged(index),
        cursor: search.cursor == Some(index),
    };
    let height = search.row_height();
    let entry = result.entry()?;
    let ink = hit_ink(mark, panel_active, palette);
    let (chips, mut facts) = hit_details(search, result, lang);
    let provenance = search.provenance_of(&result.path);
    let from_mail = file_from_mail(search, result);
    let came_by_mail = from_mail.map(|origin| {
        fill_template(
            lang.text(Msg::PanelFooterFromMail),
            &[
                ("{sender}", mail::sender_name(&origin.sender)),
                (
                    "{date}",
                    &format::mail_day(origin.sent_at.map(SystemTime::from), search.now, lang),
                ),
            ],
        )
    });
    if let Some(note) = &came_by_mail {
        if !facts.is_empty() {
            facts.push(HitSpan::Plain(" \u{b7} ".to_owned()));
        }
        facts.push(HitSpan::Plain(note.clone()));
    }
    let name = entry.name.to_string_lossy().into_owned();
    let card = hit_card(
        HitCard {
            prefix: tag_star(
                mark,
                panel_active,
                palette,
                height,
                SearchMessage::ToggleTagAt(index),
            ),
            icon: HitIcon::File(icon_kind(&entry, None)),
            name,
            size: if result.is_dir {
                String::new()
            } else {
                format::size_compact(result.size, lang)
            },
            changed: format::time_in(result.modified, date_format, lang),
            detail: hit_detail_line(&format::folder_below(&result.path, &search.root), ink),
            chips,
            facts,
            state_tip: provenance
                .filter(|found| found.filed)
                .map(|_| state_label(HermesFileState::Filed, lang).to_owned())
                .unwrap_or_default(),
            state: provenance
                .filter(|found| found.filed)
                .map(|_| HermesFileState::Filed),
            came_by_mail,
            hermes_column: shows_hermes_column(search),
            faded: false,
            mark,
            height,
        },
        panel_active,
        palette,
        |click| match click {
            RowClick::Tag => SearchMessage::ToggleTagAt(index),
            RowClick::Cursor => SearchMessage::RowClicked(index),
            RowClick::Open => SearchMessage::RowActivated(index),
        },
    );
    Some(
        mouse_area(card)
            .on_right_press(SearchMessage::ContextAt(index))
            .into(),
    )
}

/// What the third line of a hit says: the tags and facts of a document of the
/// index, else the first matching line.
fn hit_details(
    search: &SearchView,
    result: &FileResult,
    lang: Language,
) -> (Vec<String>, Vec<HitSpan>) {
    if let Some((filters, hit)) = search
        .filters
        .as_ref()
        .filter(|_| search.is_filtered())
        .and_then(|filters| filters.hit_at(&result.path).map(|hit| (filters, hit)))
    {
        return index_details(filters, hit, lang);
    }
    if !search.third_line {
        return (Vec::new(), Vec::new());
    }
    let Some(first) = result.first_match() else {
        return (Vec::new(), Vec::new());
    };
    let mut spans = match_spans(first);
    if let Some(count) = more_matches_text(result, lang) {
        spans.push(HitSpan::Plain(format!("  {count}")));
    }
    (Vec::new(), spans)
}

/// The "+3" behind the first matching line; nothing for a file with one.
fn more_matches_text(result: &FileResult, lang: Language) -> Option<String> {
    let more = result.more_matches();
    (more > 0).then(|| {
        fill_template(
            lang.text(Msg::SearchMoreMatches),
            &[("{count}", &more.to_string())],
        )
    })
}

/// A document of the index: the tags it has, and the date and the amount.
fn index_details(
    filters: &SearchFilters,
    hit: &QueryHit,
    lang: Language,
) -> (Vec<String>, Vec<HitSpan>) {
    let kinds = filters.kinds();
    let fields = &hit.fields;
    let own = fields.own_tags();
    let kind_tag = fields.kind.as_deref().map(|kind| kinds.kind_tag(kind));
    let kind_first: Vec<String> = kind_tag
        .into_iter()
        .filter(|tag| !own.contains(tag))
        .collect();
    let chips = kind_first
        .into_iter()
        .chain(own)
        .map(|tag| mail::chip_text(kinds, lang, &tag))
        .collect();
    let facts = [
        fields
            .date
            .map(|day| format::iso_day_in(&day.format("%Y-%m-%d").to_string(), lang)),
        fields
            .amount
            .as_ref()
            .map(|amount| format::amount_shown(amount, lang)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    (chips, vec![HitSpan::Plain(facts)])
}

/// The line cut at the matches, which are drawn bold and underlined. Ranges
/// come from the engine as byte offsets into the stored text; one that does not
/// fall on characters of it is skipped rather than trusted.
fn match_spans(matched: &LineMatch) -> Vec<HitSpan> {
    let mut spans = Vec::new();
    let mut at = 0;
    for range in &matched.ranges {
        let (Some(before), Some(hit)) = (
            matched.text.get(at..range.start),
            matched.text.get(range.clone()),
        ) else {
            continue;
        };
        if !before.is_empty() {
            spans.push(HitSpan::Plain(before.to_owned()));
        }
        spans.push(HitSpan::Match(hit.to_owned()));
        at = range.end;
    }
    if let Some(rest) = matched.text.get(at..) {
        if !rest.is_empty() {
            spans.push(HitSpan::Plain(rest.to_owned()));
        }
    }
    spans
}

#[cfg(test)]
mod tests;
