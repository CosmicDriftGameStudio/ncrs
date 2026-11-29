//! The search view that stands in for a panel: title, fields, summary line and
//! the result rows. Pure view over [`SearchView`]; every click becomes a
//! [`SearchMessage`].
use std::rc::Rc;
use std::time::SystemTime;

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, row, text, text_input};
use iced::widget::{tooltip, Column, Row};
use iced::{alignment, Element, Length};

use ncrs_core::{PanelSide, Selection};
use ncrs_i18n::{fill_template, FuturamaName, Language, Msg};
use ncrs_index::QueryHit;
use ncrs_ui_kit::file_icon::icon_kind;
use ncrs_ui_kit::file_row::{tag_star, RowClick};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit::{self, MenuItem};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::hit_card::{
    hit_card, hit_card_titles, hit_detail_line, hit_ink, HitCard, HitIcon, HitSpan,
};
use ncrs_ui_kit::key_intercept::key_intercept;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::layout;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::{TogglePress, ToggleShortcuts, ViewCtx};
use crate::engine::{LineMatch, SearchError};
use crate::filters::{Facet, FacetValue, MailFilters, SearchFilters};
use crate::message::SearchMessage;
use crate::view_state::{FileResult, RowRef, SearchField, SearchView};

mod mail;
use mail::{mail_filter_controls, mail_result_row, mails_summary, mails_to_filter, origin_row};

pub const NAMES_ID: &str = "search-names";
pub const QUERY_ID: &str = "search-query";
pub const EXCLUDE_ID: &str = "search-exclude";
pub const FOLDER_ID: &str = "search-folder";
pub const ORIGIN_ID: &str = "search-origin";

pub fn field_id(field: SearchField) -> &'static str {
    match field {
        SearchField::Names => NAMES_ID,
        SearchField::Folder => FOLDER_ID,
        SearchField::Query => QUERY_ID,
        SearchField::Exclude => EXCLUDE_ID,
        SearchField::Origin => ORIGIN_ID,
    }
}

const FIELD_ROW_HEIGHT: f32 = 28.0;
const TOGGLE_WIDTH: f32 = 28.0;

/// The search view of `search`, with `visible_rows` result rows.
pub fn view<'a>(
    search: &'a SearchView,
    visible_rows: usize,
    ctx: ViewCtx<'a>,
) -> Element<'a, SearchMessage> {
    let ViewCtx {
        lang,
        palette,
        is_active,
        side_is_remote,
        shortcuts,
        toggle_for_press,
    } = ctx;
    let listed =
        search.scroll_offset..(search.scroll_offset + visible_rows).min(search.row_count());
    let rows = listed.filter_map(|index| match search.row_at(index)? {
        RowRef::File(file) => {
            let result = search.results.get(file)?;
            result_row(search, result, index, is_active, lang, palette)
        }
        RowRef::Mail(place) => {
            let found = search.mail.shown_at(place)?;
            Some(mail_result_row(
                search, found, index, is_active, lang, palette,
            ))
        }
    });

    let body: Element<'a, SearchMessage> = if search.row_count() == 0 {
        let note = text(empty_text(search, lang))
            .size(font_size::ROW)
            .color(palette.dim_text);
        let mut lines = Column::new().push(note).spacing(spacing::LINE_GAP);
        if shows_mail_scope(search) {
            lines = lines.push(
                row![
                    text(lang.text(Msg::SearchMailScopeNote))
                        .size(font_size::ROW)
                        .color(palette.dim_text),
                    hermes_kit::link(
                        lang.text(Msg::SearchOpenAccounts),
                        Some(SearchMessage::OpenAccounts),
                        palette,
                    ),
                ]
                .spacing(spacing::XS)
                .align_y(alignment::Vertical::Center),
            );
        }
        container(lines).padding(spacing::CELL_PADDING_X).into()
    } else {
        Column::with_children(rows).into()
    };

    let framed = column![
        header(
            search,
            lang,
            palette,
            side_is_remote,
            &toggle_for_press,
            &shortcuts
        ),
        hit_card_titles(
            lang.text(Msg::ColumnName),
            lang.text(Msg::ColumnSize),
            lang.text(Msg::ColumnModified),
            lang.text(Msg::ColumnHermes),
            palette,
        ),
        container(body).height(Length::Fill).width(Length::Fill),
    ];
    mouse_area(kit::panel_frame(framed, palette))
        .on_scroll(SearchMessage::Scrolled)
        .into()
}

