//! The preview at the top of the Appearance page: a small copy of the window with two panels,
//! tags, tagged files, a menu, a question and the status line. It takes the colors from the
//! page, and the color the picker has open as it stands there, so a color shows its effect
//! while it is chosen.

use std::time::{Duration, UNIX_EPOCH};

use iced::widget::{column, container, responsive, row, Column as Rows, Row};
use iced::{Element, Length};

use super::*;
use ncrs_core::tags::{FileChip, ShownTags};
use ncrs_core::Column;
use ncrs_core::{EntryDetails, FileEntry, Selection};
use ncrs_ui_kit::column_header::ColumnLayout;
use ncrs_ui_kit::file_row::{
    file_row, tag_star, HermesCell, HermesContent, RowExtras, SizeProgress,
};
use ncrs_ui_kit::kit::title_tab;
use ncrs_ui_kit::layout::ROW_HEIGHT;
use ncrs_ui_kit::page_status_bar::mode_field;
use ncrs_ui_kit::popup_menu::{menu_entry_colors, menu_item};
use ncrs_ui_kit::theme::size;

/// 5 November 2026, 16:12 UTC: a fixed time, so the preview looks the same on every day.
const SAMPLE_TIME: Duration = Duration::from_secs(1_793_895_120);
/// Lines of a panel while the page is short, and while it scrolls.
const LINES_TALL: usize = 12;
const LINES_PINNED: usize = 6;
const TAB_WIDTH: f32 = 160.0;
const SIDE_WIDTH: f32 = 260.0;
/// With the date, as in the real panels; the two panels share the width equally.
const PANEL_COLUMNS: [Column; 4] = [Column::Icon, Column::Name, Column::Size, Column::Modified];
const CURSOR_LINE: usize = 2;

struct Sample {
    name: Msg,
    is_dir: bool,
    size: u64,
    tags: &'static [Msg],
    tagged: bool,
}

const fn file(name: Msg, size: u64) -> Sample {
    Sample {
        name,
        is_dir: false,
        size,
        tags: &[],
        tagged: false,
    }
}

const INVOICE_TAGS: &[Msg] = &[Msg::SettingsPreviewTagPhone, Msg::SettingsPreviewTagInvoice];
const BANK_TAGS: &[Msg] = &[Msg::SettingsPreviewTagBanking];

const LEFT: [Sample; 11] = [
    Sample {
        name: Msg::SettingsPreviewFolderInvoices,
        is_dir: true,
        size: 0,
        tags: &[],
        tagged: false,
    },
    Sample {
        tags: INVOICE_TAGS,
        ..file(Msg::SettingsPreviewFileInvoice, 1_433_600)
    },
    Sample {
        tagged: true,
        ..file(Msg::SettingsPreviewFileNotes, 2_048)
    },
    Sample {
        tagged: true,
        tags: BANK_TAGS,
        ..file(Msg::SettingsPreviewFileStatement, 317_000)
    },
    file(Msg::SettingsPreviewFilePhoto, 3_407_872),
    file(Msg::SettingsPreviewFileLease, 2_306_867),
    file(Msg::SettingsPreviewFileInsurance, 655_360),
    file(Msg::SettingsPreviewFileTax, 1_992_294),
    file(Msg::SettingsPreviewFileLetter, 286_720),
    file(Msg::SettingsPreviewFileArchive, 12_582_912),
    file(Msg::SettingsPreviewFileOffer, 98_304),
];

const RIGHT: [Sample; 11] = [
    Sample {
        name: Msg::SettingsPreviewFolderDocuments,
        is_dir: true,
        size: 0,
        tags: &[],
        tagged: false,
    },
    file(Msg::SettingsPreviewFileOffer, 98_304),
    file(Msg::SettingsPreviewFileTicket, 97_280),
    file(Msg::SettingsPreviewFilePhoto, 2_831_155),
    file(Msg::SettingsPreviewFileNotes, 4_096),
    file(Msg::SettingsPreviewFileInvoice, 194_560),
    file(Msg::SettingsPreviewFileLease, 2_306_867),
    file(Msg::SettingsPreviewFileTax, 839_680),
    file(Msg::SettingsPreviewFileInsurance, 655_360),
    file(Msg::SettingsPreviewFileLetter, 286_720),
    file(Msg::SettingsPreviewFileArchive, 230_686_720),
];

/// The page's palette with the color the open picker holds put in its role.
fn shown_palette(view: &SettingsView<'_>) -> Palette {
    let mut shown = *view.palette;
    if let Some(picker) = view.state.look.picker.as_ref() {
        if let Ok(color) = ncrs_config::palette::parse_color(picker.draft.trim()) {
            shown.set(picker.role, color);
        }
    }
    shown
}

