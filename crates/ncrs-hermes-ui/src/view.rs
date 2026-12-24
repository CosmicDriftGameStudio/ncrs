//! What the app draws of the Hermes pages: the single pages under the
//! title bar, the keys line under them and the parts of the status
//! bar that speak for Hermes.

use std::path::{Path, PathBuf};

use iced::widget::{container, Column, Row};
use iced::{Element, Length, Size};
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{FilingModule, Phase};
use ncrs_i18n::{Language, Msg};
use ncrs_index::KindCatalog;
use ncrs_ui_kit::format::{shown_path, target_number};
use ncrs_ui_kit::setting_rows;
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::ui::Ui;

use crate::activity_page::ActivityPage;
use crate::hermes_overview::{ModuleState, OverviewFacts, Protection};
use crate::hermes_status::HermesStatus;
use crate::message::{FilingStatusMessage, HermesPage, Message};
use crate::rules_page::RulesPage;
use crate::saved_queries;
use crate::state::Hermes;
use crate::ui::{
    activity as activity_ui, automatic_ask as automatic_ask_ui, confirm_again as confirm_again_ui,
    filing_status as filing_status_ui, index_setup as index_setup_ui,
    mail_suggest as mail_suggest_ui, rules as rules_ui, sorting as sorting_ui,
    source_dialog as source_dialog_ui, suggest as suggest_ui, tags as tags_ui,
    target_dialog as target_dialog_ui,
};

/// What drawing the Hermes pages reads from the app.
#[derive(Debug, Clone, Copy)]
pub struct ViewCtx<'a> {
    pub lang: Language,
    pub palette: &'a Palette,
    pub window_size: Size,
    pub file_list_tags: &'a FileListTags,
    /// A job runs or waits.
    pub jobs_busy: bool,
    /// Bytes on disk and bytes in all, while the AI model downloads.
    pub ai_download: Option<(u64, u64)>,
    /// What a leading `~` in a typed path stands for.
    pub home: &'a Path,
    /// The models of the second text recognition are on the disk.
    pub ocr_models_present: bool,
    /// The system reads scans itself, so the text recognition that is downloaded is a second one.
    pub system_reads_scans: bool,
}

impl<'a> ViewCtx<'a> {
    pub fn ui(&self) -> Ui<'a> {
        Ui {
            lang: self.lang,
            palette: self.palette,
        }
    }
}

/// The text of the badge in the status bar, whether it is red, and what a
/// click on it sends.
#[derive(Debug, Clone, PartialEq)]
pub struct FilingBadge {
    pub text: String,
    pub failing: bool,
    pub on_press: FilingStatusMessage,
}

/// What the overview and the protection panel of the settings say about the
/// module.
pub fn overview_facts(hermes: &Hermes, ctx: &ViewCtx<'_>) -> OverviewFacts {
    let module = hermes.filing.as_ref();
    let module_state = if hermes.is_restarting() {
        ModuleState::Starting
    } else {
        module.map_or(ModuleState::Off, |running| match running.phase() {
            Phase::Dismissed if running.key_problem().is_some() => ModuleState::KeyMissing,
            phase => ModuleState::of(phase),
        })
    };
    let at_rest = !ctx.jobs_busy
        && !hermes.is_restarting()
        && !module.is_some_and(FilingModule::index_work_running);
    OverviewFacts {
        module: module_state,
        counts: hermes.filing_status.hermes_counts().copied(),
        ai_on: hermes.filing_config.hermes_on(),
        ai_status: module.map(FilingModule::ai_status).unwrap_or_default(),
        ai_download: ctx.ai_download,
        protection: Protection::of(
            module_state,
            module.and_then(FilingModule::index_encryption),
        ),
        key_problem: module.and_then(FilingModule::key_problem),
        can_encrypt: at_rest && module.is_some_and(FilingModule::can_encrypt),
        can_start_over: at_rest && module.is_some_and(FilingModule::can_start_over),
        protection_note: module.and_then(|running| running.protection_note().cloned()),
    }
}