/// What the search view's tab in the title bar says.
pub fn title(search: &SearchView, lang: Language) -> String {
    let plain = fill_template(
        lang.text(Msg::SearchTitle),
        &[("{path}", &search.root.display().to_string())],
    );
    match lang.futurama_name(FuturamaName::ActionSearch) {
        Some(theme) => format!("{plain} ({theme})"),
        None => plain,
    }
}

fn header<'a>(
    search: &'a SearchView,
    lang: Language,
    palette: &Palette,
    side_is_remote: bool,
    toggle_for_press: &TogglePress<'a>,
    shortcuts: &ToggleShortcuts,
) -> Element<'a, SearchMessage> {
    // Wrapped so the toggle keys act in the field: it would type their
    // character (Option+C is a "ç" on a Mac) before any key routing sees them.
    let field = |placeholder: &'a str,
                 value: &'a str,
                 id: &'static str,
                 changed: fn(String) -> SearchMessage,
                 submit: SearchMessage| {
        let press = Rc::clone(toggle_for_press);
        key_intercept(
            text_input(placeholder, value)
                .id(id)
                .on_input(changed)
                .on_submit(submit)
                .size(font_size::ROW)
                .padding([spacing::XS, spacing::M])
                .style(theme::search_input(palette))
                .width(Length::Fill),
            move |key, physical_key, modifiers| press(key.clone(), physical_key, modifiers),
        )
    };
    // The index answers a search with filters; its words ignore these.
    let toggles_disabled = search.is_filtered();
    let toggle = |label: &'static str,
                  tip: Msg,
                  shortcut: &Option<String>,
                  on: bool,
                  message: SearchMessage| {
        let look = theme::search_toggle(palette, on, toggles_disabled);
        let tip_text = match shortcut {
            Some(keys) => format!("{} ({keys})", lang.text(tip)),
            None => lang.text(tip).to_owned(),
        };
        ncrs_ui_kit::kit::tooltip(
            button(
                text(label)
                    .size(font_size::COLUMN_HEADER)
                    .font(ncrs_ui_kit::APP_FONT)
                    .align_x(alignment::Horizontal::Center)
                    .width(Length::Fill),
            )
            .width(TOGGLE_WIDTH)
            .padding(spacing::XS)
            .style(look)
            .on_press_maybe((!toggles_disabled).then_some(message)),
            tip_text,
            tooltip::Position::Bottom,
            palette,
        )
    };
    let label_width = label_column_width(lang, search.filters.is_some());
    let labelled = |label: Msg, input: Element<'a, SearchMessage>| {
        row![
            text(lang.text(label))
                .size(font_size::COLUMN_HEADER)
                .color(palette.dim_text)
                .wrapping(Wrapping::None)
                .width(label_width),
            input,
        ]
        .align_y(alignment::Vertical::Center)
    };

    let names = field(
        lang.text(Msg::SearchNamesPlaceholder),
        &search.names,
        NAMES_ID,
        SearchMessage::NamesChanged,
        SearchMessage::Activate,
    );
    let folder: Element<'a, SearchMessage> = if side_is_remote {
        text(&search.folder_text)
            .size(font_size::ROW)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
            .width(Length::Fill)
            .into()
    } else {
        row![
            field(
                "",
                &search.folder_text,
                FOLDER_ID,
                SearchMessage::FolderChanged,
                SearchMessage::FolderChanged(search.folder_text.clone()),
            ),
            kit::button(
                lang.text(Msg::SearchChooseFolder),
                Some(SearchMessage::ChooseFolder),
                Tone::Secondary,
                palette,
            ),
        ]
        .spacing(hermes_kit::GAP_S)
        .align_y(alignment::Vertical::Center)
        .into()
    };
    let in_files_box = kit::labelled_checkbox(
        if search.in_files {
            Check::On
        } else {
            Check::Off
        },
        Some(SearchMessage::ToggleInFiles),
        Some(lang.text(Msg::SearchInFilesLabel)),
        palette,
    );
    let query_row = row![
        field(
            lang.text(Msg::SearchQueryPlaceholder),
            &search.query,
            QUERY_ID,
            SearchMessage::QueryChanged,
            SearchMessage::Activate,
        ),
        toggle(
            "Aa",
            Msg::SearchTooltipCase,
            &shortcuts.case,
            search.case_sensitive,
            SearchMessage::ToggleCase
        ),
        toggle(
            "ab",
            Msg::SearchTooltipWord,
            &shortcuts.whole_word,
            search.whole_word,
            SearchMessage::ToggleWholeWord
        ),
        toggle(
            ".*",
            Msg::SearchTooltipRegex,
            &shortcuts.regex,
            search.regex,
            SearchMessage::ToggleRegex
        ),
    ]
    .spacing(spacing::XS)
    .align_y(alignment::Vertical::Center);

    let exclude = field(
        lang.text(Msg::SearchExcludePlaceholder),
        &search.exclude,
        EXCLUDE_ID,
        SearchMessage::ExcludeChanged,
        SearchMessage::Activate,
    );

    let (status_text, status_color) = status_line(search, lang, palette);
    let status = text(status_text)
        .size(font_size::COLUMN_HEADER)
        .color(status_color)
        .wrapping(Wrapping::None);
    let mut fields = column![
        container(names).height(FIELD_ROW_HEIGHT),
        container(labelled(Msg::SearchFolderLabel, folder)).height(FIELD_ROW_HEIGHT),
        container(in_files_box).height(FIELD_ROW_HEIGHT),
    ]
    .spacing(spacing::XS);
    if search.in_files {
        fields = fields.push(container(query_row).height(FIELD_ROW_HEIGHT));
    }
    fields =
        fields.push(container(labelled(Msg::SearchExcludeLabel, exclude)).height(FIELD_ROW_HEIGHT));
    let height = layout::search_header_height(search.filters.is_some(), search.in_files);
    match search.filters.as_ref() {
        Some(filters) => {
            fields = fields
                .push(
                    container(labelled(
                        Msg::SearchOriginLabel,
                        origin_row(search, lang, palette),
                    ))
                    .height(FIELD_ROW_HEIGHT),
                )
                .push(filter_row(filters, mails_to_filter(search), lang, palette))
                .push(filter_hint(filters, lang, palette))
                .push(summary_row(search, filters, status, lang, palette));
        }
        None => fields = fields.push(status),
    }
    fields = fields.push(hit_list_row(search, lang, palette));
    container(fields)
        .padding([2.0, spacing::CELL_PADDING_X])
        .height(height)
        .width(Length::Fill)
        .clip(true)
        .into()
}

