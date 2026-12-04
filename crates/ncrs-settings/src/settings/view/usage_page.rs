//! The Usage page: what Hermes used on the own server, from the local log.

use iced::widget::Column;
use iced::{Element, Length};
use ncrs_ui_kit::kit;

use super::*;
use ncrs_ai::{UsageSummary, CHART_MODELS};
use ncrs_i18n::fill_template;
use ncrs_ui_kit::data_table::{data_table, SortMark, TableCell, TableColumn, TableRow};
use ncrs_ui_kit::day_bars::{day_bars, round_axis, BarPart, DayBars, LegendEntry};
use ncrs_ui_kit::format::{iso_day_short_in, weekday_day_short_in, with_decimal_mark};
use ncrs_ui_kit::kit::Figure;
use ncrs_ui_kit::setting_rows::{simple_row, Group};
use ncrs_ui_kit::theme::spacing;

/// The parts the axis of the chart is divided into, about.
const AXIS_LINES: u64 = 3;

/// Tokens as people read them: 980, 9.0k, 12.4k, 3.2M.
fn tokens_text(tokens: u64, lang: Language) -> String {
    match tokens {
        0..=999 => tokens.to_string(),
        1_000..=999_999 => with_decimal_mark(format!("{:.1}k", tokens as f64 / 1_000.0), lang),
        _ => with_decimal_mark(format!("{:.1}M", tokens as f64 / 1_000_000.0), lang),
    }
}

/// Prices come in US dollars from the providers: `$1.66` in English, `1,66 $` in German.
fn money_text(cost: f64, lang: Language) -> String {
    let number = if cost > 0.0 && cost < 0.01 {
        format!("{cost:.4}")
    } else {
        format!("{cost:.2}")
    };
    match lang {
        Language::German | Language::GermanFuturama => {
            format!("{} $", with_decimal_mark(number, lang))
        }
        Language::English | Language::EnglishFuturama => format!("${number}"),
    }
}

fn percent_text(rate: Option<f64>) -> String {
    format!("{:.0}", rate.unwrap_or(0.0) * 100.0)
}

fn money_figure(cost: Option<f64>, view: &SettingsView<'_>) -> Figure {
    match cost {
        Some(amount) => Figure::Value(money_text(amount, view.lang)),
        None => Figure::Note(view.lang.text(Msg::SettingsUsageNotReported).to_owned()),
    }
}

fn overview<'a>(summary: &UsageSummary, view: &SettingsView<'a>) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let totals = &summary.totals;
    let labels: Vec<String> = USAGE_PERIODS
        .iter()
        .map(|days| {
            fill_template(
                lang.text(Msg::SettingsUsagePeriodDays),
                &[("{days}", &days.to_string())],
            )
        })
        .collect();
    let options: Vec<(&str, Message)> = labels
        .iter()
        .zip(USAGE_PERIODS)
        .map(|(label, days)| (label.as_str(), SettingsMessage::UsagePeriod(days)))
        .collect();
    let chosen = USAGE_PERIODS
        .iter()
        .position(|&days| days == view.state.usage_days)
        .unwrap_or_default();
    let priced = totals.priced_requests > 0;
    let priced_note = fill_template(
        lang.text(Msg::SettingsUsagePricedLine),
        &[
            ("{priced}", &totals.priced_requests.to_string()),
            ("{total}", &totals.requests.to_string()),
        ],
    );
    let figures = [
        (
            lang.text(Msg::SettingsUsageSpend),
            money_figure(priced.then_some(totals.cost), view),
            Some(priced_note),
        ),
        (
            lang.text(Msg::SettingsUsageRequests),
            Figure::Value(totals.requests.to_string()),
            None,
        ),
        (
            lang.text(Msg::SettingsUsageTokens),
            Figure::Value(tokens_text(totals.tokens(), lang)),
            None,
        ),
        (
            lang.text(Msg::SettingsUsageCacheRate),
            Figure::Value(format!("{} %", percent_text(totals.cache_hit_rate()))),
            Some(lang.text(Msg::SettingsUsageCacheNote).to_owned()),
        ),
        (
            lang.text(Msg::SettingsUsageCostPerMillion),
            money_figure(totals.cost_per_million_tokens(), view),
            Some(lang.text(Msg::SettingsUsagePerMillionHint).to_owned()),
        ),
    ];
    let period_row = simple_row(
        Msg::SettingsUsagePeriod,
        None,
        kit::segmented(&options, chosen, true, palette),
        lang,
    );
    let period = ncrs_ui_kit::setting_rows::sections(
        vec![Group {
            intro: None,
            title: String::new(),
            rows: vec![period_row],
        }],
        |_| true,
        None,
        palette,
    );
    Column::with_children(period)
        .push(kit::figure_row_noted(&figures, palette))
        .spacing(spacing::M)
        .into()
}

