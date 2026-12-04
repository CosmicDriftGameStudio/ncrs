//! The fields above the hits: names, folder, the text in files, then either exclude (no index) or
//! origin, filters, the bar of the filters used rarely and what it folds, and the summary line.

use std::path::Path;
use std::rc::Rc;

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, text_input, tooltip, Row, Space};
use iced::{alignment, Element, Length};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::folded_row::{fold_bar, FoldBar};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit;
use ncrs_ui_kit::key_intercept::key_intercept;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::layout;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{self, font_size, spacing};

use super::filters::{filter_row, more_filter_controls, FilterControl};
use super::mail::{mails_to_filter, origin_row};
use super::summary::{report_button, summary_row};
use super::{folder_shown, EXCLUDE_ID, FIELD_ROW_HEIGHT, FOLDER_ID, NAMES_ID, QUERY_ID};
use crate::ctx::{MailReading, TogglePress, ToggleShortcuts, ViewCtx};
use crate::message::SearchMessage;
use crate::view_state::SearchView;

const TOGGLE_WIDTH: f32 = 28.0;

/// The advance of a glyph of the UI font in ems: the narrow letters of a label
/// are not narrower than this in it, which the estimate of the width assumes.
const UI_FONT_ADVANCE_EM: f32 = 0.62;

/// The info mark behind the label of the filters.
const INFO_MARK: &str = "\u{24d8}";

/// Width of the progress bar of the first read.
const READING_BAR_WIDTH: f32 = 120.0;

/// Width of the filters in the opened part.
const MORE_FILTER_WIDTH: f32 = 160.0;

/// The width the longest label of the fields needs in `lang`, and a gap.
fn label_column_width(lang: Language, filtered: bool) -> f32 {
    let filter_labels = filtered.then_some([Msg::SearchOriginLabel, Msg::SearchFiltersLabel]);
    let widest = [
        Msg::SearchExcludeLabel,
        Msg::SearchFolderLabel,
        Msg::SearchNamesLabel,
        Msg::SearchContentLabel,
    ]
    .into_iter()
    .chain(filter_labels.into_iter().flatten())
    .map(|label| {
        let text = lang.text(label);
        let advance = text.chars().count() as f32 * UI_FONT_ADVANCE_EM * font_size::COLUMN_HEADER;
        format::estimated_width(text, font_size::COLUMN_HEADER).max(advance)
    })
    .fold(0.0, f32::max);
    widest + hermes_kit::GAP_S + INFO_WIDTH
}

/// What the info mark behind "Filter:" adds to the label column.
const INFO_WIDTH: f32 = 14.0;

struct Form<'a, 'c> {
    search: &'a SearchView,
    lang: Language,
    palette: &'c Palette,
    toggle_for_press: &'c TogglePress<'a>,
    shortcuts: &'c ToggleShortcuts,
    label_width: f32,
}