/// The hits as a list in one of the panels; nothing to open without hits.
fn hit_list_row<'a>(
    search: &SearchView,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let open = |label: Msg, side: PanelSide| {
        hermes_kit::secondary(
            lang.text(label),
            (!search.results.is_empty() && !search.running)
                .then_some(SearchMessage::OpenHitList(side)),
            palette,
        )
    };
    row![
        iced::widget::Space::new().width(Length::Fill),
        text(lang.text(Msg::SearchHitsAsListLabel))
            .size(font_size::COLUMN_HEADER)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
        open(Msg::SearchOpenHitsLeft, PanelSide::Left),
        open(Msg::SearchOpenHitsRight, PanelSide::Right),
    ]
    .spacing(hermes_kit::GAP_S)
    .align_y(alignment::Vertical::Center)
    .height(layout::SEARCH_HIT_ROW_HEIGHT)
    .into()
}

/// A filter of the row: what it is called, what is chosen and what it offers.
struct FilterControl {
    label: Msg,
    clear: SearchMessage,
    chosen: Option<String>,
    items: Vec<MenuItem<SearchMessage>>,
}

fn filter_controls(filters: &SearchFilters, lang: Language) -> Vec<FilterControl> {
    let counts = filters.counts();
    let selection = filters.selection();
    let kinds = filters.kinds();
    let item = |label: String, count: usize, value: FacetValue| {
        let mark = if selection.holds(&value, kinds) {
            "✓ "
        } else {
            ""
        };
        MenuItem::new(
            format!("{mark}{label} ({count})"),
            SearchMessage::ToggleFacet(value),
        )
    };
    let chosen_tags = (!selection.tags.is_empty()).then(|| {
        selection
            .tags
            .iter()
            .map(|tag| lang.tag_label(kinds, tag))
            .collect::<Vec<_>>()
            .join(", ")
    });
    vec![
        FilterControl {
            label: Msg::DocumentSearchFacetTags,
            clear: SearchMessage::ClearFacet(Facet::Tags),
            chosen: chosen_tags,
            items: counts
                .tags
                .iter()
                .map(|(tag, count)| {
                    item(
                        lang.tag_label(kinds, tag),
                        *count,
                        FacetValue::Tag(tag.clone()),
                    )
                })
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetKind,
            clear: SearchMessage::ClearFacet(Facet::Kind),
            chosen: selection
                .kind
                .as_deref()
                .map(|kind| lang.kind_label(kinds, kind).into_owned()),
            items: counts
                .kinds
                .iter()
                .map(|(kind, count)| {
                    item(
                        lang.kind_label(kinds, kind).into_owned(),
                        *count,
                        FacetValue::Kind(kind.clone()),
                    )
                })
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetYear,
            clear: SearchMessage::ClearFacet(Facet::Year),
            chosen: selection.year.map(|year| year.to_string()),
            items: counts
                .years
                .iter()
                .map(|(year, count)| item(year.to_string(), *count, FacetValue::Year(*year)))
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetSender,
            clear: SearchMessage::ClearFacet(Facet::Sender),
            chosen: selection.sender.clone(),
            items: counts
                .senders
                .iter()
                .map(|(name, count)| item(name.clone(), *count, FacetValue::Sender(name.clone())))
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetRecipient,
            clear: SearchMessage::ClearFacet(Facet::Recipient),
            chosen: selection.recipient.clone(),
            items: counts
                .recipients
                .iter()
                .map(|(name, count)| {
                    item(name.clone(), *count, FacetValue::Recipient(name.clone()))
                })
                .collect(),
        },
    ]
}