fn short_day(date: impl ToString, lang: Language) -> String {
    iso_day_short_in(&date.to_string(), lang)
}

/// The series of the model at `index` of a day's tokens: its own color, or the
/// hollow one for everything the chart does not name.
fn series_at(index: usize, summary: &UsageSummary) -> usize {
    if index < summary.chart_models.len() {
        index
    } else {
        CHART_MODELS
    }
}

/// The model that made most of the day, with its tokens.
fn leading_model<'s>(summary: &'s UsageSummary, tokens: &[u64]) -> Option<(&'s str, u64)> {
    summary
        .chart_models
        .iter()
        .zip(tokens)
        .map(|(name, &count)| (name.as_str(), count))
        .max_by_key(|(_, count)| *count)
        .filter(|(_, count)| *count > 0)
}

/// What one day holds, model by model, for the line beside the legend.
fn day_values(summary: &UsageSummary, day: &ncrs_ai::DayUsage, lang: Language) -> String {
    let total: u64 = day.tokens.iter().sum();
    let mut parts = vec![
        weekday_day_short_in(&day.date.to_string(), lang),
        tokens_text(total, lang),
    ];
    let named = summary
        .chart_models
        .iter()
        .zip(&day.tokens)
        .map(|(name, &count)| (name.as_str(), count));
    let other: u64 = day.tokens.iter().skip(summary.chart_models.len()).sum();
    let other_name = lang.text(Msg::SettingsUsageOther);
    parts.extend(
        named
            .chain(std::iter::once((other_name, other)))
            .filter(|(_, count)| *count > 0)
            .map(|(name, count)| format!("{name} {}", tokens_text(count, lang))),
    );
    parts.join(" \u{b7} ")
}

