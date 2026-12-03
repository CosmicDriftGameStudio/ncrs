//! The card that asks before the AI model is downloaded. Modal. Pure view over
//! [`AiModelCard`]; it shows what would be fetched and from where before
//! anything is.

use std::time::Instant;

use iced::widget::{column, text};
use iced::{Element, Size};
use ncrs_ai::LOCAL_MODEL;

use crate::ai_model::{
    AiModelCard, DownloadError, InstallOutcome, AI_MODEL_HOST, AI_MODEL_LICENSE, AI_MODEL_PROJECT,
};
use crate::message::AiModelMessage;
use ncrs_i18n::fill_template;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{self, DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, dim, error_line, one_line, paragraph, Tone};
use ncrs_ui_kit::theme::{font_size, spacing};

type Message = AiModelMessage;
use ncrs_ui_kit::palette::Palette;

const SIZE: DialogSize = DialogSize::Medium;

/// The buttons from left to right: cancel is `0`, the download button (which
/// stops a running download) is `1`.
pub const CANCEL_FOCUS: usize = 0;
pub const DOWNLOAD_FOCUS: usize = 1;

/// `focus` is the button Enter would press.
pub fn view<'a>(
    card: &AiModelCard,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    if card.is_finished() {
        let outcome = card.outcome().unwrap_or(InstallOutcome::TurningOn);
        return finished_view(outcome, focus, window, lang, palette);
    }
    let line_chars = frame::content_chars(SIZE, window, 0.0);
    let size = format::megabytes(LOCAL_MODEL.size);
    let download_size = format::size_shown(LOCAL_MODEL.size, lang);
    let intro = if card.is_installed() {
        text(lang.text(Msg::AiModelInstalledState))
            .size(font_size::BODY)
            .color(palette.success)
            .into()
    } else {
        paragraph(
            fill_template(
                lang.text(Msg::AiModelIntro),
                &[("{size}", download_size.as_str())],
            ),
            palette,
        )
    };
    let mut body = column![intro].spacing(spacing::LINE_GAP);
    if !card.is_installed() {
        body = body.push(detail_line(
            fill_template(lang.text(Msg::AiModelHost), &[("{host}", AI_MODEL_HOST)]),
            line_chars,
            palette,
        ));
    }
    body = body.push(detail_line(
        fill_template(
            lang.text(Msg::AiModelFile),
            &[("{name}", LOCAL_MODEL.name), ("{size}", size.as_str())],
        ),
        line_chars,
        palette,
    ));
    if let Some(target) = card.target() {
        let folder = target.to_string_lossy();
        body = body.push(detail_line(
            fill_template(lang.text(Msg::AiModelTarget), &[("{folder}", &folder)]),
            line_chars,
            palette,
        ));
    }
    if !card.is_installed() {
        body = body
            .push(one_line(
                checksum_line(
                    lang.text(Msg::AiModelChecksum),
                    LOCAL_MODEL.sha256,
                    line_chars,
                ),
                palette,
            ))
            .push(detail_line(
                fill_template(
                    lang.text(Msg::AiModelLicense),
                    &[("{license}", AI_MODEL_LICENSE)],
                ),
                line_chars,
                palette,
            ));
    }
    body = body.push(paragraph(
        fill_template(
            lang.text(Msg::AiModelSource),
            &[("{project}", AI_MODEL_PROJECT)],
        ),
        palette,
    ));
    if card.is_downloading() {
        let line = if card.is_stopping() {
            Msg::AiModelStopping
        } else {
            Msg::AiModelDownloading
        };
        body = body.push(dim(lang.text(line), palette));
        if let Some((received, total)) = card.progress() {
            body = body.push(progress(
                received,
                total,
                Msg::AiModelProgress,
                card.minutes_left(Instant::now()),
                lang,
                palette,
            ));
        }
    } else if card.is_paused() {
        body = body.push(dim(lang.text(Msg::AiModelPaused), palette));
    }
    if let Some(error) = card.error() {
        body = body.push(error_line(error_text(error, lang), palette));
    }

    if card.is_installed() {
        let mut buttons = vec![kit::button(
            lang.text(Msg::DialogClose),
            Some(AiModelMessage::Close),
            Tone::filled_if(focus == CANCEL_FOCUS),
            palette,
        )];
        if card.has_turn_on_button() {
            buttons.push(kit::button(
                lang.text(Msg::AiModelTurnOn),
                Some(AiModelMessage::TurnOn),
                Tone::filled_if(focus == DOWNLOAD_FOCUS),
                palette,
            ));
        }
        return Frame::new(
            lang.text(Msg::AiModelTitleInstalled),
            body,
            SIZE,
            window,
            lang,
            palette,
        )
        .buttons(buttons)
        .on_close(AiModelMessage::Close)
        .hints(KeyHints {
            enter: false,
            tab: card.has_turn_on_button(),
        })
        .into_element();
    }
    let (action_label, action) = if card.is_downloading() {
        (
            Msg::AiModelStop,
            (!card.is_stopping()).then_some(AiModelMessage::Stop),
        )
    } else if card.continues() {
        (Msg::AiModelContinue, Some(AiModelMessage::Download))
    } else {
        (Msg::AiModelDownload, Some(AiModelMessage::Download))
    };
    let action_text = match action_label {
        Msg::AiModelDownload | Msg::AiModelContinue => fill_template(
            lang.text(action_label),
            &[("{size}", download_size.as_str())],
        ),
        other => lang.text(other).to_owned(),
    };
    let action_button = kit::button(
        &action_text,
        action,
        Tone::filled_if(focus == DOWNLOAD_FOCUS || card.is_downloading()),
        palette,
    );
    let buttons = if card.is_downloading() {
        vec![action_button]
    } else {
        vec![
            kit::button(
                lang.text(Msg::DialogCancel),
                Some(AiModelMessage::Close),
                Tone::filled_if(focus == CANCEL_FOCUS),
                palette,
            ),
            action_button,
        ]
    };
    let frame = Frame::new(
        lang.text(Msg::AiModelTitle),
        body,
        SIZE,
        window,
        lang,
        palette,
    )
    .buttons(buttons)
    // Enter presses the focused button, which starts on Cancel.
    .hints(KeyHints {
        enter: false,
        tab: !card.is_downloading(),
    });
    // While the download runs only its own button ends it; Esc and the cross would do nothing.
    if card.is_downloading() {
        frame.into_element()
    } else {
        frame.on_close(AiModelMessage::Close).into_element()
    }
}

