//! The keyboard shortcuts dialog: a search field, every action with its group
//! and its keys as key caps, and below the list what the last edit needs or
//! said. Pure view over [`KeyBindings`].

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, text, Row as WidgetRow};
use iced::{alignment, Element, Length, Size};

use crate::key_bindings::{GitShortcut, KeyBindings, Mode, Notice, Row, VISIBLE_ROWS};
use crate::message::KeyBindingsMessage;
use ncrs_config::keymap::{binding_label, Binding, KeyRefusal, MAX_KEYS_PER_ACTION};
use ncrs_i18n::fill_template;
use ncrs_i18n::{FuturamaName, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{self, DialogSize, Frame, PageHint};
use ncrs_ui_kit::kit::{self, ListView, Tone};
use ncrs_ui_kit::theme::{font_size, size, spacing};

type Message = KeyBindingsMessage;
use ncrs_ui_kit::palette::Palette;

pub const SEARCH_FIELD_ID: &str = "key-bindings-query";

/// The shares of a row: the action, its group, its keys.
const ACTION_PORTION: u16 = 7;
const GROUP_PORTION: u16 = 2;
const KEYS_PORTION: u16 = 3;

/// A theme name cut shorter than this many characters says nothing, so it is
/// left out instead.
const MIN_THEME_NAME_CHARS: usize = 4;

/// The cap that adds a key, on the selected row.
const ADD_CAP: &str = "+";

const HINTS: &[PageHint] = &[
    PageHint {
        key: "⌫",
        verb: Msg::KeyBindingsHintRemove,
    },
    PageHint {
        key: "⇧⌫",
        verb: Msg::KeyBindingsHintReset,
    },
];

fn label_of(binding: &Binding) -> String {
    binding_label(binding).unwrap_or_default()
}

pub fn view<'a>(
    dialog: &'a KeyBindings,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let field = kit::text_field(
        lang.text(Msg::KeyBindingsSearchPlaceholder),
        dialog.query(),
        SEARCH_FIELD_ID,
        Some(KeyBindingsMessage::SearchChanged),
        KeyBindingsMessage::Record,
        palette,
    );
    let offset = dialog.offset();
    let git_shown = dialog.git_shortcuts_shown();
    let actions = dialog
        .rows()
        .iter()
        .enumerate()
        .skip(offset)
        .map(|(index, entry)| {
            action_row(dialog, index, entry, action_width(window), lang, palette)
        });
    let first_git = dialog.rows().len();
    let git = git_shown
        .iter()
        .enumerate()
        .map(|(place, shortcut)| (first_git + place, *shortcut))
        .skip_while(|(index, _)| *index < offset)
        .map(|(index, shortcut)| {
            git_row(dialog, index, shortcut, action_width(window), lang, palette)
        });
    let rows: Vec<Element<'a, Message>> = actions.chain(git).take(VISIBLE_ROWS).collect();
    let list = kit::scroll_list(
        header(lang, palette),
        rows,
        ListView {
            len: dialog.listed_len(),
            visible: VISIBLE_ROWS,
            offset,
        },
        KeyBindingsMessage::Scrolled,
        palette,
    );
    let on_editable_row =
        matches!(dialog.mode(), Mode::Browsing) && dialog.cursor() < dialog.rows().len();
    let mut content = column![field, list].spacing(spacing::M);
    if on_editable_row {
        content = content.push(kit::dim(lang.text(Msg::KeyBindingsHowTo), palette));
    }
    let git_in_view = dialog.cursor() >= first_git || offset + VISIBLE_ROWS > first_git;
    if !git_shown.is_empty() && git_in_view {
        content = content.push(
            column![
                kit::dim(lang.text(Msg::KeyBindingsGitNote), palette),
                kit::button(
                    lang.text(Msg::SettingsConfigOpen),
                    Some(KeyBindingsMessage::OpenConfigFile),
                    Tone::Secondary,
                    palette,
                ),
            ]
            .spacing(spacing::XS),
        );
    }
    if let Some(line) = status(dialog, lang, palette) {
        content = content.push(line);
    }

    let frame = Frame::new(
        lang.text(Msg::KeyBindingsTitle),
        content,
        DialogSize::Large,
        window,
        lang,
        palette,
    )
    .title_theme(lang.futurama_name(FuturamaName::KeyBindingsTitle))
    .on_close(KeyBindingsMessage::Close)
    .buttons(buttons(dialog, lang, palette));
    match dialog.mode() {
        Mode::Recording { .. } => frame.footer_note(lang.text(Msg::KeyBindingsRecordingNote)),
        Mode::Browsing if on_editable_row => frame.page_hints(HINTS),
        Mode::Browsing => frame,
        Mode::Clash(_) | Mode::ResetAllQuestion => frame,
    }
    .into_element()
}