/// The five filters of the files, always: one without values is shown dimmed.
/// Account and mailbox come after them while mails are listed.
fn filter_row<'a>(
    filters: &'a SearchFilters,
    mail: Option<&MailFilters>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let controls = filter_controls(filters, lang)
        .into_iter()
        .chain(mail.map(mail_filter_controls).unwrap_or_default());
    Row::with_children(controls.map(|control| {
        hermes_kit::filter(
            lang.text(control.label),
            control.chosen.as_deref(),
            &control.items,
            Length::FillPortion(1),
            control.clear,
            palette,
        )
    }))
    .spacing(hermes_kit::GAP_S)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The advance of a glyph of the UI font in ems: the narrow letters of a label
/// are not narrower than this in it, which the estimate of the width assumes.
const UI_FONT_ADVANCE_EM: f32 = 0.62;

/// The width the longest label of the fields needs in `lang`, and a gap.
fn label_column_width(lang: Language, origin_shown: bool) -> f32 {
    let origin = origin_shown.then_some(Msg::SearchOriginLabel);
    let widest = [Msg::SearchExcludeLabel, Msg::SearchFolderLabel]
        .into_iter()
        .chain(origin)
        .map(|label| {
            let text = lang.text(label);
            let advance =
                text.chars().count() as f32 * UI_FONT_ADVANCE_EM * font_size::COLUMN_HEADER;
            format::estimated_width(text, font_size::COLUMN_HEADER).max(advance)
        })
        .fold(0.0, f32::max);
    widest + hermes_kit::GAP_S
}

/// That the filters look at the index, and while values are chosen that they
/// apply together.
fn filter_hint<'a>(
    filters: &SearchFilters,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let selection = filters.selection();
    if selection.is_empty() {
        return hermes_kit::hint(String::new(), palette);
    }
    let kinds = filters.kinds();
    let chosen: Vec<String> = selection
        .year
        .map(|year| year.to_string())
        .into_iter()
        .chain(
            selection
                .kind
                .as_deref()
                .map(|kind| lang.kind_label(kinds, kind).into_owned()),
        )
        .chain(selection.recipient.clone())
        .chain(selection.sender.clone())
        .chain(selection.tags.iter().map(|tag| lang.tag_label(kinds, tag)))
        .collect();
    let together = fill_template(
        lang.text(Msg::DocumentSearchFiltersTogether),
        &[(
            "{values}",
            &chosen.join(&format!(" {} ", lang.text(Msg::DocumentSearchFiltersAnd))),
        )],
    );
    hermes_kit::hint(
        format!("{} {together}", lang.text(Msg::SearchFiltersHint)),
        palette,
    )
}

