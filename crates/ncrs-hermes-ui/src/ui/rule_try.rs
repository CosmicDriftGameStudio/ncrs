//! The dry run of the rule dialog: the files the rule as it stands in the form would sort, in the
//! target it is set to.

use iced::Element;
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_filing::rules_work::{SortTryRow, SortTryState};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit::{self as page_kit, ProbeRow};

use crate::message::Message;
use crate::rule_form::{chip_text, RuleForm, TryStatus};

/// Characters of a path of the try, so that it stays readable in the wide
/// dialog.
const TRY_PATH_CHARS: usize = 56;

/// Files of the try listed at once.
const TRY_VISIBLE_ROWS: usize = 8;

/// The files the rule as it stands in the form would sort, in the target it is
/// set to.
pub(in crate::ui) fn try_rows<'a>(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let chip = filing
        .targets
        .iter()
        .position(|setting| setting.target.id == form.destination)
        .map(|index| format::target_number(index, lang));
    let mut rows: Vec<Element<'a, Message>> = vec![
        page_kit::section(lang.text(Msg::RulesTryHeading), palette),
        page_kit::hint(lang.text(Msg::RulesTryExplain), palette),
    ];
    match &form.live_try.status {
        TryStatus::Idle => {
            rows.push(page_kit::hint(
                lang.text(Msg::RulesTryNeedCondition),
                palette,
            ));
        }
        TryStatus::Waiting | TryStatus::Running => {
            rows.push(page_kit::hint(lang.text(Msg::RulesTryLooking), palette));
        }
        TryStatus::Failed(detail) => rows.push(page_kit::error_line(
            fill_template(
                lang.text(Msg::RulesTryFailed),
                &[("{detail}", &format::ellipsize_end(detail, TRY_PATH_CHARS))],
            ),
            palette,
        )),
        TryStatus::Ready(tried) if tried.rows.is_empty() && tried.no_text == 0 => {
            if form.is_valid() {
                rows.push(page_kit::hint(lang.text(Msg::RulesTryEmpty), palette));
            }
        }
        TryStatus::Ready(tried) => {
            if tried.placed + tried.stays > 0 {
                rows.push(page_kit::hint(
                    fill_template(
                        lang.text(Msg::RulesTrySummary),
                        &[
                            ("{placed}", &tried.placed.to_string()),
                            ("{stays}", &tried.stays.to_string()),
                        ],
                    ),
                    palette,
                ));
            }
            let table_rows: Vec<ProbeRow> = tried
                .rows
                .iter()
                .take(TRY_VISIBLE_ROWS)
                .map(|row| try_row(row, chip.clone(), lang))
                .collect();
            if !table_rows.is_empty() {
                rows.push(page_kit::probe_table(
                    (
                        lang.text(Msg::RulesTryTableFile).to_owned(),
                        lang.text(Msg::RulesTryTableThen).to_owned(),
                    ),
                    table_rows,
                    palette,
                ));
            }
            let hidden = tried
                .rows
                .len()
                .saturating_sub(TRY_VISIBLE_ROWS)
                .saturating_add(tried.more);
            if hidden > 0 {
                rows.push(page_kit::hint(
                    fill_template(
                        lang.text(Msg::RulesTryMore),
                        &[("{count}", &hidden.to_string())],
                    ),
                    palette,
                ));
            }
            if tried.no_text > 0 {
                rows.push(page_kit::hint(
                    fill_template(
                        lang.text(Msg::SortingTryNoText),
                        &[("{count}", &tried.no_text.to_string())],
                    ),
                    palette,
                ));
            }
        }
    }
    rows
}

fn try_row(row: &SortTryRow, chip: Option<String>, lang: Language) -> ProbeRow {
    ProbeRow {
        lead: None,
        left: format::ellipsize_middle(&row.relative.display().to_string(), TRY_PATH_CHARS),
        right: try_state_text(&row.state, lang),
        tag: chip,
    }
}

fn try_state_text(state: &SortTryState, lang: Language) -> String {
    let reason = match state {
        SortTryState::Filed(path) => {
            return format!(
                "→ {}",
                format::ellipsize_middle(&path.display().to_string(), TRY_PATH_CHARS)
            );
        }
        SortTryState::MissingValue(field) => fill_template(
            lang.text(Msg::RulesTryStaysNoDate),
            &[("{block}", &chip_text(field.as_str()))],
        ),
        SortTryState::BadName => lang.text(Msg::SortingTryBadName).to_owned(),
        SortTryState::NameTaken(path) => fill_template(
            lang.text(Msg::SortingTryNameTaken),
            &[("{path}", &path.display().to_string())],
        ),
    };
    fill_template(lang.text(Msg::RulesTryStays), &[("{reason}", &reason)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stay_lines_of_the_try_start_with_the_word_that_says_so() {
        assert_eq!(
            try_state_text(&SortTryState::BadName, Language::German),
            "✕ Bleibt liegen: kein gültiger Dateiname"
        );
    }
}
