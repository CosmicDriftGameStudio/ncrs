//! The files an undo left behind, in the detail of their run: why each stayed, and what the user
//! can do about it.

use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length};
use ncrs_filing::filing::StayReason;
use ncrs_ui_kit::theme::{self, font_size, spacing};
use ncrs_ui_kit::APP_FONT_BOLD;

use super::buttons::DetailButtons;
use super::*;

fn reason_of(batch: &ActivityBatch, path: &Path) -> StayReason {
    batch
        .stayed_why
        .iter()
        .find(|(listed, _)| listed == path)
        .map_or(StayReason::Other, |(_, reason)| *reason)
}

/// The place a file would go back to.
fn old_place_of(batch: &ActivityBatch, path: &Path) -> Option<std::path::PathBuf> {
    batch
        .moves
        .iter()
        .find(|(_, to)| to == path)
        .map(|(from, _)| from.clone())
}

pub(in crate::ui::activity) fn block<'a>(
    keys: &DetailButtons,
    batch: &ActivityBatch,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let count = batch.stayed.len();
    let intro = if count == 1 {
        lang.text(Msg::ActivityPageStayedIntroOne).to_owned()
    } else {
        fill_template(
            lang.text(Msg::ActivityPageStayedIntroMany),
            &[("{count}", &count.to_string())],
        )
    };
    let mut head = row![text(intro)
        .size(font_size::BODY)
        .color(palette.text)
        .width(Length::Fill)]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Top);
    if count > 1 {
        head = head.push(keys.button(
            lang.text(Msg::ActivityPageStayKeepAll),
            Some(send(ActivityMessage::KeepAllStayed(batch.run))),
            Tone::Secondary,
            palette,
        ));
    }
    let mut body = column![head].spacing(spacing::L);
    for path in &batch.stayed {
        body = body.push(file_part(keys, batch, path, home, lang, palette));
    }
    container(body)
        .padding(spacing::L)
        .width(Length::Fill)
        .style(theme::outlined_in(palette.error))
        .into()
}

fn file_part<'a>(
    keys: &DetailButtons,
    batch: &ActivityBatch,
    path: &Path,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let reason = reason_of(batch, path);
    let here = folder_of(path, home);
    let back = old_place_of(batch, path)
        .map(|place| folder_of(&place, home))
        .unwrap_or_default();
    let why = match reason {
        StayReason::Occupied => fill_template(
            lang.text(Msg::ActivityPageStayOccupied),
            &[("{folder}", &back)],
        ),
        StayReason::Changed => lang.text(Msg::ActivityPageStayChanged).to_owned(),
        StayReason::Other => lang.text(Msg::ActivityPageStayOther).to_owned(),
    };
    let mut buttons = row![keys.button(
        lang.text(Msg::ActivityPageStayKeep),
        Some(send(ActivityMessage::KeepStayed {
            run: batch.run,
            path: path.to_path_buf(),
        })),
        Tone::Primary,
        palette,
    )]
    .spacing(spacing::M);
    let put_back = match (reason, batch.mail.is_none()) {
        (StayReason::Occupied, true) => Some((
            Msg::ActivityPageStayPutBackAsk,
            ActivityMessage::AskPutBack {
                run: batch.run,
                path: path.to_path_buf(),
            },
            Msg::ActivityPageStayExplainOccupied,
        )),
        (StayReason::Changed, true) => Some((
            Msg::ActivityPageStayPutBack,
            ActivityMessage::PutBackNow {
                run: batch.run,
                path: path.to_path_buf(),
            },
            Msg::ActivityPageStayExplainChanged,
        )),
        _ => None,
    };
    let explain = match &put_back {
        Some((_, _, explain)) => fill_template(
            lang.text(*explain),
            &[("{folder}", &here), ("{back}", &back)],
        ),
        None => fill_template(
            lang.text(Msg::ActivityPageStayExplainOther),
            &[("{folder}", &here)],
        ),
    };
    if let Some((label, message, _)) = put_back {
        buttons = buttons.push(keys.button(
            lang.text(label),
            Some(send(message)),
            Tone::Secondary,
            palette,
        ));
    }
    buttons = buttons.push(keys.button(
        lang.text(Msg::HermesPagesShowFile),
        Some(send(ActivityMessage::ShowFile(path.to_path_buf()))),
        Tone::Secondary,
        palette,
    ));
    column![
        text(file_name(path))
            .size(font_size::BODY)
            .font(APP_FONT_BOLD)
            .color(palette.text),
        kit::dim(
            fill_template(
                lang.text(Msg::ActivityPageStayStillIn),
                &[("{folder}", &here)]
            ),
            palette
        ),
        kit::paragraph(why, palette),
        buttons,
        container(kit::dim(explain, palette))
            .padding([spacing::XS, 0.0])
            .width(Length::Fill),
        Space::new().height(0),
    ]
    .spacing(spacing::M)
    .into()
}

/// The files of an undone run that are back at their old place.
pub(in crate::ui::activity) fn back_block<'a>(
    batch: &ActivityBatch,
    has_stayed: bool,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let back: Vec<&(std::path::PathBuf, std::path::PathBuf)> = batch
        .moves
        .iter()
        .filter(|(_, to)| !batch.stayed.contains(to))
        .collect();
    if back.is_empty() {
        return None;
    }
    let mut body = column![ncrs_ui_kit::page_text::caps_label(
        &fill_template(
            lang.text(Msg::ActivityPageBackHead),
            &[("{files}", &files_text(back.len(), lang))],
        ),
        palette.dim_text,
    )]
    .spacing(spacing::M);
    if has_stayed {
        body = body.push(kit::dim(
            lang.text(Msg::ActivityPageBackNothingToDo).to_owned(),
            palette,
        ));
    }
    let rows: Vec<SettingRow<'a, Message>> = back
        .iter()
        .take(MAX_FILES_SHOWN)
        .map(|(from, _)| {
            SettingRow::listed_buttons(
                file_name(from),
                Some(fill_template(
                    lang.text(Msg::ActivityPageBackIn),
                    &[("{folder}", &folder_of(from, home))],
                )),
                None,
                vec![RowButton::new(
                    lang.text(Msg::HermesPagesShowFile),
                    Some(send(ActivityMessage::ShowFile(from.clone()))),
                    Tone::Secondary,
                )],
                palette,
            )
        })
        .collect();
    for section in ncrs_ui_kit::setting_rows::sections(
        vec![Group {
            intro: None,
            title: String::new(),
            rows,
        }],
        |_| true,
        None,
        palette,
    ) {
        body = body.push(section);
    }
    Some(body.into())
}
