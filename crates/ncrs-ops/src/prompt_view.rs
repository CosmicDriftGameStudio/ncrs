//! The modal prompt: a text field and two buttons over a dimmed background.
//!
//! Pure function, like every other component: it takes the prompt state
//! and the language and returns an `Element`. It never mutates anything.

use iced::widget::{column, row};
use iced::{alignment, Element, Size};

use ncrs_fs::archive::ArchiveFormat;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::numbered_hint::numbered_hint;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

use crate::prompt::{Prompt, PromptError, PromptKind, PromptProblem};

/// The text field carries an id, because `TextInput::id` exists and
/// `iced_selector` can find it. The buttons do not — see the note where they
/// are built.
pub const FIELD_ID: &str = "prompt-field";

/// Renders the prompt for `state`, or nothing when there is no prompt.
///
/// The messages are passed in rather than built here, so this component stays
/// a view and the app decides them.
/// What the prompt sends.
pub struct PromptMessages<'a, Message> {
    pub on_input: Box<dyn Fn(String) -> Message + 'a>,
    pub on_submit: Message,
    pub on_cancel: Message,
    pub on_toggle_keep_folders: Message,
    pub on_format: Box<dyn Fn(ArchiveFormat) -> Message + 'a>,
}

impl<Message> std::fmt::Debug for PromptMessages<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptMessages").finish_non_exhaustive()
    }
}

pub fn view<'a, Message: Clone + 'a>(
    state: &'a Prompt,
    window: Size,
    lang: Language,
    palette: &Palette,
    folder: &str,
    messages: PromptMessages<'a, Message>,
) -> Option<Element<'a, Message>> {
    let PromptMessages {
        on_input,
        on_submit,
        on_cancel,
        on_toggle_keep_folders,
        on_format,
    } = messages;
    let (title, label, confirm_label) = match state.kind() {
        PromptKind::CreateDir => (
            lang.text(Msg::DialogMkdirTitle),
            lang.text(Msg::DialogMkdirLabel),
            lang.text(Msg::DialogMkdirCreate),
        ),
        // The label and button say "name" and "create", which fit a file too.
        PromptKind::CreateFile => (
            lang.text(Msg::DialogNewFileTitle),
            lang.text(Msg::DialogMkdirLabel),
            lang.text(Msg::DialogMkdirCreate),
        ),
        PromptKind::Paste => (
            lang.text(Msg::DialogPasteTitle),
            lang.text(Msg::DialogMkdirLabel),
            lang.text(Msg::DialogPasteConfirm),
        ),
        PromptKind::Pack => (
            lang.text(Msg::DialogPackTitle),
            lang.text(Msg::DialogPackLabel),
            lang.text(Msg::DialogPackConfirm),
        ),
        PromptKind::TagByPattern => (
            lang.text(Msg::DialogTagPatternTitle),
            lang.text(Msg::DialogTagPatternLabel),
            lang.text(Msg::DialogTagPatternConfirm),
        ),
        PromptKind::GoToPath => (
            lang.text(Msg::DialogGoToPathTitle),
            lang.text(Msg::DialogGoToPathLabel),
            lang.text(Msg::DialogGoToPathConfirm),
        ),
        PromptKind::UntagByPattern => (
            lang.text(Msg::DialogUntagPatternTitle),
            lang.text(Msg::DialogTagPatternLabel),
            lang.text(Msg::DialogUntagPatternConfirm),
        ),
    };

    let field = kit::text_field(
        label,
        state.name(),
        FIELD_ID,
        Some(on_input),
        on_submit.clone(),
        palette,
    );

    // `on_press_maybe(None)` is how iced disables a button: no message, so a
    // keypress while the operation runs does nothing. There is no `disabled`.
    // The buttons carry no `widget::Id`: `Button::id` does not exist in iced
    // 0.14, and `iced_selector` can only find widgets by id. So they are found
    // by their bounds instead — see `ui_tests`, which clicks at the position
    // the layout reports for them. That is why the layout test and the click
    // test have to agree about where the buttons are.
    let idle = !state.busy();
    let confirm = if matches!(
        state.error(),
        Some(PromptError::Problem(PromptProblem::NoSpace { .. }))
    ) {
        lang.text(Msg::TransferStartAnyway)
    } else {
        confirm_label
    };
    let confirm_button =
        kit::enter_button(confirm, idle.then_some(on_submit), Tone::Primary, palette);
    let cancel_button = kit::button(
        lang.text(Msg::DialogCancel),
        idle.then(|| on_cancel.clone()),
        Tone::Secondary,
        palette,
    );

    let mut body = column![].spacing(spacing::LINE_GAP);
    if state.kind() == PromptKind::Pack {
        body = body.push(kit::paragraph(
            lang.text(Msg::DialogPackTarget).to_owned(),
            palette,
        ));
    }
    body = body.push(field);
    if state.kind() == PromptKind::CreateDir {
        body = body.push(kit::dim_line(
            fill_template(lang.text(Msg::DialogMkdirWhere), &[("{folder}", folder)]),
            palette,
        ));
    }
    if state.kind() == PromptKind::Pack {
        body = body.push(format_choice(state.archive_format(), &on_format, palette));
        if let Some(format) = state.archive_format() {
            body = body.push(kit::dim(lang.text(format_note(format)), palette));
        }
    }
    let hits = state.hits().filter(|_| state.kind() == PromptKind::Pack);
    if let Some(pack) = hits {
        body = body.push(keep_folders_row(
            pack.keep_folders,
            on_toggle_keep_folders,
            lang,
            palette,
        ));
        if !pack.keep_folders {
            body = body.extend(numbered_hint(
                lang.text(Msg::HintNumberedInArchive),
                &pack.numbered,
                Some(&pack.scope),
                lang,
                palette,
            ));
        }
    }

    if let Some(error) = state.error() {
        let message: String = match error {
            PromptError::Problem(PromptProblem::NoSpace { needed, free }) => {
                no_space_text(*needed, *free, lang)
            }
            PromptError::Problem(problem) => lang.text(problem_message(*problem)).to_owned(),
            PromptError::Failed(text) => text.clone(),
        };
        body = body.push(kit::error_line(message, palette));
    }
    // A path needs the room of a list dialog; the other prompts take a name or a pattern.
    let size = match state.kind() {
        PromptKind::GoToPath => DialogSize::Large,
        PromptKind::Pack => DialogSize::Medium,
        _ => DialogSize::Small,
    };
    let mut framed = Frame::new(title, body, size, window, lang, palette)
        .buttons(vec![cancel_button, confirm_button])
        .hints(KeyHints {
            enter: true,
            tab: false,
        });
    if hits.is_some() {
        framed = framed.subtitle(subtitle_of_hits(state, lang));
    } else if state.kind() == PromptKind::Pack {
        let count = state.sources().len();
        let one_name = state
            .sources()
            .first()
            .and_then(|path| path.file_name())
            .map(|name| ncrs_ui_kit::format::shown_name(&name.to_string_lossy()))
            .filter(|_| count == 1);
        framed = framed.subtitle(match one_name {
            Some(name) => {
                fill_template(lang.text(Msg::DialogPackSubtitleOne), &[("{name}", &name)])
            }
            None => fill_template(
                lang.text(Msg::DialogPackSubtitle),
                &[("{count}", &count.to_string())],
            ),
        });
    }
    if idle {
        framed = framed.on_close(on_cancel);
    }
    Some(framed.into_element())
}

