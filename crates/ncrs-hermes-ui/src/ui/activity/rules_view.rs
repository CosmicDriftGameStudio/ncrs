//! The rules view of the list: how a rule becomes automatic, and one line per rule that files mail.

use iced::widget::{row, text};
use ncrs_index::UNCHANGED_OKS_FOR_AUTOMATIC;
use ncrs_ui_kit::activity_rows::state_chip;
use ncrs_ui_kit::info_card::{card_note, card_text, info_card};
use ncrs_ui_kit::setting_rows::RowLayout;
use ncrs_ui_kit::theme::{font_size, spacing};

use super::*;
use crate::ui::activity_stages::stage_rows;

pub(in crate::ui::activity) fn items<'a>(
    state: &ActivityPage,
    ask: Option<&AutomaticAsk>,
    lang: Language,
    palette: &Palette,
) -> Vec<Item<'a>> {
    if state.stages().is_empty() {
        return vec![Item::plain(SettingRow::adding(
            Some(lang.text(Msg::ActivityPageNone).to_owned()),
            None,
            Vec::new(),
        ))];
    }
    let mut items = vec![
        Item::plain(bare(explanation_card(lang, palette))),
        Item::plain(bare(column_head(lang, palette))),
    ];
    let rules = stage_rows(state, ask, state.filter(), lang, palette);
    if rules.is_empty() {
        items.push(Item::plain(SettingRow::adding(
            Some(lang.text(Msg::ActivityPageNothingMatches).to_owned()),
            None,
            Vec::new(),
        )));
    }
    items.extend(rules.into_iter().map(|(row, rule)| match rule {
        Some(known) => Item::of(row, Entry::Rule(known)),
        None => Item::plain(row),
    }));
    items
}

fn bare<'a>(content: iced::Element<'a, Message>) -> SettingRow<'a, Message> {
    SettingRow {
        layout: RowLayout::Bare,
        list_indent: Some(0.0),
        ..SettingRow::text(String::new(), None, content)
    }
}

/// "So wird eine Regel automatisch": the two stages, the count and the example.
fn explanation_card<'a>(lang: Language, palette: &Palette) -> iced::Element<'a, Message> {
    let count = UNCHANGED_OKS_FOR_AUTOMATIC.to_string();
    let stage_line = |stage: Msg, words: Msg| -> iced::Element<'a, Message> {
        row![
            state_chip(lang.text(stage), ChipTone::Plain, palette),
            card_text(lang.text(words), palette),
        ]
        .spacing(spacing::M)
        .align_y(iced::alignment::Vertical::Center)
        .into()
    };
    info_card(
        lang.text(Msg::ActivityPageRulesBoxHead),
        None,
        vec![
            stage_line(
                Msg::ActivityPageStageWithOk,
                Msg::ActivityPageRulesBoxWithOk,
            ),
            stage_line(
                Msg::ActivityPageStageAutomatic,
                Msg::ActivityPageRulesBoxAutomatic,
            ),
            card_note(
                fill_template(
                    lang.text(Msg::ActivityPageRulesBoxAfter),
                    &[("{count}", &count)],
                ),
                palette,
            ),
            kit::note_box(
                fill_template(
                    lang.text(Msg::ActivityPageRulesBoxExample),
                    &[("{count}", &count)],
                ),
                palette,
            ),
        ],
        palette,
    )
}

/// The heads of the columns: the rule, and the stage switch.
fn column_head<'a>(lang: Language, palette: &Palette) -> iced::Element<'a, Message> {
    let dim = |words: &str| {
        text(words.to_owned())
            .size(font_size::SMALL)
            .color(palette.dim_text)
    };
    row![
        dim(lang.text(Msg::ActivityPageRulesColumnRule)),
        iced::widget::Space::new().width(iced::Length::Fill),
        dim(lang.text(Msg::ActivityPageRulesColumnStage)),
    ]
    .spacing(spacing::M)
    .into()
}