/// The rows of one of the pages the settings window fills from here: the
/// sources and targets, the reports, the tags or the read errors.
///
/// The page for the messages `wrap` makes of its own; a click on a row sends
/// what `on_focus` makes of the row's number.
pub fn page_content<'a, M: Clone + 'a>(
    hermes: &'a Hermes,
    page: HermesPage,
    ctx: &ViewCtx<'a>,
    focus: Option<setting_rows::RowFocus>,
    wrap: impl Fn(Message) -> M + Copy + 'a,
    on_focus: impl Fn(usize, Option<M>) -> Option<M> + Copy + 'a,
) -> Element<'a, M> {
    if page == HermesPage::Activity {
        if let Some(state) = hermes.activity.as_ref() {
            return activity_content(hermes, state, ctx, focus, wrap, on_focus);
        }
    }
    if page == HermesPage::Inspection {
        return inspection_content(hermes, ctx, focus, wrap, on_focus);
    }
    let mut content = Column::new();
    let groups = page_groups(hermes, page, ctx)
        .unwrap_or_default()
        .into_iter()
        .map(|group| group.map(wrap))
        .collect();
    let sections =
        setting_rows::sections_with_focus(groups, |_| true, None, focus, on_focus, ctx.palette);
    for section in sections {
        content = content.push(section);
    }
    content.into()
}

fn inspection_facts(hermes: &Hermes, ctx: &ViewCtx<'_>) -> filing_status_ui::Facts {
    filing_status_ui::Facts {
        lang: ctx.lang,
        pdf_library_missing: hermes.pdf_library_missing.is_some(),
        ocr_models_present: ctx.ocr_models_present,
        system_reads_scans: ctx.system_reads_scans,
    }
}

fn inspection_board<'a>(hermes: &Hermes, ctx: &ViewCtx<'a>) -> filing_status_ui::Board<'a> {
    filing_status_ui::board(
        &hermes.filing_status,
        &inspection_facts(hermes, ctx),
        ctx.home,
        ctx.palette,
    )
}

/// The file of the list the cursor is on, when it is on one.
pub fn read_error_file_at<'a>(
    hermes: &Hermes,
    cursor_row: usize,
    ctx: &ViewCtx<'a>,
) -> Option<crate::read_errors::ReadErrorFile> {
    inspection_board(hermes, ctx)
        .entries
        .into_iter()
        .nth(cursor_row)
        .flatten()
}

/// The files the keys of the page act on for the cursor row: the marked ones when the cursor
/// file is one of them.
pub fn read_error_targets<'a>(
    hermes: &Hermes,
    cursor_row: usize,
    ctx: &ViewCtx<'a>,
) -> Vec<PathBuf> {
    read_error_file_at(hermes, cursor_row, ctx)
        .map(|listed| filing_status_ui::targets_of(&hermes.filing_status, &listed.file))
        .unwrap_or_default()
}

/// The read errors page: the list in groups, and the detail of the file under the cursor beside
/// it.
fn inspection_content<'a, M: Clone + 'a>(
    hermes: &'a Hermes,
    ctx: &ViewCtx<'a>,
    focus: Option<setting_rows::RowFocus>,
    wrap: impl Fn(Message) -> M + Copy + 'a,
    on_focus: impl Fn(usize, Option<M>) -> Option<M> + Copy + 'a,
) -> Element<'a, M> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let board = inspection_board(hermes, ctx);
    let entry = focus
        .and_then(|at| board.entries.get(at.row))
        .cloned()
        .flatten();
    let has_files = board.entries.iter().any(Option::is_some);
    let detail = filing_status_ui::detail(
        &hermes.filing_status,
        entry.as_ref(),
        &inspection_facts(hermes, ctx),
        ctx.home,
        palette,
    )
    .map(wrap);
    let has_summary = board.groups.len() > 1;
    let groups = board
        .groups
        .into_iter()
        .map(|group| group.map(wrap))
        .collect();
    let mut sections =
        setting_rows::sections_with_focus(groups, |_| true, None, focus, on_focus, palette)
            .into_iter();
    let mut page = Column::new().spacing(spacing::L);
    if let Some(searched) = hermes.pdf_library_missing.as_deref() {
        page = page.push(filing_status_ui::pdf_missing_notice(searched, lang, palette).map(wrap));
    }
    if has_summary {
        page = page.extend(sections.next());
    }
    let list = sections
        .fold(Column::new(), Column::push)
        .spacing(spacing::L);
    if !has_files {
        return page.push(list).into();
    }
    page.push(
        Row::new()
            .push(container(list).width(Length::Fill))
            .push(detail)
            .spacing(spacing::XXL),
    )
    .into()
}