fn per_day<'a>(summary: &UsageSummary, view: &SettingsView<'a>) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let bars: Vec<Vec<BarPart>> = summary
        .days
        .iter()
        .map(|day| {
            day.tokens
                .iter()
                .enumerate()
                .map(|(index, &portion)| BarPart {
                    portion,
                    series: series_at(index, summary),
                })
                .collect()
        })
        .collect();
    let other_used = summary.days.iter().any(|day| {
        day.tokens
            .iter()
            .skip(summary.chart_models.len())
            .any(|&t| t > 0)
    });
    let mut legend: Vec<LegendEntry<'_>> = summary
        .chart_models
        .iter()
        .enumerate()
        .map(|(series, name)| LegendEntry { name, series })
        .collect();
    if other_used {
        legend.push(LegendEntry {
            name: lang.text(Msg::SettingsUsageOther),
            series: CHART_MODELS,
        });
    }
    let totals_of = |day: &ncrs_ai::DayUsage| day.tokens.iter().sum::<u64>();
    let busiest = summary
        .days
        .iter()
        .enumerate()
        .max_by_key(|(_, day)| totals_of(day))
        .filter(|(_, day)| totals_of(day) > 0);
    let peak_text = busiest.and_then(|(_, peak)| {
        let (model, model_tokens) = leading_model(summary, &peak.tokens)?;
        Some(fill_template(
            lang.text(Msg::SettingsUsagePeak),
            &[
                ("{tokens}", &tokens_text(totals_of(peak), lang)),
                ("{day}", &short_day(peak.date, lang)),
                ("{model}", model),
                ("{model_tokens}", &tokens_text(model_tokens, lang)),
            ],
        ))
    });
    let peak = busiest
        .zip(peak_text.as_deref())
        .map(|((index, _), label)| (index, label));
    let tallest = summary.days.iter().map(totals_of).max().unwrap_or(0);
    let (step, top) = round_axis(tallest, AXIS_LINES);
    let axis: Vec<String> = (0..=top.div_euclid(step))
        .rev()
        .map(|line| match line * step {
            0 => "0".to_owned(),
            value => tokens_text(value, lang),
        })
        .collect();
    let day_labels: Vec<String> = summary
        .days
        .iter()
        .map(|day| short_day(day.date, lang))
        .collect();
    let selection_text = view
        .state
        .usage_day
        .and_then(|index| summary.days.get(index))
        .map(|day| day_values(summary, day, lang));
    let selection = selection_text
        .as_deref()
        .map(|values| (lang.text(Msg::SettingsUsageSelected), values));
    let key_hint = selection
        .map(|_| kit::key_hint_line(&[("←→", lang.text(Msg::SettingsUsageKeyDay))], palette));
    let chart = day_bars(
        DayBars {
            bars: &bars,
            legend: &legend,
            day_labels: &day_labels,
            axis: &axis,
            peak,
            selected: view.state.usage_day,
            selection,
            top,
        },
        key_hint,
        palette,
    );
    let table = kit::disclosure(
        &fill_template(
            lang.text(Msg::SettingsUsageDayTable),
            &[("{count}", &summary.days.len().to_string())],
        ),
        view.state.usage_day_table_open,
        SettingsMessage::UsageToggleDayTable,
        palette,
    );
    let tokens_note = kit::dim(lang.text(Msg::SettingsUsageTokensNote).to_owned(), palette);
    let mut section = Column::new().push(tokens_note).push(chart).push(table);
    if view.state.usage_day_table_open {
        section = section.push(day_table(summary, view, other_used));
    }
    section.spacing(spacing::XS).into()
}

/// One line per day, the newest first: what the bars show, as numbers.
fn day_table<'a>(
    summary: &UsageSummary,
    view: &SettingsView<'a>,
    other_used: bool,
) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let number = |title: String, width: Length| TableColumn {
        title,
        width,
        align_right: true,
        sort: SortMark::None,
        on_press: None,
    };
    let mut columns = vec![TableColumn {
        title: lang.text(Msg::SettingsUsageColDay).to_owned(),
        width: Length::FillPortion(2),
        align_right: false,
        sort: SortMark::None,
        on_press: None,
    }];
    columns.extend(
        summary
            .chart_models
            .iter()
            .map(|name| number(name.clone(), Length::FillPortion(2))),
    );
    if other_used {
        columns.push(number(
            lang.text(Msg::SettingsUsageOther).to_owned(),
            Length::FillPortion(2),
        ));
    }
    columns.push(number(
        lang.text(Msg::SettingsUsageColTotal).to_owned(),
        Length::FillPortion(2),
    ));
    let rows = summary
        .days
        .iter()
        .rev()
        .map(|day| {
            let named = summary.chart_models.len();
            let mut cells = vec![TableCell::plain(short_day(day.date, lang))];
            cells.extend(
                day.tokens
                    .iter()
                    .take(named)
                    .map(|&count| TableCell::plain(tokens_text(count, lang))),
            );
            if other_used {
                let other: u64 = day.tokens.iter().skip(named).sum();
                cells.push(TableCell::plain(tokens_text(other, lang)));
            }
            cells.push(TableCell::plain(tokens_text(day.tokens.iter().sum(), lang)));
            TableRow {
                cells,
                is_cursor: false,
                on_press: None,
                on_right_press: None,
            }
        })
        .collect();
    data_table(&columns, rows, palette)
}