fn subtitle_of_hits(state: &Prompt, lang: Language) -> String {
    let count = state.sources().len();
    fill_template(
        lang.text(if count == 1 {
            Msg::DialogPackSubtitleHitsOne
        } else {
            Msg::DialogPackSubtitleHits
        }),
        &[("{count}", &count.to_string())],
    )
}

const PACK_FORMATS: [ArchiveFormat; 5] = [
    ArchiveFormat::Zip,
    ArchiveFormat::SevenZip,
    ArchiveFormat::Tar,
    ArchiveFormat::TarGz,
    ArchiveFormat::TarZst,
];

fn format_note(format: ArchiveFormat) -> Msg {
    match format {
        ArchiveFormat::Zip => Msg::DialogPackFormatZip,
        ArchiveFormat::SevenZip => Msg::DialogPackFormatSevenZip,
        ArchiveFormat::Tar => Msg::DialogPackFormatTar,
        ArchiveFormat::TarGz => Msg::DialogPackFormatTarGz,
        ArchiveFormat::TarZst => Msg::DialogPackFormatTarZst,
    }
}

/// One segment per archive format; none is selected while the typed ending is
/// none of them.
fn format_choice<'a, Message: Clone + 'a>(
    selected: Option<ArchiveFormat>,
    on_format: &dyn Fn(ArchiveFormat) -> Message,
    palette: &Palette,
) -> Element<'a, Message> {
    let options: Vec<(&str, Message)> = PACK_FORMATS
        .iter()
        .map(|&format| (format.ending().trim_start_matches('.'), on_format(format)))
        .collect();
    let position = selected.and_then(|format| PACK_FORMATS.iter().position(|&each| each == format));
    kit::segmented(&options, position.unwrap_or(usize::MAX), true, palette)
}

/// The checkbox that keeps the folders of the hits in the archive.
fn keep_folders_row<'a, Message: Clone + 'a>(
    keep: bool,
    on_toggle: Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let state = if keep { Check::On } else { Check::Off };
    row![
        kit::labelled_checkbox(
            state,
            Some(on_toggle),
            Some(lang.text(Msg::DialogPackKeepFolders)),
            palette,
        ),
        kit::dim(lang.text(Msg::DialogPackKeepFoldersNote), palette),
    ]
    .spacing(spacing::LINE_GAP)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn no_space_text(needed: u64, free: u64, lang: Language) -> String {
    fill_template(
        lang.text(Msg::TransferErrorNoSpace),
        &[
            ("{needed}", &ncrs_ui_kit::format::size_shown(needed, lang)),
            ("{free}", &ncrs_ui_kit::format::size_shown(free, lang)),
        ],
    )
}

fn problem_message(problem: PromptProblem) -> Msg {
    match problem {
        PromptProblem::EmptyName => Msg::ErrorEmptyName,
        PromptProblem::ReservedName => Msg::ErrorReservedName,
        PromptProblem::SeparatorNotAllowed => Msg::ErrorSeparatorNotAllowed,
        PromptProblem::CharacterNotAllowed => Msg::ErrorNameCharacter,
        PromptProblem::ControlNotAllowed => Msg::ErrorRenameControl,
        PromptProblem::TrailingNotAllowed => Msg::ErrorRenameTrailing,
        PromptProblem::NameTooLong => Msg::ErrorRenameTooLong,
        PromptProblem::DeviceName => Msg::ErrorRenameDevice,
        PromptProblem::ArchiveExtension => Msg::ErrorPackExtension,
        PromptProblem::ArchiveExists => Msg::ErrorPackExists,
        PromptProblem::ArchiveFolderMissing => Msg::ErrorPackFolderMissing,
        PromptProblem::ArchiveInsideSource => Msg::ErrorPackInsideSource,
        PromptProblem::NoSpace { .. } => Msg::TransferErrorNoSpace,
    }
}
