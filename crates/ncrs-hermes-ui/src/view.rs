//! What the app draws of the Hermes pages: the pages in the settings, their dialogs, the keys
//! the status bar names and the parts of it that speak for Hermes.

use std::path::Path;

use iced::widget::{container, Column, Row};
use iced::{Element, Length, Size};
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{FilingModule, Phase};
use ncrs_i18n::{Language, Msg};
use ncrs_index::KindCatalog;
use ncrs_ui_kit::format::{copy_key_label, menu_key_label, shown_path, target_number};
use ncrs_ui_kit::page::list_model::StopKind;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page::view::row_menu_layer;
use ncrs_ui_kit::setting_rows::RowFocus;
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::ui::Ui;

use crate::activity_page::ActivityPage;
use crate::hermes_overview::{ModuleState, OverviewFacts, Protection};
use crate::hermes_status::HermesStatus;
use crate::keys::list_keys;
use crate::message::{ActivityMessage, FilingStatusMessage, HermesPage, Message};
use crate::page_list::{self, heard, Board, BoardLine, Line};
use crate::question;
use crate::read_errors::ReadErrorFile;
use crate::rules_page::RulesPage;
use crate::saved_queries;
use crate::sorting_page::SortingMessage;
use crate::state::Hermes;
use crate::tags_page::TagsPage;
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

/// One of the pages the settings window fills from here. Without the keys no row carries the
/// cursor and a page with a detail pane shows it empty.
pub fn page_content<'a>(
    hermes: &'a Hermes,
    page: HermesPage,
    ctx: &ViewCtx<'a>,
    has_keys: bool,
) -> Element<'a, Message> {
    let board = board_of(hermes, page, ctx).unwrap_or_default();
    let at = hermes.list.list().index(&board.stops());
    let under_cursor = board.lines.get(at).filter(|_| has_keys);
    let focus = under_cursor.map(|line| RowFocus {
        row: at,
        open: None,
        button: line.button,
    });
    let line = under_cursor.map(|line| line.stop.key.clone());
    let groups = board.groups.len();
    let sections = page_list::draw(board, focus, ctx.palette).into_iter();
    match (page, hermes.activity.as_ref()) {
        (HermesPage::Inspection, _) => {
            inspection_content(hermes, ctx, line.as_ref(), sections, groups > 1)
        }
        (HermesPage::Activity, Some(state)) => {
            activity_content(hermes, state, ctx, line.as_ref(), sections)
        }
        _ => Column::with_children(sections).into(),
    }
}

/// The rows of the page that is open and what the keys do on them.
pub fn board<'a>(hermes: &'a Hermes, ctx: &ViewCtx<'a>) -> Option<Board<'a>> {
    board_of(hermes, hermes.open_page()?, ctx)
}

fn board_of<'a>(hermes: &'a Hermes, page: HermesPage, ctx: &ViewCtx<'a>) -> Option<Board<'a>> {
    let (list, lang, palette) = (&hermes.list, ctx.lang, ctx.palette);
    match page {
        HermesPage::Sorting => hermes.sorting.as_ref().map(|state| {
            let rules = (hermes.rules.as_ref(), list);
            let filing = &hermes.filing_config;
            sorting_ui::board(
                (state, question::focus(hermes)),
                rules,
                filing,
                ctx.home,
                lang,
                palette,
            )
        }),
        HermesPage::SavedQueries => {
            let state = hermes.saved_queries.as_ref()?;
            Some(saved_queries::board(state, ctx.ui()))
        }
        HermesPage::Tags => {
            let state = hermes.tags.as_ref()?;
            let setting = ctx.file_list_tags;
            Some(tags_ui::board(state, list, setting, lang, palette))
        }
        HermesPage::Activity => hermes.activity.as_ref().map(|state| {
            let ask = hermes.automatic.current();
            activity_ui::board(
                state,
                list,
                hermes_status(hermes),
                ask.map(|pending| (pending, question::focus(hermes))),
                &hermes.filing_config,
                ctx,
            )
        }),
        HermesPage::Inspection => Some(filing_status_ui::board(
            &hermes.filing_status,
            list,
            &inspection_facts(hermes, ctx),
            ctx.home,
            palette,
        )),
    }
}

/// Whether the keyboard has a line to stand on.
pub fn has_lines(hermes: &Hermes, ctx: &ViewCtx<'_>) -> bool {
    board(hermes, ctx).is_some_and(|board| !board.lines.is_empty())
}

/// The menu at its row, as a layer over the page.
pub fn row_menu<'a>(hermes: &'a Hermes, ctx: &ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let list = &hermes.list;
    row_menu_layer(list, heard, ctx.window_size, ctx.lang, ctx.palette)
}