/// A Git action, read only.
fn git_row<'a>(
    dialog: &KeyBindings,
    index: usize,
    shortcut: &GitShortcut,
    width: f32,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let selected = index == dialog.cursor();
    let (color, dim_color) = if selected {
        (palette.cursor_text, palette.cursor_text)
    } else {
        (palette.text, palette.dim_text)
    };
    let cell = |content: String, ink, portion: u16| {
        container(
            text(content)
                .size(font_size::ROW)
                .color(ink)
                .wrapping(Wrapping::None),
        )
        .width(Length::FillPortion(portion))
        .clip(true)
    };
    let content = row![
        cell(
            format::fit_end(&shortcut.label, width, font_size::ROW),
            color,
            ACTION_PORTION
        ),
        cell(
            lang.text(Msg::KeyBindingsGitHeading).to_owned(),
            dim_color,
            GROUP_PORTION
        ),
        container(kit::key_cap_in_row(&shortcut.keys, selected, palette))
            .width(Length::FillPortion(KEYS_PORTION))
            .clip(true),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    kit::list_row(
        content.into(),
        KeyBindingsMessage::Select {
            row: index,
            key: None,
        },
        selected,
        true,
        palette,
    )
}

fn header<'a>(lang: Language, palette: &Palette) -> Element<'a, Message> {
    let title = |msg: Msg, portion: u16| {
        container(
            text(lang.text(msg).to_owned())
                .size(font_size::COLUMN_HEADER)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        )
        .width(Length::FillPortion(portion))
        .clip(true)
    };
    row![
        title(Msg::KeyBindingsColumnAction, ACTION_PORTION),
        title(Msg::KeyBindingsColumnGroup, GROUP_PORTION),
        title(Msg::KeyBindingsColumnKeys, KEYS_PORTION),
    ]
    .spacing(spacing::M)
    .padding([0.0, spacing::CELL_PADDING_X])
    .height(size::COLUMN_HEADER)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The pixels the action column of a row has.
fn action_width(window: Size) -> f32 {
    let row_width = frame::content_width(DialogSize::Large, window)
        - 2.0 * spacing::CELL_PADDING_X
        - 2.0 * spacing::M;
    let portions = f32::from(ACTION_PORTION + GROUP_PORTION + KEYS_PORTION);
    row_width * f32::from(ACTION_PORTION) / portions
}

/// The theme name as it fits behind the label and the changed mark in
/// `width`, cut with "…", or `None` when too little of it would show. The
/// label always comes first.
fn fitted_theme_name(
    label: &str,
    theme_name: &str,
    changed_mark: Option<&str>,
    width: f32,
) -> Option<String> {
    let taken_by = |part: &str| format::estimated_width(part, font_size::ROW) + spacing::M;
    let room = width
        - format::estimated_width(label, font_size::ROW)
        - changed_mark.map_or(0.0, taken_by)
        - spacing::M;
    let fitted = format::fit_end(theme_name, room, font_size::ROW);
    (fitted.chars().count() >= MIN_THEME_NAME_CHARS).then_some(fitted)
}

fn action_row<'a>(
    dialog: &KeyBindings,
    index: usize,
    entry: &Row,
    width: f32,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let selected = index == dialog.cursor();
    let (color, dim_color) = if selected {
        (palette.cursor_text, palette.cursor_text)
    } else {
        (palette.text, palette.dim_text)
    };
    let one_line = |content: String, line_color| {
        text(content)
            .size(font_size::ROW)
            .color(line_color)
            .wrapping(Wrapping::None)
    };
    let changed_mark = (!entry.is_built_in).then(|| lang.text(Msg::KeyBindingsChanged));
    let label_room = width
        - changed_mark.map_or(0.0, |mark| {
            format::estimated_width(mark, font_size::ROW) + spacing::M
        });
    let label = format::fit_end(entry.label, label_room, font_size::ROW);
    let mut name = row![one_line(label.clone(), color)].spacing(spacing::M);
    if let Some(theme_name) = entry
        .theme_name
        .and_then(|theme_name| fitted_theme_name(&label, theme_name, changed_mark, width))
    {
        name = name.push(one_line(theme_name, dim_color));
    }
    if let Some(mark) = changed_mark {
        name = name.push(one_line(
            mark.to_owned(),
            if selected {
                palette.cursor_text
            } else {
                palette.text
            },
        ));
    }
    let content = row![
        container(name)
            .width(Length::FillPortion(ACTION_PORTION))
            .clip(true),
        container(one_line(
            lang.text(entry.group.label()).to_owned(),
            dim_color
        ))
        .width(Length::FillPortion(GROUP_PORTION))
        .clip(true),
        container(key_caps(dialog, index, entry, selected, lang, palette))
            .width(Length::FillPortion(KEYS_PORTION))
            .clip(true),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    kit::list_row(
        content.into(),
        KeyBindingsMessage::Select {
            row: index,
            key: None,
        },
        selected,
        true,
        palette,
    )
}

/// The keys of a row. On the selected row the focused one is drawn apart,
/// the slot that adds a key follows the last, and while recording the key
/// being replaced or added reads "press the new key combination".
fn key_caps<'a>(
    dialog: &KeyBindings,
    index: usize,
    entry: &Row,
    selected: bool,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let recording = selected && dialog.is_recording();
    let focused = selected.then(|| dialog.key_cursor());
    let cap = |label: &str, slot: usize| -> Element<'a, Message> {
        let drawn = if focused == Some(slot) {
            kit::key_cap_focused(label, palette)
        } else {
            kit::key_cap_in_row(label, selected, palette)
        };
        mouse_area(drawn)
            .on_press(KeyBindingsMessage::Select {
                row: index,
                key: Some(slot),
            })
            .into()
    };
    let prompt = || -> Element<'a, Message> {
        text(lang.text(Msg::KeyBindingsRecording).to_owned())
            .size(font_size::ROW)
            .color(palette.cursor_text)
            .wrapping(Wrapping::None)
            .into()
    };
    let mut caps: Vec<Element<'a, Message>> = Vec::new();
    let keys = match dialog.mode() {
        Mode::Clash(clash) if clash.action == entry.action => &clash.keys,
        _ => &entry.keys,
    };
    for (slot, binding) in keys.iter().enumerate() {
        if recording && focused == Some(slot) {
            caps.push(prompt());
        } else {
            caps.push(cap(&label_of(binding), slot));
        }
    }
    let add_slot = keys.len();
    if recording && focused.is_some_and(|slot| slot >= add_slot) {
        caps.push(prompt());
    } else if selected && add_slot < MAX_KEYS_PER_ACTION {
        caps.push(cap(ADD_CAP, add_slot));
    }
    if keys.is_empty() && !recording {
        let color = if selected {
            palette.cursor_text
        } else {
            palette.dim_text
        };
        caps.insert(
            0,
            text(lang.text(Msg::KeyBindingsNoKey).to_owned())
                .size(font_size::ROW)
                .color(color)
                .wrapping(Wrapping::None)
                .into(),
        );
    }
    WidgetRow::with_children(caps)
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// The line under the list: the clash or the question waiting for an
/// answer, or why the last edit did not happen.
fn status<'a>(
    dialog: &KeyBindings,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    match dialog.mode() {
        Mode::Clash(clash) => {
            let lines = clash.taken.iter().map(|(holder, binding)| {
                let holder_label = dialog.action_name(*holder);
                let clash_text = if clash.left_without_key.contains(holder) {
                    Msg::KeyBindingsClashLastKey
                } else {
                    Msg::KeyBindingsClash
                };
                fill_template(
                    lang.text(clash_text),
                    &[
                        ("{key}", &label_of(binding)),
                        ("{action}", holder_label),
                        ("{target}", dialog.action_name(clash.action)),
                    ],
                )
            });
            return Some(kit::warning_box(
                lines.collect::<Vec<_>>().join("\n"),
                palette,
            ));
        }
        Mode::ResetAllQuestion => {
            return Some(kit::warning_box(
                lang.text(Msg::KeyBindingsResetAllQuestion).to_owned(),
                palette,
            ));
        }
        Mode::Browsing | Mode::Recording { .. } => {}
    }
    let shown = match dialog.notice()? {
        Notice::Refused(KeyRefusal::Unnamed) => {
            lang.text(Msg::KeyBindingsRefusedUnnamed).to_owned()
        }
        Notice::Refused(KeyRefusal::NeedsModifier) => {
            lang.text(Msg::KeyBindingsRefusedNeedsModifier).to_owned()
        }
        Notice::Refused(KeyRefusal::Escape) => lang.text(Msg::KeyBindingsRefusedEscape).to_owned(),
        Notice::Refused(KeyRefusal::FixedInSearch) => {
            lang.text(Msg::KeyBindingsRefusedFixedInSearch).to_owned()
        }
        Notice::TooMany => fill_template(
            lang.text(Msg::KeyBindingsTooMany),
            &[("{count}", &MAX_KEYS_PER_ACTION.to_string())],
        ),
        Notice::AlreadyBound(binding) => fill_template(
            lang.text(Msg::KeyBindingsAlreadyBound),
            &[("{key}", &label_of(binding))],
        ),
        Notice::NotWritten(reason) => fill_template(
            lang.text(Msg::KeyBindingsNotWritten),
            &[("{reason}", reason)],
        ),
    };
    Some(kit::error_line(shown, palette))
}

