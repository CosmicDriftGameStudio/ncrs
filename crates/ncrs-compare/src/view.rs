//! The start dialog, the compare bar and the sync dialog. Pure views over
//! [`Compare`]; what the buttons do is decided by `update`.

use iced::keyboard::{Key, Modifiers};
use iced::widget::{column, container, row};
use iced::{alignment, Element, Padding, Size};
use ncrs_core::CompareMark;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::compare_bar::{compare_bar, Tally};
use ncrs_ui_kit::compare_cell::{mark_color, mark_message};
use ncrs_ui_kit::confirm::{dialog_button, focus_ring, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{content_chars, DialogSize, Frame, KeyHints, PageHint, SPACE_BAR};
use ncrs_ui_kit::kit::{
    self, check_line, dim, error_line, paragraph, Check, Columns, ListView, Tone,
};
use ncrs_ui_kit::list_window::ListWindow;
use ncrs_ui_kit::page::question::Question;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

use crate::core::{can_delete_in, sync_plan, Direction, SyncRow};
use crate::keys::bar_key_label;
use crate::message::Message;
use crate::state::{Choice, Compare, Line, StartDialog, SyncDialog};
use crate::update::{sync_tone, COPY_ROWS, DELETE_ROWS};

/// The width of the Left and Right labels of the start dialog.
const LABEL_WIDTH: f32 = 56.0;

/// Where the note of the Content choice starts: under the label, not the box.
const NOTE_INDENT: f32 = 22.0 + spacing::CELL_PADDING_X;

/// The dialog on top, if there is one: the sync dialog before the start dialog.
pub fn dialog<'a>(
    compare: &'a Compare,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    if let Some(sync) = compare.sync.as_ref() {
        return sync_dialog(compare, sync, window, lang, palette);
    }
    let start = compare.start.as_ref()?;
    Some(start_dialog(compare, start, window, lang, palette))
}

fn tick<'a>(label: &str, on: bool, on_toggle: Message, palette: &Palette) -> Element<'a, Message> {
    row![
        kit::checkbox(check(on), Some(on_toggle), palette),
        paragraph(label.to_owned(), palette)
    ]
    .spacing(spacing::XS)
    .into()
}

fn check(on: bool) -> Check {
    if on {
        Check::On
    } else {
        Check::Off
    }
}

const CHOOSE_KEYS: &[PageHint] = &[
    PageHint {
        key: "\u{2191} \u{2193}",
        verb: Msg::SpaceKeyChoose,
    },
    TICK_KEY,
];

const SCROLL_KEY: PageHint = PageHint {
    key: "\u{2191} \u{2193}",
    verb: Msg::SpaceKeyScroll,
};

const TICK_KEY: PageHint = PageHint {
    key: SPACE_BAR,
    verb: Msg::SpaceKeyCheck,
};

/// The two buttons of a dialog, with the yellow frame on the one Enter presses, and its keys under
/// them.
fn asked<'a>(
    frame: Frame<'a, Message>,
    question: Question,
    confirm: &str,
    tone: Tone,
    keys: &'static [PageHint],
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let on_confirm = question.focus() == ConfirmFocus::Confirm;
    let cancel = ConfirmButton::new(
        lang.text(Msg::DialogCancel),
        Some(lang.text(Msg::SpaceKeyNameEscape)),
    );
    let confirm_button = ConfirmButton::new(confirm, on_confirm.then_some(kit::ENTER_KEY));
    frame
        .buttons(vec![
            focus_ring(
                dialog_button(cancel, Message::Cancel, Tone::Secondary, palette),
                !on_confirm,
                palette,
            ),
            focus_ring(
                dialog_button(confirm_button, Message::Confirm, tone, palette),
                on_confirm,
                palette,
            ),
        ])
        .on_close(Message::Cancel)
        .hints(KeyHints { tab: true })
        .tab_between_buttons()
        .under_keys(keys)
        .into_element()
}