/// The bar of a download and the line of figures under it.
pub fn progress<'a, M: Clone + 'a>(
    received: u64,
    total: u64,
    line: Msg,
    minutes_left: Option<u64>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let (done, all, percent) = format::download_figures(received, total);
    let fraction = if total == 0 {
        0.0
    } else {
        received as f32 / total as f32
    };
    let mut figures = fill_template(
        lang.text(line),
        &[
            ("{received}", done.as_str()),
            ("{total}", all.as_str()),
            ("{percent}", percent.as_str()),
        ],
    );
    if let Some(minutes) = minutes_left {
        figures.push_str(" \u{b7} ");
        figures.push_str(&fill_template(
            lang.text(Msg::AiModelTimeLeft),
            &[("{minutes}", &minutes.to_string())],
        ));
    }
    column![kit::progress_bar(fraction, palette), dim(figures, palette)]
        .spacing(spacing::LINE_GAP)
        .into()
}

/// A card that only reports and has one button to leave by.
pub fn done_card<'a>(
    body: Element<'a, Message>,
    second_button: Option<(Msg, Message)>,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let has_second_button = second_button.is_some();
    let mut buttons = vec![kit::button(
        lang.text(Msg::DialogDone),
        Some(AiModelMessage::Close),
        Tone::filled_if(focus == CANCEL_FOCUS),
        palette,
    )];
    if let Some((label, message)) = second_button {
        buttons.push(kit::button(
            lang.text(label),
            Some(message),
            Tone::filled_if(focus == DOWNLOAD_FOCUS),
            palette,
        ));
    }
    Frame::new(
        lang.text(Msg::AiModelTitleInstalled),
        body,
        SIZE,
        window,
        lang,
        palette,
    )
    .buttons(buttons)
    .on_close(AiModelMessage::Close)
    .hints(KeyHints {
        enter: false,
        tab: has_second_button,
    })
    .into_element()
}

fn finished_view<'a>(
    outcome: InstallOutcome,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let sentence = match outcome {
        InstallOutcome::TurningOn => Msg::AiModelTurningOn,
        InstallOutcome::TurnedOn => Msg::AiModelTurnedOn,
        InstallOutcome::TurnedOnAtNextStart => Msg::AiModelTurnedOnNextStart,
        InstallOutcome::InUse => Msg::AiModelInUse,
        InstallOutcome::StillOff => Msg::AiModelStillOff,
    };
    let second = (outcome == InstallOutcome::StillOff)
        .then_some((Msg::AiModelTurnOn, AiModelMessage::TurnOn));
    done_card(
        paragraph(lang.text(sentence), palette),
        second,
        focus,
        window,
        lang,
        palette,
    )
}

/// Only the hash is shortened, so the label in front of it always stays whole.
fn checksum_line(template: &str, checksum: &str, line_chars: usize) -> String {
    let label_chars = template.chars().count().saturating_sub("{checksum}".len());
    let shown = format::ellipsize_middle(checksum, line_chars.saturating_sub(label_chars));
    fill_template(template, &[("{checksum}", &shown)])
}

fn detail_line<'a>(content: String, line_chars: usize, palette: &Palette) -> Element<'a, Message> {
    one_line(format::ellipsize_middle(&content, line_chars), palette)
}

fn error_text(error: &DownloadError, lang: Language) -> String {
    match error {
        DownloadError::NoDataFolder => lang.text(Msg::AiModelErrorNoFolder).to_owned(),
        other => fill_template(
            lang.text(Msg::AiModelError),
            &[("{detail}", error_detail(other, lang).as_str())],
        ),
    }
}

/// What goes into the error line: a network failure in words of the UI
/// language, the rest as the check wrote it.
fn error_detail(error: &DownloadError, lang: Language) -> String {
    match error {
        DownloadError::Network(fetch) => crate::download_error::download_error_text(fetch, lang),
        other => other.to_string(),
    }
}
