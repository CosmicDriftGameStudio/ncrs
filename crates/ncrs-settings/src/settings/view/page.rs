use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column};
use iced::{alignment, Element, Length, Padding};

use super::look_page::first_hit_row;
use super::*;
use crate::focus::{Focus, Shown};
use crate::message::SettingsMessage;
use crate::panes::{nav_pane, Split};
use crate::settings::*;
use ncrs_config::config::ConfigError;
use ncrs_config::SettingsFeature;
use ncrs_i18n::fill_template;
use ncrs_i18n::Msg;
use ncrs_ui_kit::key_intercept::key_intercept_pressed;
use ncrs_ui_kit::kit;
use ncrs_ui_kit::nav_list::{nav_list, NavGroup, NavItem};
use ncrs_ui_kit::setting_rows::{keyed_rows, RowKey};
use ncrs_ui_kit::theme::{self, font_size, spacing};

/// The rows of `feature` the search found, shown after its name; none when the name itself matches.
fn hit_count(feature: SettingsFeature, view: &SettingsView<'_>) -> Option<String> {
    let query = view.state.query.trim().to_lowercase();
    if query.is_empty() || feature_name_matches(feature, &query, view.lang) {
        return None;
    }
    if feature == SettingsFeature::Look {
        let hits = look_page::look_hits(view, &query);
        return (hits > 0).then(|| hits.to_string());
    }
    let hits = groups_of(feature, view)
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|setting| !setting.label.is_empty() && row_matches(setting, &query))
        .count();
    (hits > 0).then(|| hits.to_string())
}

pub fn nav<'a>(
    listed: &[SettingsFeature],
    shown: Option<SettingsFeature>,
    view: &SettingsView<'a>,
) -> Element<'a, Message> {
    let palette = view.palette;
    let lang = view.lang;
    let nav_width = view
        .state
        .split
        .size_of(Split::Nav, nav_pane(view.window_width, view.nav_width));
    let search = key_intercept_pressed(
        kit::text_field(
            lang.text(Msg::SettingsSearchPlaceholder),
            &view.state.query,
            SEARCH_FIELD_ID,
            Some(SettingsMessage::SearchChanged),
            SettingsMessage::SearchDone,
            palette,
        ),
        |_, _, _| None,
        || SettingsMessage::SetFocus(Focus::SEARCH),
    );
    let mut groups: Vec<NavGroup<SettingsMessage>> = Vec::new();
    let mut last_group = None;
    for &feature in listed {
        let group = feature.group();
        let item = NavItem {
            label: lang.text(feature_label(feature)).to_owned(),
            suffix: hit_count(feature, view),
            chosen: shown == Some(feature),
            dimmed: view.state.focus.area != crate::focus::Area::Pages,
            on_press: SettingsMessage::Select(feature),
        };
        match groups.last_mut() {
            Some(last) if last_group == Some(group) => last.items.push(item),
            _ => {
                groups.push(NavGroup {
                    head: lang.text(group_label(group)).to_owned(),
                    items: vec![item],
                });
                last_group = Some(group);
            }
        }
    }
    let entries = nav_list(groups, palette);
    let from_config_file = shown.and_then(feature_config_place).is_some();
    let mut nav = column![
        container(search).padding(Padding {
            bottom: spacing::M,
            ..Padding::ZERO
        }),
        entries,
    ]
    .height(Length::Fill);
    if from_config_file {
        nav = nav.push(
            container(
                text(lang.text(Msg::SettingsNavFooter))
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::Word),
            )
            .padding(spacing::M),
        );
    }
    container(nav)
        .padding([NAV_PADDING_Y, spacing::M])
        .width(nav_width)
        .height(Length::Fill)
        .style(theme::statusbar(palette))
        .into()
}

pub fn heading<'a>(feature: SettingsFeature, view: &SettingsView<'a>) -> Element<'a, Message> {
    let palette = view.palette;
    let lang = view.lang;
    let mut title = row![text(lang.text(feature_label(feature)).to_owned())
        .size(font_size::FIGURE)
        .font(ncrs_ui_kit::APP_FONT_BOLD)]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    title = title.push(container("").width(Length::Fill));
    let heading: Element<'a, Message> = match feature_config_place(feature) {
        Some(place) => kit::tooltip(
            title,
            place,
            iced::widget::tooltip::Position::Bottom,
            palette,
        ),
        None => title.into(),
    };
    let mut head = column![heading].spacing(spacing::XS);
    if let Some(intro) = feature_intro(feature) {
        let mut sentence = lang.text(intro).to_owned();
        if feature == SettingsFeature::Ai {
            sentence.push(' ');
            sentence.push_str(lang.text(Msg::SettingsFeatureAiIntroHermes));
        }
        head = head.push(kit::dim(sentence, palette));
    }
    head.into()
}