impl<'a> Form<'a, '_> {
    /// A text field. Wrapped so the toggle keys act in the field: it would type their
    /// character (Option+C is a "ç" on a Mac) before any key routing sees them.
    fn field(
        &self,
        placeholder: &'a str,
        value: &str,
        id: &'static str,
        changed: fn(String) -> SearchMessage,
        submit: SearchMessage,
    ) -> Element<'a, SearchMessage> {
        let press = Rc::clone(self.toggle_for_press);
        key_intercept(
            text_input(placeholder, value)
                .id(id)
                .on_input(changed)
                .on_submit(submit)
                .size(font_size::ROW)
                .padding([spacing::XS, spacing::M])
                .style(theme::search_input(self.palette))
                .width(Length::Fill),
            move |key, physical_key, modifiers| press(key.clone(), physical_key, modifiers),
        )
    }

    fn label(&self, label: Msg) -> Element<'a, SearchMessage> {
        text(self.lang.text(label))
            .size(font_size::COLUMN_HEADER)
            .color(self.palette.dim_text)
            .wrapping(Wrapping::None)
            .width(self.label_width)
            .into()
    }

    fn labelled(
        &self,
        label: Msg,
        input: Element<'a, SearchMessage>,
    ) -> Element<'a, SearchMessage> {
        row![self.label(label), input]
            .align_y(alignment::Vertical::Center)
            .into()
    }

    /// Under the label column, in line with the fields.
    fn indented(&self, content: Element<'a, SearchMessage>) -> Element<'a, SearchMessage> {
        row![
            Space::new().width(self.label_width),
            container(content).width(Length::Fill)
        ]
        .align_y(alignment::Vertical::Center)
        .into()
    }

    fn fixed_row(&self, content: Element<'a, SearchMessage>) -> Element<'a, SearchMessage> {
        container(content).height(FIELD_ROW_HEIGHT).into()
    }

    /// One of the switches of the text in files; off while the index answers.
    fn toggle(
        &self,
        label: &'static str,
        tip: Msg,
        shortcut: &Option<String>,
        on: bool,
        message: SearchMessage,
    ) -> Element<'a, SearchMessage> {
        let disabled = self.search.is_filtered();
        let tip_text = match shortcut {
            Some(keys) => format!("{} ({keys})", self.lang.text(tip)),
            None => self.lang.text(tip).to_owned(),
        };
        kit::tooltip(
            button(
                text(label)
                    .size(font_size::COLUMN_HEADER)
                    .font(ncrs_ui_kit::APP_FONT)
                    .align_x(alignment::Horizontal::Center)
                    .width(Length::Fill),
            )
            .width(TOGGLE_WIDTH)
            .padding(spacing::XS)
            .style(theme::search_toggle(self.palette, on, disabled))
            .on_press_maybe((!disabled).then_some(message)),
            tip_text,
            tooltip::Position::Bottom,
            self.palette,
        )
    }

    fn names_row(&self) -> Element<'a, SearchMessage> {
        self.fixed_row(self.labelled(
            Msg::SearchNamesLabel,
            self.field(
                self.lang.text(Msg::SearchNamesPlaceholder),
                &self.search.names,
                NAMES_ID,
                SearchMessage::NamesChanged,
                SearchMessage::Activate,
            ),
        ))
    }

    fn folder_row(&self, home: &Path, side_is_remote: bool) -> Element<'a, SearchMessage> {
        let search = self.search;
        let folder: Element<'a, SearchMessage> = if side_is_remote {
            text(&search.folder_text)
                .size(font_size::ROW)
                .color(self.palette.dim_text)
                .wrapping(Wrapping::None)
                .width(Length::Fill)
                .into()
        } else {
            row![
                self.field(
                    "",
                    &folder_shown(search, home),
                    FOLDER_ID,
                    SearchMessage::FolderChanged,
                    SearchMessage::FolderChanged(search.folder_text.clone()),
                ),
                kit::button(
                    self.lang.text(Msg::SearchChooseFolder),
                    Some(SearchMessage::ChooseFolder),
                    Tone::Secondary,
                    self.palette,
                ),
            ]
            .spacing(hermes_kit::GAP_S)
            .align_y(alignment::Vertical::Center)
            .into()
        };
        self.fixed_row(self.labelled(Msg::SearchFolderLabel, folder))
    }

    fn in_files_row(&self) -> Element<'a, SearchMessage> {
        self.fixed_row(kit::labelled_checkbox(
            if self.search.in_files {
                Check::On
            } else {
                Check::Off
            },
            Some(SearchMessage::ToggleInFiles),
            Some(self.lang.text(Msg::SearchInFilesLabel)),
            self.palette,
        ))
    }

    fn query_row(&self) -> Element<'a, SearchMessage> {
        let search = self.search;
        let shortcuts = self.shortcuts;
        self.fixed_row(
            row![
                self.labelled(
                    Msg::SearchContentLabel,
                    self.field(
                        self.lang.text(Msg::SearchQueryPlaceholder),
                        &search.query,
                        QUERY_ID,
                        SearchMessage::QueryChanged,
                        SearchMessage::Activate,
                    ),
                ),
                self.toggle(
                    "Aa",
                    Msg::SearchTooltipCase,
                    &shortcuts.case,
                    search.case_sensitive,
                    SearchMessage::ToggleCase
                ),
                self.toggle(
                    "ab",
                    Msg::SearchTooltipWord,
                    &shortcuts.whole_word,
                    search.whole_word,
                    SearchMessage::ToggleWholeWord
                ),
                self.toggle(
                    ".*",
                    Msg::SearchTooltipRegex,
                    &shortcuts.regex,
                    search.regex,
                    SearchMessage::ToggleRegex
                ),
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center)
            .into(),
        )
    }

    fn exclude_row(&self) -> Element<'a, SearchMessage> {
        self.fixed_row(self.labelled(
            Msg::SearchExcludeLabel,
            self.field(
                self.lang.text(Msg::SearchExcludePlaceholder),
                &self.search.exclude,
                EXCLUDE_ID,
                SearchMessage::ExcludeChanged,
                SearchMessage::Activate,
            ),
        ))
    }

    /// The choice of origin, and while an account reads its first mails, how far it is.
    fn origin_with_reading(&self, reading: Option<&MailReading>) -> Element<'a, SearchMessage> {
        let origin = origin_row(self.search, self.lang, self.palette);
        let Some(running) = reading.filter(|_| self.search.origin.includes_mails()) else {
            return origin;
        };
        let text_line = fill_template(
            self.lang.text(Msg::SearchMailReading),
            &[
                ("{account}", &running.account),
                ("{done}", &format::grouped(running.done as u64, self.lang)),
                ("{of}", &format::grouped(running.of as u64, self.lang)),
            ],
        );
        let fraction = running.done as f32 / running.of.max(1) as f32;
        row![
            origin,
            text(text_line)
                .size(font_size::COLUMN_HEADER)
                .color(self.palette.dim_text)
                .wrapping(Wrapping::None),
            container(kit::progress_bar(fraction, self.palette)).width(READING_BAR_WIDTH),
        ]
        .spacing(hermes_kit::GAP_S)
        .align_y(alignment::Vertical::Center)
        .into()
    }

    /// "Filter:" with an info mark that tells what the filters know.
    fn filters_label(&self) -> Element<'a, SearchMessage> {
        let label = row![
            text(self.lang.text(Msg::SearchFiltersLabel))
                .size(font_size::COLUMN_HEADER)
                .color(self.palette.dim_text)
                .wrapping(Wrapping::None),
            text(INFO_MARK)
                .size(font_size::COLUMN_HEADER)
                .color(self.palette.dim_text),
        ]
        .spacing(spacing::XS);
        container(kit::tooltip(
            label,
            self.lang.text(Msg::SearchFiltersInfo),
            tooltip::Position::Bottom,
            self.palette,
        ))
        .width(self.label_width)
        .into()
    }

    /// Recipient, then account and mailbox while mails are listed, as filters of their own.
    fn more_filters(
        &self,
        filters: &'a crate::filters::SearchFilters,
    ) -> Vec<Element<'a, SearchMessage>> {
        let controls = more_filter_controls(filters, mails_to_filter(self.search), self.lang);
        controls
            .into_iter()
            .map(|control| self.fixed_filter(control))
            .collect()
    }

    fn fixed_filter(&self, control: FilterControl) -> Element<'a, SearchMessage> {
        hermes_kit::filter(
            self.lang.text(control.label),
            control.chosen.as_deref(),
            &control.items,
            Length::Fixed(MORE_FILTER_WIDTH),
            control.clear,
            self.palette,
        )
    }

    /// What is on the rows of the opened part, from the toggles' explanation to the note on the
    /// index. Heights add up to [`layout::search_more_height`].
    fn more_body(&self, filters: &'a crate::filters::SearchFilters) -> Element<'a, SearchMessage> {
        let search = self.search;
        let mut parts: Vec<Element<'a, SearchMessage>> = Vec::new();
        if search.in_files {
            parts.push(self.legend());
        }
        let mut filter_elements = self.more_filters(filters).into_iter();
        if let Some(recipient) = filter_elements.next() {
            parts.push(self.fixed_row(self.indented(recipient)));
        }
        if search.origin.includes_mails() {
            let mut line = Row::new()
                .spacing(hermes_kit::GAP_S)
                .align_y(alignment::Vertical::Center);
            for element in filter_elements {
                line = line.push(element);
            }
            let note = text(self.lang.text(Msg::SearchMailboxMailsOnly))
                .size(font_size::COLUMN_HEADER)
                .color(self.palette.dim_text)
                .wrapping(Wrapping::None);
            parts.push(self.fixed_row(self.indented(line.push(note).into())));
        }
        parts.push(self.exclude_row());
        parts.push(
            container(self.indented(hermes_kit::hint(
                self.lang.text(Msg::SearchFiltersInfo),
                self.palette,
            )))
            .height(layout::SEARCH_INDEX_NOTE_HEIGHT)
            .into(),
        );
        container(column(parts).spacing(spacing::XS))
            .padding([layout::SEARCH_FORM_PADDING, 0.0])
            .width(Length::Fill)
            .into()
    }

    /// The three toggles of the content field in words, with their keys, and the sentence that
    /// explains a regular expression.
    fn legend(&self) -> Element<'a, SearchMessage> {
        let item = |mark: &'static str, tip: Msg, shortcut: &Option<String>| {
            let mut line = row![
                text(mark)
                    .size(font_size::COLUMN_HEADER)
                    .font(ncrs_ui_kit::APP_FONT),
                text(self.lang.text(tip))
                    .size(font_size::COLUMN_HEADER)
                    .color(self.palette.dim_text)
                    .wrapping(Wrapping::None),
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center);
            if let Some(keys) = shortcut {
                line = line.push(kit::key_cap(keys, self.palette));
            }
            line
        };
        let shortcuts = self.shortcuts;
        let toggles = row![
            self.label(Msg::SearchLegendLabel),
            item("Aa", Msg::SearchTooltipCase, &shortcuts.case),
            item("ab", Msg::SearchTooltipWord, &shortcuts.whole_word),
            item(".*", Msg::SearchTooltipRegex, &shortcuts.regex),
        ]
        .spacing(hermes_kit::GAP_S)
        .align_y(alignment::Vertical::Center);
        column![
            self.fixed_row(toggles.into()),
            container(self.indented(hermes_kit::hint(
                self.lang.text(Msg::SearchRegexExplained),
                self.palette,
            )))
            .height(layout::SEARCH_LEGEND_NOTE_HEIGHT),
        ]
        .spacing(spacing::XS)
        .into()
    }

    /// The bar that folds the filters used rarely in and out, with the button of the report at its
    /// right.
    fn more_bar(&self, filters: &'a crate::filters::SearchFilters) -> Element<'a, SearchMessage> {
        let search = self.search;
        let set = search.more_set_count();
        let count_text = fill_template(
            self.lang.text(Msg::SearchMoreFiltersSet),
            &[("{count}", &set.to_string())],
        );
        let chip = (set > 0).then_some(count_text);
        let bar = fold_bar(
            FoldBar {
                open: search.more_is_open(),
                title: self.lang.text(Msg::SearchMoreFilters),
                key: self.shortcuts.more_filters.clone(),
                folded_note: self.lang.text(Msg::SearchMoreFiltersInside),
                chip,
                trailing: report_button(filters, self.lang, self.palette),
                on_press: SearchMessage::ToggleMore,
            },
            self.palette,
        );
        self.fixed_row(self.indented(bar))
    }
}

