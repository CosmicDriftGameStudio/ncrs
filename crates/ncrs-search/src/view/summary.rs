//! The summary line under the fields: how many hits, what was left out, the sum of the amounts,
//! and the buttons that open the hits as a list; and the button that hands the search to the
//! reports.

use iced::widget::tooltip;
use iced::widget::{container, row};
use iced::{alignment, Element, Length};

use ncrs_core::PanelSide;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::layout;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::font_size;

use crate::engine::SearchError;
use crate::filters::SearchFilters;
use crate::message::SearchMessage;
use crate::view_state::SearchView;

const SEPARATOR: &str = " \u{b7} ";

/// The summary line: the counts, which give way, and at the right the hits as a list in a
/// panel; nothing to open without hits.
pub(in crate::view) fn summary_row<'a>(
    search: &SearchView,
    lang: Language,
    reading_shown: bool,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let (status_text, status_color) = status_line(search, lang, palette, reading_shown);
    let mut counts_text = status_text;
    if search.is_filtered() && !search.running {
        if let Some(total) = search
            .filters
            .as_ref()
            .and_then(SearchFilters::total_amount)
        {
            let sum = fill_template(
                lang.text(Msg::DocumentSearchSum),
                &[("{amount}", &format::amount_shown(&total, lang))],
            );
            counts_text = if counts_text.is_empty() {
                sum
            } else {
                format!("{counts_text}{SEPARATOR}{sum}")
            };
        }
    }
    let counts = ncrs_ui_kit::page_text::ellipsis_line(
        counts_text,
        font_size::COLUMN_HEADER,
        ncrs_ui_kit::APP_FONT,
        status_color,
        ncrs_ui_kit::page_text::CutAt::End,
    );
    let open = |label: Msg, side: PanelSide| {
        hermes_kit::secondary(
            lang.text(label),
            (!search.results.is_empty() && !search.running)
                .then_some(SearchMessage::OpenHitList(side)),
            palette,
        )
    };
    let mut line = row![container(counts).width(Length::Fill)]
        .spacing(hermes_kit::GAP_S)
        .align_y(alignment::Vertical::Center);
    if !super::empty::shows_box(search) {
        line = line
            .push(open(Msg::SearchOpenHitsLeft, PanelSide::Left))
            .push(open(Msg::SearchOpenHitsRight, PanelSide::Right));
    }
    container(line)
        .height(layout::SEARCH_FORM_ROW_HEIGHT)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// The button that hands the search to the reports: over the one the search was opened from, or
/// as a new one, which says where it goes.
pub(in crate::view) fn report_button<'a>(
    filters: &SearchFilters,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, SearchMessage>> {
    if filters.report().is_some() {
        return Some(kit::button(
            lang.text(Msg::SearchUpdateReport),
            Some(SearchMessage::UpdateReport),
            Tone::Secondary,
            palette,
        ));
    }
    filters.can_save_as_report().then(|| {
        kit::tooltip(
            kit::button(
                lang.text(Msg::DocumentSearchSaveAsReport),
                Some(SearchMessage::SaveAsReport),
                Tone::Secondary,
                palette,
            ),
            lang.text(Msg::DocumentSearchSaveAsReportTip),
            tooltip::Position::Bottom,
            palette,
        )
    })
}

/// The pattern error of the names or the exclude field. The reason of a regular expression has
/// its box.
fn error_text(error: &SearchError, lang: Language) -> String {
    match error {
        SearchError::Glob { pattern, reason } => fill_template(
            lang.text(Msg::SearchErrorPattern),
            &[("{pattern}", pattern), ("{reason}", reason)],
        ),
        SearchError::Regex(_) | SearchError::Empty => String::new(),
    }
}

fn hits_text(count: usize, lang: Language) -> String {
    let msg = if count == 1 {
        Msg::SearchSummaryHitsOne
    } else {
        Msg::SearchSummaryHits
    };
    fill_template(lang.text(msg), &[("{count}", &count.to_string())])
}

/// The text of the summary line and the color it is drawn in.
fn status_line(
    search: &SearchView,
    lang: Language,
    palette: &Palette,
    reading_shown: bool,
) -> (String, iced::Color) {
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
    let mut line = if search.row_count() > 0 {
        hits_text(search.row_count(), lang)
    } else {
        String::new()
    };
    if let Some(totals) = search.totals {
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
    }
    if search.not_shown > 0 {
        line.push_str(&fill_template(
            lang.text(Msg::SearchIndexCut),
            &[("{count}", &search.not_shown.to_string())],
        ));
    }
    let marked = search.tagged_count();
    if marked > 0 {
        line.push_str(&fill_template(
            lang.text(Msg::SearchSummaryMarked),
            &[("{count}", &marked.to_string())],
        ));
    }
    if reading_shown {
        return (line, palette.dim_text);
    }
    (with_unfinished(line, search, lang), palette.dim_text)
}

/// `line` with "<Konto> noch nicht fertig gelesen" behind it while mail is
/// searched and an account is still in its first sync.
pub(in crate::view) fn with_unfinished(
    line: String,
    search: &SearchView,
    lang: Language,
) -> String {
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
        format!("{line}{SEPARATOR}{hint}")
    }
}
