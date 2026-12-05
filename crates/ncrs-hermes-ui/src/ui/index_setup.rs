//! The dialog that sets up the index: what works with and without it, and the
//! three ways to go on.

use iced::widget::{column, row, Column, Row};
use iced::{alignment, Element, Length, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::choice_tiles::{choice_tiles_selected, Tile};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, dim, group_heading, paragraph, Icon, Tone};
use ncrs_ui_kit::theme::spacing;

use crate::index_setup::{IndexSetup, IndexSetupMessage, SetupChoice, SetupStage};
use crate::message::{HermesOverviewMessage, Message};

/// A function of the app and whether it needs the index.
struct Feature {
    name: Msg,
    needs_index: bool,
}

const fn feature(name: Msg, needs_index: bool) -> Feature {
    Feature { name, needs_index }
}

const FEATURES: [Feature; 11] = [
    feature(Msg::SettingsGroupFiles, false),
    feature(Msg::IndexSetupFeatureGit, false),
    feature(Msg::ColumnCompare, false),
    feature(Msg::IndexSetupFeatureSpace, false),
    feature(Msg::ActionNotes, false),
    feature(Msg::SettingsRowViewer, false),
    feature(Msg::ActionCommandPalette, false),
    feature(Msg::IndexSetupFeatureSearchDisk, false),
    feature(Msg::MailViewTabTitle, true),
    feature(Msg::IndexSetupFeatureSorting, true),
    feature(Msg::IndexSetupFeatureSearchIndex, true),
];

fn send(message: IndexSetupMessage) -> Message {
    Message::HermesOverview(HermesOverviewMessage::IndexSetup(message))
}

/// One column of the list: the same rows on both sides, so what only the index
/// gives can be read across.
fn feature_column<'a>(
    heading: &'a str,
    with_index: bool,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let rows = FEATURES.iter().fold(Column::new(), |rows, entry| {
        let works = with_index || !entry.needs_index;
        let (icon, color) = if works {
            (Icon::CircleCheck, palette.success)
        } else {
            (Icon::Ban, palette.dim_text)
        };
        let name = lang.text(entry.name);
        let line: Element<'a, Message> = if works {
            paragraph(name, palette)
        } else {
            dim(name, palette)
        };
        rows.push(
            Row::new()
                .push(kit::icon(icon, color))
                .push(line)
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
        )
    });
    column![group_heading(heading, palette), rows.spacing(spacing::XS)]
        .spacing(spacing::LINE_GAP)
        .width(Length::FillPortion(1))
        .into()
}

fn tiles<'a>(selected: SetupChoice, lang: Language, palette: &Palette) -> Element<'a, Message> {
    let tile = |icon, title, note, choice| Tile {
        icon,
        title: lang.text(title).to_owned(),
        note: lang.text(note).to_owned(),
        on_press: send(IndexSetupMessage::Choose(choice)),
    };
    choice_tiles_selected(
        vec![
            tile(
                Icon::Lock,
                Msg::IndexSetupEncryptedTitle,
                Msg::IndexSetupEncryptedText,
                SetupChoice::Encrypted,
            ),
            tile(
                Icon::TriangleAlert,
                Msg::IndexSetupPlainTitle,
                Msg::IndexSetupPlainText,
                SetupChoice::Plain,
            ),
            tile(
                Icon::Ban,
                Msg::IndexSetupNoneTitle,
                Msg::IndexSetupNoneText,
                SetupChoice::NoIndex,
            ),
        ],
        selected.position(),
        palette,
    )
}

pub fn dialog<'a>(
    setup: &IndexSetup,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let body = column![
        paragraph(lang.text(Msg::IndexSetupIntro), palette),
        row![
            feature_column(lang.text(Msg::IndexSetupColumnWith), true, lang, palette),
            feature_column(
                lang.text(Msg::IndexSetupColumnWithout),
                false,
                lang,
                palette
            ),
        ]
        .spacing(spacing::XXL),
        tiles(setup.choice, lang, palette),
        dim(lang.text(Msg::IndexSetupFooter), palette),
    ]
    .spacing(spacing::XL);
    let confirm = match setup.choice {
        SetupChoice::NoIndex => Msg::IndexSetupConfirmNone,
        SetupChoice::Encrypted | SetupChoice::Plain => Msg::IndexSetupConfirm,
    };
    let choosing = setup.stage == SetupStage::Choosing;
    Frame::new(
        lang.text(Msg::IndexSetupTitle),
        body,
        DialogSize::Broad,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::FilingNotNow),
            choosing.then(|| send(IndexSetupMessage::Close)),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            lang.text(confirm),
            choosing.then(|| send(IndexSetupMessage::Confirm)),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(send(IndexSetupMessage::Close))
    .hints(KeyHints {
        enter: true,
        tab: false,
    })
    .into_element()
}