pub(in crate::view) fn header<'a>(
    search: &'a SearchView,
    ctx: &ViewCtx<'a>,
) -> Element<'a, SearchMessage> {
    let ViewCtx {
        lang,
        palette,
        home,
        side_is_remote,
        shortcuts,
        toggle_for_press,
        mail_reading: reading,
        ..
    } = ctx;
    let form = Form {
        search,
        lang: *lang,
        palette,
        toggle_for_press,
        shortcuts,
        label_width: label_column_width(*lang, search.filters.is_some()),
    };
    let mut fields = column![
        form.names_row(),
        form.folder_row(home, *side_is_remote),
        form.in_files_row(),
    ]
    .spacing(spacing::XS);
    if search.in_files {
        fields = fields.push(form.query_row());
    }
    match search.filters.as_ref() {
        Some(filters) => {
            fields = fields
                .push(form.fixed_row(form.labelled(
                    Msg::SearchOriginLabel,
                    form.origin_with_reading(reading.as_ref()),
                )))
                .push(
                    form.fixed_row(
                        row![
                            form.filters_label(),
                            filter_row(filters, mails_to_filter(search), *lang, palette),
                        ]
                        .align_y(alignment::Vertical::Center)
                        .into(),
                    ),
                )
                .push(form.more_bar(filters));
            if search.more_is_open() {
                fields = fields.push(form.more_body(filters));
            }
        }
        None => fields = fields.push(form.exclude_row()),
    }
    fields = fields.push(summary_row(
        search,
        *lang,
        reading.is_some() && search.origin.includes_mails(),
        palette,
    ));
    container(fields)
        .padding([layout::SEARCH_FORM_PADDING, spacing::CELL_PADDING_X])
        .height(layout::search_header_height(
            search.filters.is_some(),
            search.in_files,
            search.search_more(),
        ))
        .width(Length::Fill)
        .clip(true)
        .into()
}
