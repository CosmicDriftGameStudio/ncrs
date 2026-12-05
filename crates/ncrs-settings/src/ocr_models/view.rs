//! The card that asks before the models for reading scanned pages are
//! downloaded. Modal. Pure view over [`OcrModelsCard`]; it shows what would be
//! sent and where before anything is.

use iced::widget::text::Wrapping;
use iced::widget::{column, text};
use iced::{Element, Size};

use crate::message::OcrModelsMessage;
use crate::model_details::{
    details_fold, details_key_hint, overview_line, DeleteAction, ModelDetails,
};
use ncrs_i18n::fill_template;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{self, DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, error_line, paragraph, Tone};
use ncrs_ui_kit::theme::{font_size, spacing};

type Message = OcrModelsMessage;
use crate::ocr_models::{DownloadError, OcrModelsCard};
use ncrs_intake::{OCR_MODELS_HOST, OCR_MODELS_PROJECT, OCR_MODEL_FILES};
use ncrs_ui_kit::palette::Palette;

const SIZE: DialogSize = DialogSize::Medium;

/// The buttons from left to right: cancel is `0`, download is `1`.
pub const CANCEL_FOCUS: usize = 0;
pub const DOWNLOAD_FOCUS: usize = 1;

/// `focus` is the button Enter would press.
pub fn view<'a>(
    card: &OcrModelsCard,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    if card.is_finished() {
        return single_button_card(
            paragraph(lang.text(Msg::OcrModelsInstalled), palette),
            Msg::DialogDone,
            focus,
            window,
            lang,
            palette,
        );
    }
    let line_chars = frame::content_chars(SIZE, window, 0.0);
    if card.is_installed() {
        return installed_view(card, focus, window, lang, palette);
    }
    let intro = {
        let all_files: u64 = OCR_MODEL_FILES.iter().map(|file| file.size).sum();
        let mut intro = fill_template(
            lang.text(Msg::OcrModelsIntro),
            &[("{size}", format::size_shown(all_files, lang).as_str())],
        );
        if cfg!(target_os = "macos") {
            intro.push(' ');
            intro.push_str(lang.text(Msg::OcrModelsIntroSystem));
        }
        paragraph(intro, palette)
    };
    let mut body = column![intro].spacing(spacing::LINE_GAP);
    body = body.push(detail_line(
        fill_template(
            lang.text(Msg::OcrModelsHost),
            &[("{host}", OCR_MODELS_HOST)],
        ),
        line_chars,
        palette,
    ));
    for file in &OCR_MODEL_FILES {
        let size = format::size_shown(file.size, lang);
        body = body
            .push(detail_line(
                fill_template(
                    lang.text(Msg::OcrModelsFile),
                    &[("{name}", file.name), ("{size}", size.as_str())],
                ),
                line_chars,
                palette,
            ))
            .push(kit::one_line(
                checksum_line(lang.text(Msg::OcrModelsChecksum), file.sha256, line_chars),
                palette,
            ));
    }
    if let Some(target) = card.target() {
        let folder = target.to_string_lossy();
        body = body.push(detail_line(
            fill_template(lang.text(Msg::OcrModelsTarget), &[("{folder}", &folder)]),
            line_chars,
            palette,
        ));
    }
    body = body.push(paragraph(
        fill_template(
            lang.text(Msg::OcrModelsSource),
            &[("{project}", OCR_MODELS_PROJECT)],
        ),
        palette,
    ));
    if card.is_downloading() {
        body = body.push(
            text(lang.text(Msg::OcrModelsDownloading))
                .size(font_size::BODY)
                .color(palette.dim_text),
        );
        if let Some((received, total)) = card.progress() {
            body = body.push(crate::ai_model::view::progress(
                received,
                total,
                Msg::OcrModelsProgress,
                None,
                lang,
                palette,
            ));
        }
    }
    if let Some(error) = card.error() {
        body = body.push(error_line(error_text(error, lang), palette));
    }

    let download = (!card.is_downloading()).then_some(OcrModelsMessage::Download);
    let cancel = (!card.is_downloading()).then_some(OcrModelsMessage::Close);
    let frame = Frame::new(
        lang.text(Msg::OcrModelsTitle),
        body,
        SIZE,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::DialogCancel),
            cancel,
            Tone::filled_if(focus == CANCEL_FOCUS),
            palette,
        ),
        kit::button(
            lang.text(Msg::OcrModelsDownload),
            download,
            Tone::filled_if(focus == DOWNLOAD_FOCUS),
            palette,
        ),
    ])
    // Enter presses the focused button, which starts on Cancel.
    .hints(KeyHints {
        enter: false,
        tab: true,
    });
    // While the download runs Esc and the cross would do nothing.
    if card.is_downloading() {
        frame.into_element()
    } else {
        frame.on_close(OcrModelsMessage::Close).into_element()
    }
}