/// The summary line with, at its right, the link that hands the search to the
/// reports: to a new one, or over the one the search was opened from.
fn summary_row<'a>(
    search: &SearchView,
    filters: &SearchFilters,
    status: iced::widget::Text<'a>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let mut line = row![status].align_y(alignment::Vertical::Center);
    if search.is_filtered() && !search.running {
        if let Some(total) = filters.total_amount() {
            let sum = fill_template(
                lang.text(Msg::DocumentSearchSum),
                &[("{amount}", &format::amount_shown(&total, lang))],
            );
            line = line.push(
                text(format!(" · {sum}"))
                    .size(font_size::COLUMN_HEADER)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None),
            );
        }
    }
    line = line.push(iced::widget::Space::new().width(Length::Fill));
    let link = match filters.report() {
        Some(_) => Some((Msg::SearchUpdateReport, SearchMessage::UpdateReport)),
        None => filters
            .can_save_as_report()
            .then_some((Msg::DocumentSearchSaveAsReport, SearchMessage::SaveAsReport)),
    };
    if let Some((label, message)) = link {
        line = line.push(hermes_kit::link(lang.text(label), Some(message), palette));
    }
    container(line)
        .height(hermes_kit::CONTROL_HEIGHT)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn error_text(error: &SearchError, lang: Language) -> String {
    match error {
        SearchError::Glob { pattern, reason } => fill_template(
            lang.text(Msg::SearchErrorPattern),
            &[("{pattern}", pattern), ("{reason}", reason)],
        ),
        SearchError::Regex(reason) => {
            fill_template(lang.text(Msg::SearchErrorRegex), &[("{reason}", reason)])
        }
        SearchError::Empty => String::new(),
    }
}

/// The line under the fields and the color it is drawn in.
fn status_line(search: &SearchView, lang: Language, palette: &Palette) -> (String, iced::Color) {
    if let Some(error) = search.error.as_ref() {
        return (error_text(error, lang), palette.error);
    }
    if let Some(problem) = search
        .filters
        .as_ref()
        .and_then(SearchFilters::problem)
        .or_else(|| search.mail.problem())
    {
        let shown = if problem == ncrs_core::INDEX_NOT_OPEN {
            lang.text(Msg::IndexNotOpen).to_owned()
        } else {
            problem.to_owned()
        };
        return (shown, palette.error);
    }
    if search.is_filtered() && search.running {
        return (String::new(), palette.dim_text);
    }
    if search.running {
        let scanned = search.scanned.to_string();
        let text = fill_template(lang.text(Msg::SearchRunning), &[("{scanned}", &scanned)]);
        return (text, palette.dim_text);
    }
    let mails = mails_summary(search, lang);
    let Some(totals) = search.totals else {
        let line = mails.unwrap_or_default();
        return (with_unfinished(line, search, lang), palette.dim_text);
    };
    let mut line = if search.is_name_search() {
        fill_template(
            lang.text(Msg::SearchSummaryNames),
            &[
                ("{files}", &format::files_counted(totals.files, lang)),
                ("{folders}", &format::folders_counted(totals.folders, lang)),
            ],
        )
    } else {
        fill_template(
            lang.text(Msg::SearchSummaryNameAndContent),
            &[("{files}", &format::files_counted(totals.files, lang))],
        )
    };
    if totals.skipped > 0 {
        let count = totals.skipped.to_string();
        line.push_str(&fill_template(
            lang.text(Msg::SearchSkipped),
            &[("{count}", &count)],
        ));
    }
    if totals.truncated {
        line.push_str(lang.text(Msg::SearchTruncated));
    }
    if search.not_shown > 0 {
        line.push_str(&fill_template(
            lang.text(Msg::SearchIndexCut),
            &[("{count}", &search.not_shown.to_string())],
        ));
    }
    if let Some(listed) = mails {
        line.push_str(" · ");
        line.push_str(&listed);
    }
    (with_unfinished(line, search, lang), palette.dim_text)
}

/// `line` with "<Konto> noch nicht fertig gelesen" behind it while mail is
/// searched and an account is still in its first sync.
fn with_unfinished(line: String, search: &SearchView, lang: Language) -> String {
    if !search.origin.includes_mails() || search.mail_unfinished.is_empty() {
        return line;
    }
    let hint = fill_template(
        lang.text(Msg::SearchMailUnfinished),
        &[("{accounts}", &search.mail_unfinished.join(", "))],
    );
    if line.is_empty() {
        hint
    } else {
        format!("{line} \u{b7} {hint}")
    }
}