fn start_dialog<'a>(
    compare: &Compare,
    start: &StartDialog,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let choices = compare.choices;
    let stops = compare.stops();
    let cursor = compare.list.cursor(&stops).map(|stop| stop.key);
    let path_row = |label: Msg, path: &std::path::Path| -> Element<'a, Message> {
        row![
            container(dim(lang.text(label).to_owned(), palette)).width(LABEL_WIDTH),
            paragraph(path.display().to_string(), palette),
        ]
        .into()
    };
    let choice_line = |label: Msg, choice: Choice, on: bool| {
        let line = Line::Choice(choice);
        check_line(
            lang.text(label),
            check(on),
            Some(Message::Pressed(line)),
            cursor == Some(line),
            palette,
        )
    };
    let content_note = container(dim(lang.text(Msg::CompareContentNote).to_owned(), palette))
        .padding(Padding::ZERO.left(NOTE_INDENT));
    let body = column![
        column![
            path_row(Msg::CompareLeft, &start.folders.left),
            path_row(Msg::CompareRight, &start.folders.right),
        ]
        .spacing(spacing::XS),
        column![
            dim(lang.text(Msg::CompareCriteria).to_owned(), palette),
            check_line(lang.text(Msg::ColumnName), Check::On, None, false, palette),
            choice_line(Msg::ColumnSize, Choice::Size, choices.size),
            choice_line(Msg::CompareCriterionDate, Choice::Date, choices.date),
            column![
                choice_line(
                    Msg::CompareCriterionContent,
                    Choice::Content,
                    choices.content
                ),
                content_note,
            ]
            .spacing(spacing::XS),
        ]
        .spacing(spacing::LINE_GAP),
        choice_line(
            Msg::CompareSubfolders,
            Choice::Subfolders,
            choices.subfolders
        ),
    ]
    .spacing(spacing::M);
    let frame = Frame::new(
        lang.text(Msg::ActionCompareFolders),
        body,
        DialogSize::Medium,
        window,
        lang,
        palette,
    );
    asked(
        frame,
        start.question,
        lang.text(Msg::CompareStart),
        Tone::Primary,
        CHOOSE_KEYS,
        lang,
        palette,
    )
}

/// The portions of the name, size and mark columns of a sync list.
const PORTIONS: [u16; 3] = [6, 1, 2];

/// One of the two lists of the sync dialog.
struct SyncList<'r> {
    rows: &'r [SyncRow],
    window: ListWindow,
    visible: usize,
    deletions: bool,
    /// The row under the cursor, if the cursor is in this list.
    cursor: Option<usize>,
}

fn sync_list<'a>(
    list: &SyncList<'_>,
    columns: &Columns<'_>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let deletions = list.deletions;
    let offset = list.window.offset(list.rows.len(), list.visible);
    let header = columns.header(
        &[
            lang.text(Msg::ColumnName),
            lang.text(Msg::ColumnSize),
            if deletions {
                ""
            } else {
                lang.text(Msg::ColumnCompare)
            },
        ],
        palette,
    );
    let shown_rows = list.rows.iter().enumerate().skip(offset).take(list.visible);
    let rows = shown_rows.map(|(at, shown)| {
        let file_name = shown.name.to_string_lossy();
        let (name, size, name_color) = if shown.is_dir {
            (format!("/{file_name}"), String::new(), palette.directory)
        } else {
            let size = format::size_shown(shown.size, lang);
            (file_name.into_owned(), size, palette.text)
        };
        let (mark, line) = if deletions {
            ("", Line::Deletion(at))
        } else {
            (lang.text(mark_message(shown.mark)), Line::Copy(at))
        };
        columns.list_row(
            &[
                (name.as_str(), name_color),
                (size.as_str(), palette.dim_text),
                (mark, mark_color(palette, shown.mark)),
            ],
            Message::Pressed(line),
            list.cursor == Some(at),
            palette,
        )
    });
    kit::scroll_list(
        header,
        rows.collect(),
        ListView {
            len: list.rows.len(),
            visible: list.visible,
            offset,
        },
        move |delta| Message::SyncScrolled { deletions, delta },
        palette,
    )
}

fn sync_dialog<'a>(
    compare: &'a Compare,
    sync: &SyncDialog,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let (direction, plan) = compare.plan()?;
    let folders = &compare.run.as_ref()?.folders;
    let (source, target) = (
        folders.of(direction.source()),
        folders.of(direction.target()),
    );
    let (target_text, source_text) = (target.display().to_string(), source.display().to_string());
    let columns = Columns {
        portions: &PORTIONS,
        line_chars: content_chars(DialogSize::Large, window, 0.0),
    };
    let intro = fill_template(
        lang.text(Msg::CompareSyncIntro),
        &[
            ("{count}", &plan.copies.len().to_string()),
            ("{source}", &source_text),
        ],
    );
    let cursor = compare.list.index(&compare.stops());
    let copies_shown = SyncList {
        rows: &plan.copies,
        window: sync.copy_window,
        visible: COPY_ROWS,
        deletions: false,
        cursor: (cursor < plan.copies.len()).then_some(cursor),
    };
    let mut body = column![
        dim(intro, palette),
        sync_list(&copies_shown, &columns, lang, palette),
    ]
    .spacing(spacing::M);
    let can_delete = can_delete_in(target);
    if can_delete {
        let label = match direction {
            Direction::ToRight => Msg::CompareSyncDeleteRight,
            Direction::ToLeft => Msg::CompareSyncDeleteLeft,
        };
        body = body.push(tick(
            lang.text(label),
            sync.delete,
            Message::ToggleDelete,
            palette,
        ));
    } else {
        body = body.push(dim(
            lang.text(Msg::CompareSyncDeleteUnavailable).to_owned(),
            palette,
        ));
    }
    if !plan.deletions.is_empty() {
        let heading = fill_template(
            lang.text(Msg::CompareSyncDeleteHeading),
            &[
                ("{count}", &plan.deletions.len().to_string()),
                ("{path}", &target_text),
            ],
        );
        let deletions_shown = SyncList {
            rows: &plan.deletions,
            window: sync.delete_window,
            visible: DELETE_ROWS,
            deletions: true,
            cursor: cursor.checked_sub(plan.copies.len()),
        };
        body = body.push(error_line(heading, palette)).push(sync_list(
            &deletions_shown,
            &columns,
            lang,
            palette,
        ));
    }
    let (copies, deletions) = (
        plan.copies.len().to_string(),
        plan.deletions.len().to_string(),
    );
    let words = if plan.deletions.is_empty() {
        Msg::CompareSyncCopyOnly
    } else {
        Msg::CompareSyncCopyAndDelete
    };
    let label = fill_template(
        lang.text(words),
        &[("{copies}", &copies), ("{deletions}", &deletions)],
    );
    let title = fill_template(
        lang.text(Msg::CompareSyncTitle),
        &[(
            "{path}",
            &format::ellipsize_middle(&target_text, columns.line_chars.saturating_sub(24)),
        )],
    );
    let keys: &[PageHint] = if can_delete {
        &[SCROLL_KEY, TICK_KEY]
    } else {
        &[SCROLL_KEY]
    };
    Some(asked(
        Frame::new(title, body, DialogSize::Large, window, lang, palette),
        sync.question,
        &label,
        sync_tone(&plan),
        keys,
        lang,
        palette,
    ))
}