/// The focus of "Im Panel zeigen" on the installed card.
pub const SHOW_IN_PANEL_FOCUS: usize = 1;

fn installed_view<'a>(
    card: &OcrModelsCard,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let line_chars = frame::content_chars(SIZE, window, 0.0);
    let all_files: u64 = OCR_MODEL_FILES.iter().map(|file| file.size).sum();
    let shown_size = format::size_shown(all_files, lang);
    let overview = overview_line(lang.text(Msg::OcrModelsInstalledState), palette);
    let mut lines: Vec<Element<'a, Message>> = Vec::new();
    for file in &OCR_MODEL_FILES {
        let size = format::size_shown(file.size, lang);
        lines.push(detail_line(
            fill_template(
                lang.text(Msg::OcrModelsFile),
                &[("{name}", file.name), ("{size}", size.as_str())],
            ),
            line_chars,
            palette,
        ));
        lines.push(kit::one_line(
            checksum_line(lang.text(Msg::OcrModelsChecksum), file.sha256, line_chars),
            palette,
        ));
    }
    if let Some(target) = card.target() {
        lines.push(detail_line(
            fill_template(
                lang.text(Msg::OcrModelsTarget),
                &[("{folder}", &target.to_string_lossy())],
            ),
            line_chars,
            palette,
        ));
    }
    lines.push(paragraph(
        fill_template(
            lang.text(Msg::OcrModelsSource),
            &[("{project}", OCR_MODELS_PROJECT)],
        ),
        palette,
    ));
    let copy_buttons = card
        .target()
        .map(|_| {
            (
                lang.text(Msg::ModelDetailsCopyPath).to_owned(),
                OcrModelsMessage::CopyPath,
            )
        })
        .into_iter()
        .collect();
    let details = details_fold(
        ModelDetails {
            label: lang.text(Msg::ModelDetailsLabelOcr).to_owned(),
            open: card.details_are_open(),
            on_toggle: OcrModelsMessage::SetDetails(!card.details_are_open()),
            lines,
            copy_buttons,
            delete: Some(DeleteAction {
                label: lang.text(Msg::ModelDetailsDelete).to_owned(),
                on_press: OcrModelsMessage::Delete,
                note: fill_template(
                    lang.text(Msg::ModelDetailsDeleteNoteOcr),
                    &[("{size}", shown_size.as_str())],
                ),
            }),
        },
        palette,
    );
    let body = column![overview, details].spacing(spacing::LINE_GAP);
    Frame::new(
        lang.text(Msg::OcrModelsTitleInstalled),
        body,
        SIZE,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::ModelDetailsShowInPanel),
            card.first_model_file()
                .map(|_| OcrModelsMessage::ShowInPanel),
            Tone::filled_if(focus == SHOW_IN_PANEL_FOCUS),
            palette,
        ),
        kit::button(
            lang.text(Msg::DialogClose),
            Some(OcrModelsMessage::Close),
            Tone::filled_if(focus == CANCEL_FOCUS),
            palette,
        ),
    ])
    .on_close(OcrModelsMessage::Close)
    .page_hints(details_key_hint(card.details_are_open()))
    .hints(KeyHints {
        enter: false,
        tab: true,
    })
    .into_element()
}

/// Only the hash is shortened, so the label in front of it always stays whole.
fn checksum_line(template: &str, checksum: &str, line_chars: usize) -> String {
    let label_chars = template.chars().count().saturating_sub("{checksum}".len());
    let shown = format::ellipsize_middle(checksum, line_chars.saturating_sub(label_chars));
    fill_template(template, &[("{checksum}", &shown)])
}

fn single_button_card<'a>(
    body: Element<'a, Message>,
    label: Msg,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    Frame::new(
        lang.text(Msg::OcrModelsTitleInstalled),
        body,
        SIZE,
        window,
        lang,
        palette,
    )
    .buttons(vec![kit::button(
        lang.text(label),
        Some(OcrModelsMessage::Close),
        Tone::filled_if(focus == CANCEL_FOCUS),
        palette,
    )])
    .on_close(OcrModelsMessage::Close)
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

fn detail_line<'a>(content: String, line_chars: usize, palette: &Palette) -> Element<'a, Message> {
    text(format::ellipsize_middle(&content, line_chars))
        .size(font_size::BODY)
        .color(palette.text)
        .wrapping(Wrapping::None)
        .into()
}

fn error_text(error: &DownloadError, lang: Language) -> String {
    match error {
        DownloadError::NoDataFolder => lang.text(Msg::OcrModelsErrorNoFolder).to_owned(),
        other => fill_template(
            lang.text(Msg::OcrModelsError),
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