/// The activity page: the list with its switch and filter, and the detail of the row under the
/// cursor beside it.
fn activity_content<'a, M: Clone + 'a>(
    hermes: &'a Hermes,
    state: &'a ActivityPage,
    ctx: &ViewCtx<'a>,
    focus: Option<setting_rows::RowFocus>,
    wrap: impl Fn(Message) -> M + Copy + 'a,
    on_focus: impl Fn(usize, Option<M>) -> Option<M> + Copy + 'a,
) -> Element<'a, M> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let board = activity_ui::board(
        state,
        hermes_status(hermes),
        hermes.automatic.current(),
        &hermes.filing_config,
        ctx.home,
        lang,
        palette,
    );
    let entry = focus
        .and_then(|at| board.entries.get(at.row))
        .cloned()
        .flatten();
    let detail = activity_ui::detail(
        state,
        entry.as_ref(),
        ctx.home,
        lang,
        palette,
        state.detail_focus(),
    )
    .map(wrap);
    let groups = board
        .groups
        .into_iter()
        .map(|group| group.map(wrap))
        .collect();
    let mut sections =
        setting_rows::sections_with_focus(groups, |_| true, None, focus, on_focus, palette)
            .into_iter();
    let mut list = Column::new();
    if let Some(head) = sections.next() {
        list = list.push(head);
    }
    list = list.push(activity_ui::header(state, lang, palette).map(wrap));
    list = sections.fold(list, Column::push).spacing(spacing::L);
    Row::new()
        .push(container(list).width(Length::Fill))
        .push(detail)
        .spacing(spacing::XXL)
        .into()
}

fn activity_board<'a>(hermes: &'a Hermes, ctx: &ViewCtx<'a>) -> Option<activity_ui::Board<'a>> {
    let state = hermes.activity.as_ref()?;
    Some(activity_ui::board(
        state,
        hermes_status(hermes),
        hermes.automatic.current(),
        &hermes.filing_config,
        ctx.home,
        ctx.lang,
        ctx.palette,
    ))
}

/// What the buttons of the activity detail send, in the order the keyboard walks them, for the
/// row of the list the cursor is on.
pub fn activity_detail_keys<'a>(
    hermes: &'a Hermes,
    cursor_row: usize,
    ctx: &ViewCtx<'a>,
) -> Vec<Message> {
    let (Some(state), Some(board)) = (hermes.activity.as_ref(), activity_board(hermes, ctx)) else {
        return Vec::new();
    };
    let entry = board.entries.get(cursor_row).cloned().flatten();
    activity_ui::detail_messages(state, entry.as_ref(), ctx.home, ctx.lang, ctx.palette)
}

/// The place in the list of the row of an entry, when the list shows it.
pub fn activity_entry_row<'a>(
    hermes: &'a Hermes,
    wanted: &activity_ui::Entry,
    ctx: &ViewCtx<'a>,
) -> Option<usize> {
    activity_board(hermes, ctx)?
        .entries
        .iter()
        .position(|entry| entry.as_ref() == Some(wanted))
}

/// The place in the list of the row a link asked for.
pub fn activity_revealed_row<'a>(
    hermes: &'a Hermes,
    target: crate::activity_page::Reveal,
    ctx: &ViewCtx<'a>,
) -> Option<usize> {
    use crate::activity_page::Reveal;
    activity_entry_row(
        hermes,
        &match target {
            Reveal::Question => activity_ui::Entry::RuleQuestion,
            Reveal::Run(run) => activity_ui::Entry::Run(run),
        },
        ctx,
    )
}

/// The rows of the page that answer the keyboard.
pub fn page_keys<'a>(
    hermes: &'a Hermes,
    page: HermesPage,
    ctx: &ViewCtx<'a>,
) -> Vec<setting_rows::RowKey<Message>> {
    setting_rows::keyed_rows(page_groups(hermes, page, ctx).unwrap_or_default(), |_| true)
}