/// The bar under the favourites bar while a comparison is running or done. `is_taken`: the user
/// bound that key to something else, which goes first, so the bar does not name it.
pub fn bar<'a>(
    compare: &Compare,
    is_taken: impl Fn(&Key, Modifiers) -> bool,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let run = compare.run.as_ref()?;
    let (tallies, left_copies, right_copies) = match run.result.as_ref() {
        Some(compared) => {
            let tally = compared.tally();
            let figures = [
                (
                    tally.only_left,
                    Msg::CompareTallyOnlyLeft,
                    CompareMark::OnlyHere,
                ),
                (
                    tally.newer_left,
                    Msg::CompareTallyNewerLeft,
                    CompareMark::NewerHere,
                ),
                (
                    tally.only_right,
                    Msg::CompareTallyOnlyRight,
                    CompareMark::OnlyHere,
                ),
                (
                    tally.newer_right,
                    Msg::CompareTallyNewerRight,
                    CompareMark::NewerHere,
                ),
                (
                    tally.different,
                    Msg::CompareTallyDifferent,
                    CompareMark::Different,
                ),
                (tally.same, Msg::CompareTallySame, CompareMark::Same),
            ];
            let shown = figures
                .into_iter()
                .filter(|(count, _, mark)| *count > 0 || *mark == CompareMark::Same)
                .map(|(count, words, mark)| Tally {
                    text: format!("{count} {}", lang.text(words)),
                    color: mark_color(palette, mark),
                });
            let copies = |direction| sync_plan(compared, direction, false).copies.len();
            (
                shown.collect(),
                copies(Direction::ToRight),
                copies(Direction::ToLeft),
            )
        }
        None => (
            vec![Tally {
                text: lang.text(Msg::CompareRunning).to_owned(),
                color: palette.dim_text,
            }],
            0,
            0,
        ),
    };
    let is_ready = compare.is_ready();
    let control = |label: &str, message: Message, enabled: bool| {
        let key = bar_key_label(&message, &is_taken);
        let sent = enabled.then_some(message);
        match key {
            Some(shortcut) => kit::key_button(label, &shortcut, sent, Tone::Secondary, palette),
            None => kit::button(label, sent, Tone::Secondary, palette),
        }
    };
    let sync_button = |label: Msg, count: usize, direction: Direction| {
        let text = fill_template(lang.text(label), &[("{count}", &count.to_string())]);
        control(&text, Message::OpenSync(direction), is_ready && count > 0)
    };
    let controls = vec![
        row![tick(
            lang.text(Msg::CompareOnlyDifferences),
            run.only_differences,
            Message::ToggleOnlyDifferences,
            palette,
        ),]
        .push(
            bar_key_label(&Message::ToggleOnlyDifferences, &is_taken)
                .map(|key| kit::key_cap(&key, palette)),
        )
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into(),
        sync_button(Msg::CompareSyncRight, left_copies, Direction::ToRight),
        sync_button(Msg::CompareSyncLeft, right_copies, Direction::ToLeft),
        control(lang.text(Msg::CompareAgain), Message::Again, is_ready),
        kit::key_button(
            lang.text(Msg::DialogDone),
            lang.text(Msg::SpaceKeyNameEscape),
            Some(Message::Done),
            Tone::Primary,
            palette,
        ),
    ];
    Some(compare_bar(
        lang.text(Msg::CompareBarTitle),
        tallies,
        controls,
        palette,
    ))
}