pub fn page<'a>(shown: Option<SettingsFeature>, view: &SettingsView<'a>) -> Element<'a, Message> {
    let palette = view.palette;
    let lang = view.lang;
    let Some(feature) = shown else {
        let typed = view.state.query.trim();
        return kit::dim(
            fill_template(lang.text(Msg::SettingsNoMatch), &[("{filter}", typed)]),
            palette,
        );
    };
    if feature == SettingsFeature::Usage {
        return usage_sections(view)
            .into_iter()
            .fold(
                Column::new().push(heading(feature, view)),
                |column, section| column.push(section),
            )
            .spacing(spacing::XS)
            .into();
    }
    let query = view.state.query.trim().to_lowercase();
    let whole_feature = query.is_empty() || feature_name_matches(feature, &query, lang);
    let mut body = Column::new();
    if feature != SettingsFeature::Look {
        body = body.push(heading(feature, view));
    }
    if feature == SettingsFeature::Space {
        body = body.push(iced::widget::Space::new().height(spacing::SECTION_LEAD));
    }
    if let Err(broken) = &view.state.file {
        body = body.push(
            container(
                Column::new()
                    .push(kit::warning_box_with_next(
                        config_broken_text(broken, view),
                        config_broken_next_text(broken, lang),
                        palette,
                    ))
                    .push(
                        row![
                            kit::key_button(
                                lang.text(Msg::SettingsConfigOpen),
                                kit::ENTER_KEY,
                                Some(SettingsMessage::OpenConfigFile),
                                kit::Tone::Primary,
                                palette,
                            ),
                            kit::button(
                                lang.text(Msg::SettingsConfigReload),
                                Some(SettingsMessage::ReloadConfig),
                                kit::Tone::Secondary,
                                palette,
                            ),
                            kit::dim(config_open_hint(broken, lang), palette),
                        ]
                        .spacing(spacing::M)
                        .align_y(alignment::Vertical::Center),
                    )
                    .push(kit::dim(config_technical_text(broken, view), palette))
                    .spacing(spacing::XS),
            )
            .padding(Padding {
                top: spacing::M,
                ..Padding::ZERO
            }),
        );
    }
    let focus = view.state.focus;
    let sections = ncrs_ui_kit::setting_rows::sections_with_focus(
        groups_of(feature, view),
        |setting| whole_feature || row_matches(setting, &query),
        view.state.marked_row.as_deref(),
        focus.row_focus(),
        |row, inner| Some(SettingsMessage::FocusThen(row, inner.map(Box::new))),
        palette,
    );
    sections
        .into_iter()
        .fold(body, |column, section| column.push(section))
        .spacing(spacing::XS)
        .into()
}

/// The pages in the list, the one shown and its rows that have a key: what the
/// keyboard moves through, from the same groups and filter the page draws.
pub fn focus_facts(view: &SettingsView<'_>) -> (Shown, Vec<RowKey<Message>>) {
    let current = shown_feature(view);
    let shown = Shown {
        listed: listed_features(view),
        current,
        searched: !view.state.query.is_empty(),
        first_hit: (current == Some(SettingsFeature::Look))
            .then(|| first_hit_row(view))
            .flatten(),
    };
    let rows = match current {
        None => Vec::new(),
        // The page draws its own sections; the arrow keys choose the day of the chart.
        Some(SettingsFeature::Usage) => vec![RowKey::Choice {
            previous: SettingsMessage::UsageSelectDay(-1),
            next: SettingsMessage::UsageSelectDay(1),
        }],
        Some(feature) => {
            let query = view.state.query.trim().to_lowercase();
            let whole_feature =
                query.is_empty() || feature_name_matches(feature, &query, view.lang);
            keyed_rows(groups_of(feature, view), |setting| {
                whole_feature || row_matches(setting, &query)
            })
        }
    };
    (shown, rows)
}

pub fn config_broken_text(broken: &ConfigError, view: &SettingsView<'_>) -> String {
    match broken.line() {
        Some(line) => fill_template(
            view.lang.text(Msg::SettingsConfigBrokenAtLine),
            &[("{line}", &line.to_string())],
        ),
        None => view.lang.text(Msg::SettingsConfigBroken).to_owned(),
    }
}

fn config_broken_next_text(broken: &ConfigError, lang: Language) -> String {
    match broken.line() {
        Some(line) => fill_template(
            lang.text(Msg::SettingsConfigBrokenNextAtLine),
            &[("{line}", &line.to_string())],
        ),
        None => lang.text(Msg::SettingsConfigBrokenNext).to_owned(),
    }
}

/// The message of the reader, word for word, under the box.
fn config_technical_text(broken: &ConfigError, view: &SettingsView<'_>) -> String {
    let path = shown_path(broken.path(), view.home);
    match broken.line() {
        Some(line) => fill_template(
            view.lang.text(Msg::SettingsConfigTechnicalAtLine),
            &[
                ("{path}", &path),
                ("{line}", &line.to_string()),
                ("{reason}", broken.reason()),
            ],
        ),
        None => fill_template(
            view.lang.text(Msg::SettingsConfigTechnical),
            &[("{path}", &path), ("{reason}", broken.reason())],
        ),
    }
}

fn config_open_hint(broken: &ConfigError, lang: Language) -> String {
    match broken.line() {
        Some(line) => fill_template(
            lang.text(Msg::SettingsConfigOpenHintAtLine),
            &[("{line}", &line.to_string())],
        ),
        None => lang.text(Msg::SettingsConfigOpenHint).to_owned(),
    }
}