/// What Enter does on the line; a pane without a button to press takes no keys.
pub fn enter_of<'l>(
    hermes: &Hermes,
    line: &'l BoardLine,
    ctx: &ViewCtx<'_>,
) -> Option<&'l Message> {
    let enter = line.enter.as_ref()?;
    let goes_to_pane = *enter == Message::Activity(ActivityMessage::FocusDetail);
    let has_work = !goes_to_pane || !detail_messages(hermes, &line.stop.key, ctx).is_empty();
    has_work.then_some(enter)
}

/// The keys that do something where the cursor stands, for the status bar.
pub fn status_keys(hermes: &Hermes, ctx: &ViewCtx<'_>) -> Vec<KeyHint> {
    let lang = ctx.lang;
    let Some(keys) = list_keys(hermes) else {
        return Vec::new();
    };
    if let Some(hints) = keys_over_the_list(keys.mode, None, lang) {
        return hints;
    }
    let escape = lang.text(Msg::SpaceKeyNameEscape);
    let activity = hermes.activity.as_ref();
    if activity.is_some_and(|page| page.detail_focus().is_some()) {
        return named(vec![
            ("\u{2191}\u{2193}", Msg::SpaceKeyNextButton),
            (ncrs_ui_kit::kit::ENTER_KEY, Msg::SpaceKeyFocusedButton),
            (escape, Msg::SettingsKeyHandleBack),
        ]);
    }
    let board = board(hermes, ctx).unwrap_or_default();
    let under_cursor = board.lines.get(hermes.list.list().index(&board.stops()));
    let line_key = under_cursor.map(|line| &line.stop.key);
    let mut hints = Vec::new();
    if board.lines.len() > 1 {
        hints.push(("\u{2191}\u{2193}", Msg::SpaceKeyChoose));
    }
    let toggles = under_cursor.is_some_and(|line| {
        let has_box = matches!(
            line.stop.kind,
            StopKind::Row {
                starts_marked: Some(_),
                ..
            }
        );
        let marks_group = matches!(line.stop.key, Line::ErrorGroup(_) | Line::TagGroup(_));
        line.space.is_some() || has_box || marks_group
    });
    if toggles {
        hints.push((lang.text(Msg::SpaceKeyNameSpace), Msg::SpaceKeyToggle));
    }
    // A filter draws every group open, and nothing folds.
    let folds = hermes.list.filter().trim().is_empty();
    if folds && board.lines.iter().any(|line| !line.stop.is_row()) {
        hints.push(("\u{2190}/\u{2192}", Msg::SpaceKeyFold));
    }
    let enter = under_cursor.and_then(|line| Some((&line.stop.key, enter_of(hermes, line, ctx)?)));
    if let Some((key, message)) = enter {
        hints.push((ncrs_ui_kit::kit::ENTER_KEY, enter_does(key, message)));
    }
    if keys.page == HermesPage::Inspection {
        let read_error = line_key.and_then(|key| error_file_at(hermes, key));
        if read_error
            .as_ref()
            .is_some_and(|file| file.group.retry_helps())
        {
            hints.push(("R", Msg::ReadErrorsKeyAgain));
        }
        if board.lines.iter().any(|line| !line.stop.is_row()) {
            hints.push(("\u{21e7}\u{2192}", Msg::ReadErrorsKeyAll));
        }
        if read_error.is_some_and(|file| file.message.is_some()) {
            hints.push((copy_key_label(), Msg::ReadErrorsKeyCopy));
        }
    }
    if matches!(keys.page, HermesPage::Activity | HermesPage::Tags) {
        hints.push(("/", Msg::SpaceKeySearch));
    }
    if under_cursor.is_some_and(|line| !line.menu.is_empty()) {
        hints.push((menu_key_label(), Msg::ReposKeyMenu));
    }
    let tags = hermes.tags.as_ref();
    let has_problem = tags.is_some_and(|page| page.problem().is_some());
    let goes_back = if tags.is_some_and(TagsPage::shows_in_use) {
        Msg::TagsKeyInUseClose
    } else if hermes.list.filter().is_empty() && !has_problem {
        Msg::SettingsKeyHandleBack
    } else {
        Msg::SpaceKeyBack
    };
    hints.push((lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea));
    hints.push((escape, goes_back));
    named(hints)
}

/// The word for Enter: what the button it presses does, else what is usual on such a line.
fn enter_does(line: &Line, enter: &Message) -> Msg {
    match (enter, line) {
        (Message::FilingStatus(FilingStatusMessage::ErrorMailActivated(_)), _) => {
            Msg::FilingStatusShowMail
        }
        (Message::Sorting(SortingMessage::OpenQuestions(_)), _) => Msg::SortingShowPlan,
        (Message::Sorting(SortingMessage::RepickSource(_)), _) => Msg::SortingRepickFolder,
        (_, Line::ErrorFile(_)) => Msg::ReadErrorsKeyShow,
        (_, Line::Report(_) | Line::Rule(_) | Line::Source(_) | Line::MailSource { .. }) => {
            Msg::PageKeyEdit
        }
        (_, Line::TagInUse(_)) => Msg::TagsKeyInUseOpen,
        (_, Line::Tag(..) | Line::TagSwitch) => Msg::SpaceKeyToggle,
        (_, Line::ErrorSummary) => Msg::ReadErrorsKeyAgain,
        (_, Line::FiledRun(_)) => Msg::SettingsHermesHistoryUndo,
        _ => Msg::MonitorHintKeyOpen,
    }
}