fn by_model<'a>(summary: &UsageSummary, view: &SettingsView<'a>) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let all = summary.totals.tokens().max(1);
    let ascending = view.state.usage_tokens_ascending;
    let mut models: Vec<&ncrs_ai::ModelUsage> = summary.by_model.iter().collect();
    models.sort_by_key(|model| model.totals.tokens());
    if !ascending {
        models.reverse();
    }
    let column = |title: &str, width: Length, align_right: bool| TableColumn {
        title: title.to_owned(),
        width,
        align_right,
        sort: SortMark::None,
        on_press: None,
    };
    let columns = [
        column(
            lang.text(Msg::SettingsUsageColModel),
            Length::FillPortion(3),
            false,
        ),
        column(
            lang.text(Msg::SettingsUsageColShare),
            Length::FillPortion(6),
            false,
        ),
        TableColumn {
            sort: if ascending {
                SortMark::Ascending
            } else {
                SortMark::Descending
            },
            on_press: Some(SettingsMessage::UsageToggleSort),
            ..column(
                lang.text(Msg::SettingsUsageTokens),
                Length::FillPortion(2),
                true,
            )
        },
        column(
            lang.text(Msg::SettingsUsageRequests),
            Length::FillPortion(2),
            true,
        ),
        column(
            lang.text(Msg::SettingsUsageColCache),
            Length::FillPortion(3),
            true,
        ),
        column(
            lang.text(Msg::SettingsUsageSpend),
            Length::FillPortion(3),
            true,
        ),
    ];
    let rows = models
        .into_iter()
        .map(|model| {
            let named = summary
                .chart_models
                .iter()
                .position(|name| *name == model.model);
            let series = named.unwrap_or(CHART_MODELS);
            let tokens = model.totals.tokens();
            let priced = model.totals.priced_requests > 0;
            TableRow {
                cells: vec![
                    if named.is_none() {
                        TableCell::plain(model.model.clone())
                            .with_swatch(series)
                            .with_note(format!("· {}", lang.text(Msg::SettingsUsageOther)))
                    } else {
                        TableCell::cut(model.model.clone()).with_swatch(series)
                    },
                    TableCell::meter(tokens, all, series),
                    TableCell::plain(tokens_text(tokens, lang)),
                    TableCell::plain(model.totals.requests.to_string()),
                    TableCell::plain(format!("{} %", percent_text(model.totals.cache_hit_rate()))),
                    TableCell::plain(if priced {
                        money_text(model.totals.cost, lang)
                    } else {
                        lang.text(Msg::SettingsUsageNotReported).to_owned()
                    }),
                ],
                is_cursor: false,
                on_press: None,
                on_right_press: None,
            }
        })
        .collect();
    data_table(&columns, rows, palette)
}

/// The sections under the heading of the page.
pub fn usage_sections<'a>(view: &SettingsView<'a>) -> Vec<Element<'a, Message>> {
    let (lang, palette) = (view.lang, view.palette);
    let Some(summary) = view.state.usage_summary() else {
        return Vec::new();
    };
    let empty = view.state.usage.as_ref().is_some_and(|all| {
        all.iter()
            .all(|(_, per_period)| per_period.totals.requests == 0)
    });
    let problem = view.state.usage_problem.as_ref().map(|reason| {
        kit::error_line(
            fill_template(
                lang.text(Msg::SettingsUsageLogUnreadable),
                &[("{reason}", reason)],
            ),
            palette,
        )
    });
    if empty {
        let mut lines: Vec<Element<'a, Message>> = problem.into_iter().collect();
        lines.push(kit::dim(
            lang.text(Msg::SettingsUsageNone).to_owned(),
            palette,
        ));
        return lines;
    }
    let period = fill_template(
        lang.text(Msg::SettingsUsagePeriodDays),
        &[("{days}", &view.state.usage_days.to_string())],
    );
    let titled = |title: Msg| fill_template(lang.text(title), &[("{period}", &period)]);
    let sections = vec![
        overview(summary, view),
        kit::section(
            &titled(Msg::SettingsUsagePerDay),
            per_day(summary, view),
            palette,
        ),
        kit::section(
            &titled(Msg::SettingsUsageByModel),
            by_model(summary, view),
            palette,
        ),
    ];
    problem.into_iter().chain(sections).collect()
}