fn entry_of(name: String, is_dir: bool, is_parent: bool, size: u64) -> FileEntry {
    FileEntry {
        name: name.clone().into(),
        path: name.into(),
        is_dir,
        is_symlink: false,
        is_parent,
        size,
        modified: Some(UNIX_EPOCH + SAMPLE_TIME),
        folder_size: None,
        details: EntryDetails::default(),
    }
}

fn chips_of(sample: &Sample, lang: Language) -> ShownTags {
    ShownTags {
        chips: sample
            .tags
            .iter()
            .map(|&tag| FileChip {
                tag: lang.text(tag).to_owned(),
                own: true,
            })
            .collect(),
        more: 0,
    }
}

fn panel_titled<'a>(
    view: &SettingsView<'a>,
    shown: &Palette,
    samples: &'static [Sample],
    lines: usize,
    active: bool,
    folder: Msg,
) -> Element<'a, Message> {
    let ink = if active { shown.text } else { shown.dim_text };
    let title = container(mono(format!("~/{}", view.lang.text(folder)), ink))
        .padding([spacing::XS, spacing::M])
        .width(Length::Fill)
        .style(theme::statusbar(shown));
    column![title, panel(view, shown, samples, lines, active)].into()
}

/// What one panel of the preview needs to draw its rows once it knows how wide it is.
struct PanelRows {
    lang: Language,
    palette: Palette,
    show_tags: bool,
    nothing: Message,
    samples: &'static [Sample],
    lines: usize,
    active: bool,
}

impl PanelRows {
    fn build<'a>(&self, panel_width: f32) -> Element<'a, Message> {
        let lang = self.lang;
        let shown = &self.palette;
        let parent = entry_of("..".to_owned(), true, true, 0);
        let entries = std::iter::once((parent, None)).chain(self.samples.iter().map(|sample| {
            (
                entry_of(
                    lang.text(sample.name).to_owned(),
                    sample.is_dir,
                    false,
                    sample.size,
                ),
                Some(sample),
            )
        }));
        let rows = entries
            .take(self.lines)
            .enumerate()
            .map(|(position, (entry, sample))| {
                let mark = Selection {
                    cursor: self.active && position == CURSOR_LINE,
                    tagged: sample.is_some_and(|shown_sample| shown_sample.tagged),
                };
                let prefix = Row::new().push(tag_star(
                    mark,
                    self.active,
                    shown,
                    ROW_HEIGHT,
                    self.nothing.clone(),
                ));
                let chips = match sample {
                    Some(tagged_sample) if self.show_tags => chips_of(tagged_sample, lang),
                    _ => ShownTags::default(),
                };
                let name_with_chips = HermesCell::new(
                    HermesContent::None,
                    None,
                    lang,
                    shown,
                    0.0,
                    chips,
                    panel_width,
                )
                .chips_only();
                let on_click = self.nothing.clone();
                file_row(
                    &entry,
                    mark,
                    self.active,
                    shown,
                    move |_| on_click.clone(),
                    prefix,
                    RowExtras {
                        columns: ColumnLayout {
                            columns: &PANEL_COLUMNS,
                            ..ColumnLayout::standard(lang)
                        },
                        special: None,
                        hermes: Some(name_with_chips),
                        compare: ncrs_ui_kit::compare_cell::CompareCell::Off,
                        hit_scope: None,
                        third_line: None,
                        has_note: false,
                        git: ncrs_ui_kit::git_mark::GitCell::default(),
                        size_progress: SizeProgress::Idle,
                    },
                )
            });
        Rows::with_children(rows).into()
    }
}

/// The rows get the width the panel has in the window, so names are cut with an ellipsis
/// where they end and the tag chips stay when they fit.
fn panel<'a>(
    view: &SettingsView<'a>,
    shown: &Palette,
    samples: &'static [Sample],
    lines: usize,
    active: bool,
) -> Element<'a, Message> {
    let rows = PanelRows {
        lang: view.lang,
        palette: *shown,
        show_tags: view.state.file_list_tags().show,
        nothing: SettingsMessage::Select(view.state.feature),
        samples,
        lines,
        active,
    };
    container(responsive(move |bounds| rows.build(bounds.width)))
        .width(Length::Fill)
        .height(Length::Fixed(lines as f32 * ROW_HEIGHT))
        .style(theme::panel(shown))
        .into()
}