fn page_groups<'a>(
    hermes: &'a Hermes,
    page: HermesPage,
    ctx: &ViewCtx<'a>,
) -> Option<Vec<setting_rows::Group<'a, Message>>> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    match page {
        HermesPage::Sorting => hermes.sorting.as_ref().map(|state| {
            sorting_ui::groups(
                state,
                hermes.rules.as_ref(),
                &hermes.filing_config,
                ctx.home,
                lang,
                palette,
            )
        }),
        HermesPage::SavedQueries => hermes.saved_queries.as_ref().map(|state| {
            let groups = saved_queries::groups(state, ctx.ui()).into_iter();
            groups
                .map(|group| group.map(Message::SavedQueries))
                .collect()
        }),
        HermesPage::Tags => hermes
            .tags
            .as_ref()
            .map(|state| tags_ui::groups(state, ctx.file_list_tags, lang, palette)),
        HermesPage::Activity => hermes.activity.as_ref().map(|state| {
            activity_ui::board(
                state,
                hermes_status(hermes),
                hermes.automatic.current(),
                &hermes.filing_config,
                ctx.home,
                lang,
                palette,
            )
            .groups
        }),
        HermesPage::Inspection => Some(inspection_board(hermes, ctx).groups),
    }
}

/// The dialogs of the pages above, to be stacked over the window; the target
/// dialog lies over the source dialog that asked for it.
pub fn dialogs<'a>(hermes: &'a Hermes, ctx: &ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let (window, lang, palette) = (ctx.window_size, ctx.lang, ctx.palette);
    [
        hermes.suggest.as_ref().map(|state| {
            let targets = &hermes.filing_config.targets;
            let target = state.target().and_then(|id| {
                let at = targets.iter().position(|listed| listed.target.id == id)?;
                let target = &targets.get(at)?.target;
                Some(suggest_ui::TargetLabel {
                    text: format!("{} {}", target_number(at, ctx.lang), target.name),
                    path: shown_path(&target.path, ctx.home),
                })
            });
            if matches!(state.subject, crate::suggest::SuggestFor::Mail) {
                let named = |id: &ncrs_index::TargetId| {
                    targets
                        .iter()
                        .position(|listed| &listed.target.id == id)
                        .and_then(|at| {
                            Some(format!(
                                "{} {}",
                                target_number(at, ctx.lang),
                                targets.get(at)?.target.name
                            ))
                        })
                        .unwrap_or_else(|| id.as_str().to_owned())
                };
                return mail_suggest_ui::dialog(state, &named, window, lang, palette);
            }
            let built_in = KindCatalog::default();
            let kinds = hermes.rules.as_ref().map_or(&built_in, RulesPage::kinds);
            suggest_ui::dialog(state, target.as_ref(), kinds, window, lang, palette)
        }),
        hermes.source_dialog.as_ref().map(|dialog| {
            source_dialog_ui::view(
                dialog,
                &hermes.filing_config,
                ctx.home,
                window,
                lang,
                palette,
            )
        }),
        hermes.target_dialog.as_ref().map(|dialog| {
            target_dialog_ui::view(
                dialog,
                &hermes.filing_config,
                ctx.home,
                window,
                lang,
                palette,
            )
        }),
        hermes
            .target_removal
            .as_ref()
            .map(|asked| target_dialog_ui::question(asked, window, lang, palette)),
        hermes.rules.as_ref().and_then(|state| {
            rules_ui::dialog(state, &hermes.filing_config, window, lang, palette)
        }),
        hermes
            .saved_queries
            .as_ref()
            .and_then(|state| saved_queries::dialog(state, ctx))
            .map(|dialog| dialog.map(Message::SavedQueries)),
        hermes
            .tags
            .as_ref()
            .and_then(|state| tags_ui::dialog(state, window, lang, palette)),
        hermes
            .tags
            .as_ref()
            .and_then(|state| tags_ui::row_menu(state, window, lang, palette)),
        hermes
            .automatic
            .current()
            .filter(|_| hermes.activity.is_none())
            .map(|ask| {
                automatic_ask_ui::question(ask, hermes.rules.as_ref(), window, lang, palette)
            }),
        hermes
            .index_setup
            .as_ref()
            .map(|setup| index_setup_ui::dialog(setup, window, lang, palette)),
        hermes
            .activity
            .as_ref()
            .and_then(|state| put_back_dialog(state, ctx)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The question before many files are processed again, which is asked over
/// the panels rather than on a page.
pub fn confirm_again_dialog<'a>(
    hermes: &Hermes,
    ctx: &ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let pending = hermes.confirm_again.front()?;
    Some(confirm_again_ui::dialog(
        pending.paths.len(),
        pending.kind,
        ctx.window_size,
        ctx.lang,
        ctx.palette,
    ))
}

pub fn hermes_status(hermes: &Hermes) -> Option<HermesStatus> {
    HermesStatus::of(
        hermes.filing_status.snapshot(),
        hermes.filing_status.waiting(),
        hermes.pdf_library_missing.is_some(),
    )
}

/// The badge of Hermes in the status bar. It opens what waits for the user,
/// and the activity page while nothing does.
pub fn filing_badge(hermes: &Hermes, lang: Language) -> Option<FilingBadge> {
    if hermes.filing_restart.is_some() {
        return Some(FilingBadge {
            text: lang.text(Msg::StatusHermesRestarting).to_owned(),
            failing: false,
            on_press: FilingStatusMessage::Open,
        });
    }
    let status = hermes_status(hermes)?;
    Some(FilingBadge {
        text: hermes
            .reading_again
            .line(lang)
            .unwrap_or_else(|| status.line(lang)),
        failing: status.is_failing(),
        on_press: if status.waiting > 0 {
            FilingStatusMessage::OpenWaiting
        } else {
            FilingStatusMessage::Open
        },
    })
}

/// What Hermes says about the file under the cursor of the active panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HermesLine {
    pub text: String,
    /// The file has an open question: the line offers its answer.
    pub is_question: bool,
    /// What Hermes does not know, in a sentence; the first thing a narrow bar drops.
    pub explanation: Option<String>,
}