fn named(hints: Vec<(&str, Msg)>) -> Vec<KeyHint> {
    let owned = hints.into_iter().map(|(key, does)| (key.to_owned(), does));
    owned.collect()
}

fn inspection_facts(hermes: &Hermes, ctx: &ViewCtx<'_>) -> filing_status_ui::Facts {
    filing_status_ui::Facts {
        lang: ctx.lang,
        pdf_library_missing: hermes.pdf_library_missing.is_some(),
        ocr_models_present: ctx.ocr_models_present,
        system_reads_scans: ctx.system_reads_scans,
    }
}

/// The file of the read errors a line stands for.
pub fn error_file_at(hermes: &Hermes, line: &Line) -> Option<ReadErrorFile> {
    let Line::ErrorFile(path) = line else {
        return None;
    };
    let files = hermes.filing_status.read_error_files();
    files.into_iter().find(|listed| listed.file == *path)
}

/// The read errors page: the list in groups, and the detail of the file under the cursor beside
/// it.
fn inspection_content<'a>(
    hermes: &'a Hermes,
    ctx: &ViewCtx<'a>,
    line: Option<&Line>,
    mut sections: impl Iterator<Item = Element<'a, Message>>,
    has_summary: bool,
) -> Element<'a, Message> {
    let mut page = Column::new().spacing(spacing::L);
    if let Some(searched) = hermes.pdf_library_missing.as_deref() {
        let notice = filing_status_ui::pdf_missing_notice(searched, ctx.lang, ctx.palette);
        page = page.push(notice);
    }
    if has_summary {
        page = page.extend(sections.next());
    }
    let list = Column::with_children(sections).spacing(spacing::L);
    if hermes.filing_status.read_error_files().is_empty() {
        return page.push(list).into();
    }
    let detail = filing_status_ui::detail(
        (&hermes.filing_status, &hermes.list),
        line.and_then(|shown| error_file_at(hermes, shown)).as_ref(),
        &inspection_facts(hermes, ctx),
        ctx.home,
        ctx.palette,
    );
    page.push(beside(list, detail)).into()
}

/// The activity page: the list with its switch and filter, and the detail of the row under the
/// cursor beside it.
fn activity_content<'a>(
    hermes: &'a Hermes,
    state: &'a ActivityPage,
    ctx: &ViewCtx<'a>,
    line: Option<&Line>,
    mut sections: impl Iterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let answer = Some(question::focus(hermes));
    let pane = state.detail_focus();
    let detail = activity_ui::detail(state, line, ctx.home, lang, palette, pane, answer);
    let list = Column::new()
        .extend(sections.next())
        .push(activity_ui::header(
            state,
            hermes.list.filter(),
            lang,
            palette,
        ))
        .extend(sections)
        .spacing(spacing::L);
    beside(list, detail)
}

fn beside<'a>(list: Column<'a, Message>, detail: Element<'a, Message>) -> Element<'a, Message> {
    Row::new()
        .push(container(list).width(Length::Fill))
        .push(detail)
        .spacing(spacing::XXL)
        .into()
}

/// What the buttons of the activity pane send for a line, in the order the keyboard walks them.
pub fn detail_messages(hermes: &Hermes, line: &Line, ctx: &ViewCtx<'_>) -> Vec<Message> {
    hermes.activity.as_ref().map_or_else(Vec::new, |state| {
        activity_ui::detail_messages(state, Some(line), ctx.home, ctx.lang, ctx.palette)
    })
}

/// The dialogs of the pages above, to be stacked over the window; the target
/// dialog lies over the source dialog that asked for it.
pub fn dialogs<'a>(hermes: &'a Hermes, ctx: &ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let (window, lang, palette) = (ctx.window_size, ctx.lang, ctx.palette);
    let focus = question::focus(hermes);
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
            .map(|asked| target_dialog_ui::question(asked, focus, window, lang, palette)),
        hermes.rules.as_ref().and_then(|state| {
            rules_ui::dialog(state, &hermes.filing_config, focus, window, lang, palette)
        }),
        hermes
            .saved_queries
            .as_ref()
            .and_then(|state| saved_queries::dialog(state, focus, ctx)),
        hermes
            .tags
            .as_ref()
            .and_then(|state| tags_ui::dialog(state, focus, window, lang, palette)),
        hermes
            .automatic
            .current()
            .filter(|_| hermes.activity.is_none())
            .map(|ask| {
                automatic_ask_ui::dialog(ask, hermes.rules.as_ref(), focus, window, lang, palette)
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
        question::focus(hermes),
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
            focused: ask.focused,
        },
        lang,
        ctx.palette,
        ctx.window_size,
    ))
}