fn tabs<'a>(view: &SettingsView<'a>, shown: &Palette) -> Element<'a, Message> {
    let lang = view.lang;
    let nothing = SettingsMessage::Select(view.state.feature);
    let place = |folder: Msg| format!("~/{}", lang.text(folder));
    let labels = [
        (place(Msg::SettingsPreviewFolderDocuments), true),
        (place(Msg::SettingsPreviewFolderInvoices), false),
        (lang.text(Msg::SettingsTab).to_owned(), false),
    ];
    let strip = labels.into_iter().enumerate().fold(
        Row::new().height(size::TITLE_BAR),
        |strip, (index, (label, active))| {
            strip.push(
                title_tab(
                    format!("settings-preview-tab-{index}"),
                    label,
                    active,
                    nothing.clone(),
                    None,
                )
                .width(TAB_WIDTH)
                .view(shown),
            )
        },
    );
    container(strip)
        .width(Length::Fill)
        .style(theme::statusbar(shown))
        .into()
}

fn menu<'a>(view: &SettingsView<'a>, shown: &Palette) -> Element<'a, Message> {
    let lang = view.lang;
    let nothing = SettingsMessage::Select(view.state.feature);
    let entries = [
        (Msg::ContextMenuOpen, "\u{23ce}", true, true),
        (Msg::ContextMenuRename, "\u{21e7}F6", true, false),
        (Msg::ContextMenuTrash, "F8", true, false),
        (Msg::ContextMenuExtractHere, "", false, false),
    ];
    let items = entries.into_iter().map(|(label, key, enabled, selected)| {
        let (ink, key_ink) = menu_entry_colors(shown, enabled, selected);
        menu_item(
            row![
                container(mono(lang.text(label).to_owned(), ink)).width(Length::Fill),
                mono(key.to_owned(), key_ink),
            ],
            selected,
            enabled.then(|| nothing.clone()),
            None,
            shown,
        )
    });
    container(Rows::with_children(items))
        .padding(spacing::XS)
        .width(Length::Fill)
        .style(theme::menu(shown))
        .into()
}

fn question<'a>(view: &SettingsView<'a>, shown: &Palette) -> Element<'a, Message> {
    let lang = view.lang;
    let nothing = SettingsMessage::Select(view.state.feature);
    let asked = fill_template(lang.text(Msg::SettingsPreviewQuestion), &[("{count}", "2")]);
    container(
        column![
            mono(asked, shown.text),
            row![
                kit::button(
                    lang.text(Msg::DialogCancel),
                    Some(nothing.clone()),
                    Tone::Primary,
                    shown
                ),
                kit::button(
                    lang.text(Msg::DeleteConfirmTrash),
                    Some(nothing),
                    Tone::Danger,
                    shown
                ),
            ]
            .spacing(spacing::M),
        ]
        .spacing(spacing::M),
    )
    .padding(spacing::M)
    .width(Length::Fill)
    .style(theme::dialog(shown))
    .into()
}

fn status_line<'a>(view: &SettingsView<'a>, shown: &Palette) -> Element<'a, Message> {
    let lang = view.lang;
    let copied = fill_template(
        lang.text(Msg::SettingsPreviewStatusCopied),
        &[("{count}", "3")],
    );
    let unreadable = fill_template(
        lang.text(Msg::SettingsPreviewStatusUnreadable),
        &[("{count}", "1")],
    );
    container(
        row![
            mode_field(lang.text(Msg::StatusModeLeft), shown),
            mono(
                format!("~/{}", lang.text(Msg::SettingsPreviewFolderDocuments)),
                shown.dim_text
            ),
            mono(format!("\u{2713} {copied}"), shown.success),
            mono(format!("! {unreadable}"), shown.error),
        ]
        .spacing(spacing::L)
        .align_y(iced::alignment::Vertical::Center),
    )
    .height(size::STATUS_BAR)
    .width(Length::Fill)
    .style(theme::statusbar(shown))
    .into()
}

/// The window in miniature; `pinned` shows fewer lines, for the page that scrolls under it.
pub(in crate::settings::view) fn window_preview<'a>(
    view: &SettingsView<'a>,
    pinned: bool,
) -> Element<'a, Message> {
    let shown = shown_palette(view);
    let lines = if pinned { LINES_PINNED } else { LINES_TALL };
    let panels = row![
        container(panel_titled(
            view,
            &shown,
            &LEFT,
            lines,
            true,
            Msg::SettingsPreviewFolderInvoices
        ))
        .width(Length::FillPortion(1)),
        container(panel_titled(
            view,
            &shown,
            &RIGHT,
            lines,
            false,
            Msg::SettingsPreviewFolderDocuments
        ))
        .width(Length::FillPortion(1)),
        column![menu(view, &shown), question(view, &shown)]
            .spacing(spacing::M)
            .width(SIDE_WIDTH),
    ]
    .spacing(spacing::M)
    .padding(spacing::M);
    container(column![
        tabs(view, &shown),
        container(panels).style(theme::root(&shown)),
        status_line(view, &shown),
    ])
    .style(theme::outlined(&shown))
    .into()
}