pub fn hermes_line(hermes: &Hermes, cursor: Option<&Path>, lang: Language) -> Option<HermesLine> {
    if !hermes.is_active() {
        return None;
    }
    let path = cursor?;
    let text = hermes.hermes_column.status_line(path, lang)?;
    let is_question = hermes.hermes_column.is_question(path);
    Some(HermesLine {
        text,
        is_question,
        explanation: hermes
            .hermes_column
            .inquiry_explanation(path, lang)
            .filter(|_| is_question),
    })
}

/// The question before a file that stayed goes back over the one at its old place.
fn put_back_dialog<'a>(state: &ActivityPage, ctx: &ViewCtx<'a>) -> Option<Element<'a, Message>> {
    use crate::activity_page::FileFacts;
    use crate::message::ActivityMessage;
    use ncrs_filing::filing::{free_name_beside, PutBack};
    use ncrs_i18n::fill_template;
    use ncrs_ui_kit::activity_board::{put_back_chars, put_back_dialog as dialog, PutBackDialog};
    use ncrs_ui_kit::format;

    let ask = state.put_back_ask()?;
    let lang = ctx.lang;
    let facts = |message: Msg, found: &FileFacts| {
        fill_template(
            lang.text(message),
            &[
                ("{size}", &format::size_shown(found.size, lang)),
                ("{when}", &state.time_text(found.changed)),
            ],
        )
    };
    let name_of = |place: &Path| {
        place
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let folder = ask.old_place.parent().map_or_else(String::new, |parent| {
        format::ellipsize_middle(
            &format::home_relative(parent, ctx.home),
            put_back_chars(ctx.window_size),
        )
    });
    Some(dialog(
        PutBackDialog {
            name: name_of(&ask.old_place),
            folder,
            restored: facts(Msg::ActivityPutBackRestoredFacts, &ask.restored),
            existing: facts(Msg::ActivityPutBackExistingFacts, &ask.existing),
            existing_is_newer: ask.existing.changed > ask.restored.changed,
            beside_name: name_of(&free_name_beside(&ask.old_place)),
            on_cancel: Message::Activity(ActivityMessage::CancelPutBack),
            on_beside: Message::Activity(ActivityMessage::PutBack(PutBack::NextTo)),
            on_replace: Message::Activity(ActivityMessage::PutBack(PutBack::ReplaceExisting)),
            focused: 0,
        },
        lang,
        ctx.palette,
        ctx.window_size,
    ))
}