/// Whether the empty list is a finished search that looked at mails, so it
/// tells how far the mails reach and points to the accounts.
fn shows_mail_scope(search: &SearchView) -> bool {
    let nothing_asked = search.names.trim().is_empty() && search.content_text().is_empty();
    let files_done = !search.origin.includes_files() || search.totals.is_some();
    !search.folder_missing
        && !nothing_asked
        && !search.running
        && !search.mail.is_busy()
        && search.origin.includes_mails()
        && files_done
}

/// What the empty result area says: how to start, or that nothing matched.
fn empty_text(search: &SearchView, lang: Language) -> String {
    if search.folder_missing {
        return lang.text(Msg::SearchFolderMissing).to_owned();
    }
    let nothing_asked = search.names.trim().is_empty() && search.content_text().is_empty();
    let files_pending = search.totals.is_none() && search.origin.includes_files();
    if nothing_asked || search.running || files_pending || search.mail.is_busy() {
        let hint = if nothing_asked && search.in_files {
            lang.text(Msg::SearchHintInFiles)
        } else if nothing_asked {
            lang.text(Msg::SearchHint)
        } else {
            ""
        };
        hint.to_owned()
    } else if !search.origin.includes_files() {
        lang.text(Msg::SearchNoMails).to_owned()
    } else {
        fill_template(
            lang.text(Msg::SearchNoResultsInFolder),
            &[("{path}", &search.root.display().to_string())],
        )
    }
}

/// One hit as a row of the panel's file list: name, folder below the search
/// root, size and date, and under them what the hit matched.
fn result_row<'a>(
    search: &'a SearchView,
    result: &'a FileResult,
    index: usize,
    panel_active: bool,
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
    let from_mail = provenance
        .and_then(|found| found.from_mail.as_ref())
        .or_else(|| {
            let hit = search
                .filters
                .as_ref()
                .filter(|_| search.is_filtered())
                .and_then(|filters| filters.hit_at(&result.path))?;
            hit.from_mail.as_ref()
        });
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
            changed: format::stamp_short_of(result.modified, search.now, lang),
            detail: hit_detail_line(&format::folder_below(&result.path, &search.root), ink),
            chips,
            facts,
            state: provenance
                .filter(|found| found.filed)
                .map(|_| HermesFileState::Filed),
            came_by_mail,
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
    let automatic: Vec<String> = fields
        .automatic_tags(kinds)
        .into_iter()
        .filter(|tag| !own.contains(tag))
        .collect();
    let chips = automatic
        .into_iter()
        .chain(own)
        .map(|tag| lang.kind_label(kinds, &tag).into_owned())
        .collect();
    let facts = [
        fields.date.map(|day| day.format("%Y-%m-%d").to_string()),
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
mod tests {
    use super::*;

    fn result_with(lines: usize) -> FileResult {
        FileResult {
            path: std::path::PathBuf::from("/root/a.txt"),
            is_dir: false,
            lines: (1..=lines as u64)
                .map(|number| LineMatch {
                    number,
                    text: "needle".to_owned(),
                    ranges: std::iter::once(0..6).collect(),
                })
                .collect(),
            size: 0,
            modified: None,
        }
    }

    #[test]
    fn more_matching_lines_are_counted_behind_the_first() {
        for (lang, expected) in [(Language::English, "+3"), (Language::German, "+3")] {
            assert_eq!(
                more_matches_text(&result_with(4), lang).as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn a_file_with_one_matching_line_or_none_has_no_count() {
        assert_eq!(more_matches_text(&result_with(1), Language::English), None);
        assert_eq!(more_matches_text(&result_with(0), Language::English), None);
    }

    #[test]
    fn the_summary_names_the_accounts_that_are_not_read_to_the_end_while_mails_are_searched() {
        let mut search = SearchView::new(std::path::PathBuf::from("/root"));
        search.mail_unfinished = vec!["Privat".to_owned(), "Gmail".to_owned()];
        search.origin = ncrs_index::Origin::All;

        assert_eq!(
            with_unfinished("41 Dateien".to_owned(), &search, Language::German),
            "41 Dateien \u{b7} Privat, Gmail noch nicht fertig gelesen"
        );

        search.origin = ncrs_index::Origin::Files;
        assert_eq!(
            with_unfinished("41 Dateien".to_owned(), &search, Language::German),
            "41 Dateien"
        );
    }
}