fn buttons<'a>(
    dialog: &KeyBindings,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let button = |msg: Msg, message: Option<KeyBindingsMessage>| {
        kit::button(lang.text(msg), message, Tone::Secondary, palette)
    };
    let enter = |msg: Msg, message: KeyBindingsMessage| {
        kit::enter_button(lang.text(msg), Some(message), Tone::Primary, palette)
    };
    match dialog.mode() {
        Mode::Browsing => {
            let selected = dialog.selected();
            let can_reset = selected.is_some_and(|entry| !entry.is_built_in);
            let has_selection = selected.is_some();
            let reset_all = button(Msg::KeyBindingsResetAll, Some(KeyBindingsMessage::ResetAll));
            if !has_selection {
                return vec![reset_all];
            }
            vec![
                reset_all,
                button(
                    Msg::KeyBindingsReset,
                    can_reset.then_some(KeyBindingsMessage::Reset),
                ),
                button(
                    Msg::KeyBindingsAddKey,
                    Some(KeyBindingsMessage::RecordAdditional),
                ),
                kit::enter_button(
                    lang.text(Msg::KeyBindingsChangeKey),
                    Some(KeyBindingsMessage::Record),
                    Tone::Primary,
                    palette,
                ),
            ]
        }
        Mode::Recording { .. } => vec![button(
            Msg::DialogCancel,
            Some(KeyBindingsMessage::CancelRecording),
        )],
        Mode::Clash(_) => vec![
            button(Msg::DialogCancel, Some(KeyBindingsMessage::Dismiss)),
            enter(Msg::KeyBindingsTake, KeyBindingsMessage::Confirm),
        ],
        Mode::ResetAllQuestion => vec![
            button(Msg::DialogCancel, Some(KeyBindingsMessage::Dismiss)),
            enter(Msg::KeyBindingsResetAll, KeyBindingsMessage::Confirm),
        ],
    }
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
#[cfg(test)]
mod tests;
