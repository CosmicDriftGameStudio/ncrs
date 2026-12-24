mod accounts_detail;
mod accounts_page;
mod accounts_table;
mod ai_page;
mod columns_page;
mod favourites_page;
mod font_rows;
mod full_version_page;
mod git_page;
mod groups;
mod index_page;
mod index_setup_page;
mod look_page;
mod notes_page;
mod page;
mod preview;
mod rows;
mod space_page;
mod status_bar;
mod system_page;
mod type_rows;
mod usage_page;

use accounts_page::accounts_groups;
use ai_page::ai_groups;
use columns_page::columns_groups;
use favourites_page::favourites_groups;
use full_version_page::full_version_groups;
use git_page::git_groups;
use groups::*;
use index_page::index_groups;
pub use index_setup_page::has_no_index;
pub use look_page::reset_question_text;
use look_page::{look_groups, look_pinned, missing_theme_roles};
use notes_page::notes_groups;
pub use page::focus_facts;
use page::*;
use rows::{listed, untitled};
use space_page::space_groups;
pub use space_page::{space_list_target, space_without, ListTarget};
pub use status_bar::status_bar;
use system_page::system_groups;
use type_rows::by_type_group;
use usage_page::usage_sections;

use crate::settings::*;

use std::path::Path;

use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{container, row, scrollable, sensor, text, Column};
use iced::{Color, Element, Length, Size};

use crate::facts::{DocumentsFacts, FavouritesFacts, ReposScanFacts};
use crate::message::{SettingChange, SettingField, SettingsMessage};
use ncrs_config::config::{AiEndpointProblem, Filing, ProgramLineProblem, ServerEntry};
use ncrs_config::{SettingsFeature, SettingsGroup};
use ncrs_i18n::fill_template;
use ncrs_i18n::{FuturamaName, Language, Msg};
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::frame::{SCROLLBAR_MARGIN, SCROLLBAR_WIDTH};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::layout::{SETTINGS_PAGE_MAX_WIDTH, SETTINGS_WIDE_PAGE_MAX_WIDTH};
use ncrs_ui_kit::page::status_keys::KeyHint;
use ncrs_ui_kit::page_status_bar::{
    page_status_bar_with_trouble, DiskWarning, PageStatusBar, PageStatusLine,
};
use ncrs_ui_kit::row_scroll::{focused_row_into_view, SETTINGS_SCROLL_ID};
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::panes::Split;

type Message = SettingsMessage;
use ncrs_ui_kit::palette::{Palette, ThemePreset};

/// How the index of filing is protected: the state, what it means, and the
/// buttons that change it. The app words it; a button sends its position.
#[derive(Debug, Clone, PartialEq)]
pub struct ProtectionPanel {
    pub state: String,
    pub good: bool,
    pub locked: bool,
    pub sentence: String,
    pub failure: Option<String>,
    pub buttons: Vec<ProtectionButton>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectionButton {
    pub label: Msg,
    pub enabled: bool,
    pub primary: bool,
}

/// Everything the tab shows that does not live in [`SettingsState`].
#[derive(Debug)]
pub struct SettingsView<'a> {
    pub state: &'a SettingsState,
    pub preset: ThemePreset,
    pub vscode_theme: Option<&'a str>,
    pub filing: &'a Filing,
    /// The saved SFTP servers.
    pub servers: &'a [ServerEntry],
    /// How the index of filing is protected, while filing has a module.
    pub protection: Option<ProtectionPanel>,
    /// What the Index and AI pages show that the config does not say.
    pub facts: DocumentsFacts,
    /// The folders of the Favourites page.
    pub favourites: FavouritesFacts,
    /// The last search of the Repos tab, for the Git page.
    pub repos_scan: ReposScanFacts,
    pub home: &'a Path,
    /// How many actions have keys other than their built-in ones.
    pub keys_changed: usize,
    /// Whether the Updates page is in the list; the App Store build makes no
    /// request and leaves it out.
    pub updates_listed: bool,
    /// What the App Store build allows; the Full version page is listed only
    /// while it is not `Unrestricted`.
    pub entitlement: ncrs_store::Entitlement,
    /// The price of the full version as the App Store shows it, once known.
    pub full_price: Option<&'a str>,
    pub lang: Language,
    pub palette: &'a Palette,
    pub window_width: f32,
    /// The saved width of the list of pages.
    pub nav_width: Option<u16>,
}

type SettingRow<'a> = ncrs_ui_kit::setting_rows::SettingRow<'a, Message>;
type Group<'a> = ncrs_ui_kit::setting_rows::Group<'a, Message>;

fn change(setting: SettingChange) -> Message {
    SettingsMessage::Change(setting)
}

/// A text field of the tab: typing keeps a draft, Enter checks and writes it.
fn setting_field<'a>(
    field: SettingField,
    id: &'static str,
    placeholder: &str,
    typing: bool,
    view: &SettingsView<'_>,
) -> Element<'a, Message> {
    let on_input = typing.then_some(move |text| SettingsMessage::Edit { field, text });
    kit::mono_text_field(
        placeholder,
        &view.state.field_text(field),
        id,
        on_input,
        SettingsMessage::Submit(field),
        view.palette,
    )
}

fn problem_text(problem: &FieldProblem, lang: Language) -> String {
    let message = match problem {
        FieldProblem::Program(ProgramLineProblem::NoProgram | ProgramLineProblem::EmptyProgram) => {
            Msg::SettingsProblemProgramEmpty
        }
        FieldProblem::Program(ProgramLineProblem::Nul) => Msg::SettingsProblemProgramNul,
        FieldProblem::Program(ProgramLineProblem::RelativePath) => {
            Msg::SettingsProblemProgramRelative
        }
        FieldProblem::Program(ProgramLineProblem::UnclosedQuote) => {
            Msg::SettingsProblemUnclosedQuote
        }
        FieldProblem::OnlyApps => Msg::SettingsProblemOnlyApps,
        FieldProblem::PathNotText => Msg::SettingsProblemPathNotText,
        FieldProblem::Color => Msg::SettingsProblemColor,
        FieldProblem::Endpoint(AiEndpointProblem::Unusable(reason)) => {
            return fill_template(
                lang.text(Msg::SettingsProblemEndpoint),
                &[("{reason}", reason)],
            );
        }
        FieldProblem::Endpoint(AiEndpointProblem::PlainHttpFar) => {
            Msg::SettingsProblemEndpointNotLocal
        }
        FieldProblem::Needed => Msg::SettingsProblemNeeded,
        FieldProblem::NoExtension => Msg::SettingsByTypeProblemNoExtension,
        FieldProblem::NoProgram => Msg::SettingsByTypeProblemNoProgram,
        FieldProblem::NotAnIban => Msg::SettingsProblemIban,
        FieldProblem::WarnFromRange => Msg::SettingsProblemWarnRange,
        FieldProblem::Write(failure) => return failure.clone(),
    };
    lang.text(message).to_owned()
}

fn field_problem(field: SettingField, view: &SettingsView<'_>) -> Option<String> {
    view.state
        .problems
        .get(&field)
        .map(|problem| problem_text(problem, view.lang))
}

fn feature_label(feature: SettingsFeature) -> Msg {
    match feature {
        SettingsFeature::Look => Msg::SettingsFeatureLook,
        SettingsFeature::Language => Msg::SettingsFeatureLanguage,
        SettingsFeature::Programs => Msg::SettingsFeaturePrograms,
        SettingsFeature::Keys => Msg::SettingsFeatureKeys,
        SettingsFeature::Servers => Msg::SettingsFeatureServers,
        SettingsFeature::Columns => Msg::SettingsFeatureColumns,
        SettingsFeature::Favourites => Msg::SettingsFeatureFavourites,
        SettingsFeature::Notes => Msg::SettingsFeatureNotes,
        SettingsFeature::Git => Msg::SettingsFeatureGit,
        SettingsFeature::Space => Msg::SettingsSpaceTitle,
        SettingsFeature::System => Msg::SettingsFeatureSystem,
        SettingsFeature::Updates => Msg::SettingsFeatureUpdates,
        SettingsFeature::FullVersion => Msg::SettingsFeatureFullVersion,
        SettingsFeature::Index => Msg::SettingsFeatureIndex,
        SettingsFeature::Ai => Msg::SettingsFeatureAi,
        SettingsFeature::Hermes => Msg::SettingsFeatureHermesSorting,
        SettingsFeature::Tags => Msg::SettingsFeatureTags,
        SettingsFeature::Reports => Msg::SettingsFeatureReports,
        SettingsFeature::ReadErrors => Msg::SettingsFeatureReadErrors,
        SettingsFeature::Activity => Msg::SettingsFeatureActivity,
        SettingsFeature::Usage => Msg::SettingsFeatureUsage,
    }
}

fn feature_theme_name(feature: SettingsFeature) -> Option<FuturamaName> {
    match feature {
        SettingsFeature::Hermes => Some(FuturamaName::GroupHermes),
        SettingsFeature::Ai
        | SettingsFeature::Look
        | SettingsFeature::Language
        | SettingsFeature::Programs
        | SettingsFeature::Keys
        | SettingsFeature::Servers
        | SettingsFeature::Columns
        | SettingsFeature::Favourites
        | SettingsFeature::Notes
        | SettingsFeature::Git
        | SettingsFeature::Space
        | SettingsFeature::System
        | SettingsFeature::Updates
        | SettingsFeature::FullVersion
        | SettingsFeature::Index
        | SettingsFeature::Tags
        | SettingsFeature::Reports
        | SettingsFeature::ReadErrors
        | SettingsFeature::Activity
        | SettingsFeature::Usage => None,
    }
}

fn group_label(group: SettingsGroup) -> Msg {
    match group {
        SettingsGroup::General => Msg::SettingsGroupGeneral,
        SettingsGroup::Files => Msg::SettingsGroupFiles,
        SettingsGroup::Documents => Msg::SettingsGroupDocuments,
        SettingsGroup::Hermes => Msg::SettingsGroupHermes,
    }
}

fn feature_intro(feature: SettingsFeature) -> Option<Msg> {
    match feature {
        SettingsFeature::Look => Some(Msg::SettingsFeatureLookIntro),
        SettingsFeature::Language => Some(Msg::SettingsFeatureLanguageIntro),
        SettingsFeature::Programs => Some(Msg::SettingsFeatureProgramsIntro),
        SettingsFeature::Keys => Some(Msg::SettingsFeatureKeysIntro),
        SettingsFeature::Servers => Some(Msg::SettingsFeatureServersIntro),
        SettingsFeature::Columns => Some(Msg::SettingsFeatureColumnsIntro),
        SettingsFeature::Favourites => Some(Msg::SettingsFeatureFavouritesIntro),
        SettingsFeature::Notes => Some(Msg::SettingsFeatureNotesIntro),
        SettingsFeature::Git => Some(Msg::SettingsFeatureGitIntro),
        SettingsFeature::Space => Some(Msg::SettingsSpaceIntro),
        SettingsFeature::System => Some(Msg::SettingsFeatureSystemIntro),
        SettingsFeature::Updates => Some(Msg::SettingsFeatureUpdatesIntro),
        SettingsFeature::FullVersion => Some(Msg::SettingsFeatureFullVersionIntro),
        SettingsFeature::Index => Some(Msg::SettingsFeatureIndexIntro),
        SettingsFeature::Ai => Some(Msg::SettingsFeatureAiIntro),
        SettingsFeature::Hermes => Some(Msg::SortingIntro),
        SettingsFeature::Tags => Some(Msg::SettingsFeatureTagsIntro),
        SettingsFeature::Reports => Some(Msg::SettingsFeatureReportsIntro),
        SettingsFeature::ReadErrors => Some(Msg::SettingsFeatureReadErrorsIntro),
        SettingsFeature::Activity => None,
        SettingsFeature::Usage => Some(Msg::SettingsFeatureUsageIntro),
    }
}

/// Where the page's values live in the config file; the pages the app fills
/// show data that is not in it.
fn feature_config_place(feature: SettingsFeature) -> Option<&'static str> {
    match feature {
        SettingsFeature::Look => Some(THEME_SECTION),
        SettingsFeature::Language => Some(LANGUAGE_KEY),
        SettingsFeature::Programs => Some(OPEN_SECTION),
        SettingsFeature::Keys => Some(KEYS_SECTION),
        SettingsFeature::Servers => Some(ACCOUNTS_SECTION),
        SettingsFeature::Columns => Some(COLUMNS_SECTION),
        SettingsFeature::Favourites => None,
        SettingsFeature::Notes => Some(NOTES_SECTION),
        SettingsFeature::Git => Some(REPOS_SECTION),
        SettingsFeature::Space => None,
        SettingsFeature::System => Some(SYSTEM_SECTION),
        SettingsFeature::Index => Some(FILING_SECTION),
        SettingsFeature::Ai => Some(AI_PAGE_SECTIONS),
        SettingsFeature::Hermes => Some(FILING_SECTION),
        SettingsFeature::Tags
        | SettingsFeature::Reports
        | SettingsFeature::ReadErrors
        | SettingsFeature::Activity
        | SettingsFeature::Updates
        | SettingsFeature::FullVersion
        | SettingsFeature::Usage => None,
    }
}

fn preset_label(preset: ThemePreset) -> Msg {
    match preset {
        ThemePreset::Cosmic => Msg::SettingsPresetCosmic,
        ThemePreset::Teal => Msg::SettingsPresetTeal,
        ThemePreset::Classic => Msg::SettingsPresetClassic,
        ThemePreset::Dracula => Msg::SettingsPresetDracula,
    }
}

fn mono<'a>(content: String, color: Color) -> Element<'a, Message> {
    text(content)
        .size(font_size::FILE)
        .font(ncrs_ui_kit::APP_FONT)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

use ncrs_ui_kit::setting_rows::{
    button_row, pressable, simple_row, status_text, with_button, wrapped_value_text, RowButton,
    RowKey,
};

/// Left and Right step through `messages`, one per value, and stop at the ends.
fn choice_key(messages: Vec<Message>, selected: usize) -> Option<RowKey<Message>> {
    let last = messages.len().saturating_sub(1);
    let at = |index: usize| messages.get(index.min(last)).cloned();
    Some(RowKey::Choice {
        previous: at(selected.saturating_sub(1))?,
        next: at(selected + 1)?,
    })
}

/// The keyboard on a dropdown that offers `items`.
fn dropdown_key(
    items: &[ncrs_ui_kit::hermes_kit::MenuItem<Message>],
    selected: usize,
) -> RowKey<Message> {
    RowKey::Dropdown {
        labels: items.iter().map(|item| item.label.clone()).collect(),
        choices: items.iter().map(|item| item.message.clone()).collect(),
        selected,
    }
}

fn groups_of<'a>(feature: SettingsFeature, view: &SettingsView<'a>) -> Vec<Group<'a>> {
    match feature {
        SettingsFeature::Look => look_groups(view),
        SettingsFeature::Language => language_groups(view),
        SettingsFeature::Programs => programs_groups(view),
        SettingsFeature::Keys => keys_groups(view),
        SettingsFeature::Servers => accounts_groups(view),
        SettingsFeature::Columns => columns_groups(view),
        SettingsFeature::Favourites => favourites_groups(view),
        SettingsFeature::Notes => notes_groups(view),
        SettingsFeature::Git => git_groups(view),
        SettingsFeature::Space => space_groups(view),
        SettingsFeature::System => system_groups(view),
        SettingsFeature::FullVersion => full_version_groups(view),
        SettingsFeature::Index => index_groups(view),
        SettingsFeature::Ai => ai_groups(view),
        SettingsFeature::Hermes
        | SettingsFeature::Tags
        | SettingsFeature::Reports
        | SettingsFeature::ReadErrors
        | SettingsFeature::Activity
        | SettingsFeature::Updates
        | SettingsFeature::Usage => Vec::new(),
    }
}

fn contains_query(haystack: &str, query: &str) -> bool {
    haystack.to_lowercase().contains(query)
}

/// Whether `feature` is in the list for `query`: its own name, or the name of
/// any of its groups or settings, matches.
fn feature_matches(feature: SettingsFeature, query: &str, view: &SettingsView<'_>) -> bool {
    if query.is_empty() || feature_name_matches(feature, query, view.lang) {
        return true;
    }
    groups_of(feature, view).iter().any(|group| {
        contains_query(&group.title, query)
            || group.rows.iter().any(|setting| row_matches(setting, query))
    })
}

/// The page's label, its theme name or the title of one of its groups that the
/// app fills contains the query (lower case).
fn feature_name_matches(feature: SettingsFeature, query: &str, lang: Language) -> bool {
    contains_query(lang.text(feature_label(feature)), query)
        || feature_theme_name(feature)
            .and_then(|name| lang.futurama_name(name))
            .is_some_and(|name| contains_query(name, query))
        || feature == SettingsFeature::Hermes
            && [Msg::SortingSourcesTitle, Msg::SortingTargetsTitle]
                .into_iter()
                .any(|title| contains_query(lang.text(title), query))
}

fn row_matches(setting: &SettingRow<'_>, query: &str) -> bool {
    contains_query(&setting.label, query)
        || setting
            .theme_name
            .iter()
            .chain(&setting.config_key)
            .chain(&setting.search_key)
            .any(|name| contains_query(name, query))
}

pub use ncrs_config::SettingsTarget;

/// Every page and every row of every page, from the same rows the tab's search
/// goes through.
pub fn search_targets(view: &SettingsView<'_>) -> Vec<SettingsTarget> {
    let lang = view.lang;
    let mut targets = Vec::new();
    for feature in SettingsFeature::ALL
        .into_iter()
        .filter(|&feature| is_listed(feature, view))
    {
        let page = lang.text(feature_label(feature));
        targets.push(SettingsTarget {
            feature,
            row: None,
            label: fill_template(
                lang.text(Msg::CommandPaletteSettingsPage),
                &[("{page}", page)],
            ),
            theme_name: feature_theme_name(feature)
                .and_then(|name| lang.futurama_name(name))
                .map(str::to_owned),
        });
        let rows = groups_of(feature, view)
            .into_iter()
            .flat_map(|group| group.rows);
        targets.extend(
            rows.filter(|setting| setting.in_command_list)
                .map(|setting| SettingsTarget {
                    feature,
                    row: Some(setting.label.clone()),
                    label: fill_template(
                        lang.text(Msg::CommandPaletteSettingsRow),
                        &[("{page}", page), ("{row}", &setting.label)],
                    ),
                    theme_name: setting.theme_name,
                }),
        );
    }
    targets
}

/// Every page is in the list but the Updates page of a build that makes no
/// update check.
fn is_listed(feature: SettingsFeature, view: &SettingsView<'_>) -> bool {
    match feature {
        SettingsFeature::Updates => view.updates_listed,
        SettingsFeature::FullVersion => view.entitlement != ncrs_store::Entitlement::Unrestricted,
        _ => true,
    }
}

/// The features the search leaves, in their order.
fn listed_features(view: &SettingsView<'_>) -> Vec<SettingsFeature> {
    let query = view.state.query.trim().to_lowercase();
    SettingsFeature::ALL
        .into_iter()
        .filter(|&feature| is_listed(feature, view))
        .filter(|&feature| feature_matches(feature, &query, view))
        .collect()
}

/// The page the window shows: the chosen one, or the first the search leaves.
pub fn shown_feature(view: &SettingsView<'_>) -> Option<SettingsFeature> {
    let listed = listed_features(view);
    listed
        .iter()
        .copied()
        .find(|&feature| feature == view.state.feature)
        .or_else(|| listed.first().copied())
}

/// The window area under the title bar and above the status bar.
pub fn view<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    laid_out(view, |message| message, |scrolled| scrolled, |_| None)
}

/// Like [`view`], with the rows of the pages the app fills (see
/// `SettingsFeature::is_filled_by_app`) put in by `app_page`, whose messages
/// are the caller's own. `on_room` hears how much room the page has.
pub fn view_with<'a, M: Clone + 'a>(
    view: &SettingsView<'a>,
    wrap: impl Fn(Message) -> M + Copy + 'a,
    on_room: impl Fn(Size) -> M + Copy + 'a,
    app_page: impl FnOnce(SettingsFeature) -> Option<Element<'a, M>>,
) -> Element<'a, M> {
    let sensed =
        move |scrolled: Element<'a, M>| sensor(scrolled).on_show(on_room).on_resize(on_room).into();
    laid_out(view, wrap, sensed, app_page)
}

fn laid_out<'a, M: Clone + 'a>(
    view: &SettingsView<'a>,
    wrap: impl Fn(Message) -> M + Copy + 'a,
    sensed: impl FnOnce(Element<'a, M>) -> Element<'a, M>,
    app_page: impl FnOnce(SettingsFeature) -> Option<Element<'a, M>>,
) -> Element<'a, M> {
    let palette = view.palette;
    let listed = listed_features(view);
    let shown = shown_feature(view);
    let body: Element<'a, M> = match shown {
        Some(feature) if feature.is_filled_by_app() => {
            let mut body = Column::new().push(heading(feature, view).map(wrap));
            if let Some(rows) = app_page(feature) {
                body = body.push(rows);
            }
            body.spacing(spacing::XS).into()
        }
        _ => page(shown, view).map(wrap),
    };
    let max_width = if matches!(
        shown,
        Some(
            SettingsFeature::Hermes
                | SettingsFeature::Servers
                | SettingsFeature::Space
                | SettingsFeature::Look
        )
    ) {
        SETTINGS_WIDE_PAGE_MAX_WIDTH
    } else {
        SETTINGS_PAGE_MAX_WIDTH
    };
    let pinned_look = (shown == Some(SettingsFeature::Look)).then(|| look_pinned(view));
    let page_scroll = scrollable(container(body).max_width(max_width).padding(iced::Padding {
        top: if pinned_look.is_some() {
            spacing::M
        } else {
            spacing::XXL
        },
        ..iced::Padding::from(spacing::XXL)
    }))
    .direction(Direction::Vertical(
        Scrollbar::new()
            .width(SCROLLBAR_WIDTH)
            .scroller_width(SCROLLBAR_WIDTH)
            .margin(SCROLLBAR_MARGIN)
            .spacing(0.0),
    ))
    .id(SETTINGS_SCROLL_ID)
    .width(Length::Fill)
    .height(Length::Fill);
    let scrolled = if shown == Some(SettingsFeature::Look) {
        page_scroll.on_scroll(move |viewport| {
            wrap(Message::Look(crate::look::LookEdit::FrontRowsHidden(
                viewport.absolute_offset().y > FRONT_ROWS_HEIGHT,
            )))
        })
    } else {
        page_scroll
    };
    let scrolled = sensed(scrolled.into());
    let content: Element<'a, M> = match pinned_look {
        Some(top) => iced::widget::column![
            container(top.map(wrap))
                .max_width(max_width)
                .padding(iced::Padding {
                    bottom: 0.0,
                    ..iced::Padding::from(spacing::XXL)
                }),
            scrolled
        ]
        .into(),
        None => scrolled,
    };
    let page = row![
        Element::from(nav(&listed, shown, view)).map(wrap),
        Element::from(handle(
            &view.state.split,
            Split::Nav,
            Axis::Columns,
            view.state.focus.area == crate::focus::Area::Bar,
            SettingsMessage::Split,
            view.lang,
            palette,
        ))
        .map(wrap),
        content,
    ]
    .height(Length::Fill);
    with_split_layer(
        page,
        &view.state.split,
        move |bar| wrap(SettingsMessage::Split(bar)),
        None,
        view.lang,
        palette,
    )
}

/// How far the Appearance page scrolls before its rows in front of the colors are out of sight.
const FRONT_ROWS_HEIGHT: f32 = 200.0;

/// Scrolls the page just far enough that the row the keyboard is on shows
/// whole.
pub fn scroll_to_row<T: Send + 'static>() -> iced::Task<T> {
    focused_row_into_view(SETTINGS_SCROLL_ID)
}

/// A page or dialog of the tab whose keys the status bar names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKeys {
    /// The Index page while no index exists.
    IndexSetup,
    /// The dialog of a report is open.
    ReportDialog,
}

/// The row the keyboard is on, which decides the keys the status line shows: the first ones for
/// the Appearance page, [`LookKeys::Page`] for every other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookKeys {
    Scheme,
    /// A dropdown row (font, size); `open` while its list shows.
    Dropdown {
        open: bool,
    },
    Row,
    Bar,
    /// A color row: the name of what it goes back to, whether the color is the user's own and
    /// whether Enter goes back (a hard to read own color).
    Color {
        back: String,
        own: bool,
        rescue: bool,
    },
    /// The tones of an open picker; the name its own color goes back to.
    Picker {
        back: Option<String>,
    },
    /// What Left and Right do, where they do something, and what Enter does.
    Page {
        sideways: Option<Msg>,
        enter: Msg,
    },
    /// The keyboard is in the list of pages and there is no row to enter; without
    /// `pages_found` there is no page either.
    NoRows {
        pages_found: bool,
    },
}

/// The keys of the focused row, `None` while the keyboard is not in the rows of a page the crate
/// draws and for a list of pages whose page has rows. The Appearance page has words of its own.
pub fn look_keys(view: &SettingsView<'_>) -> Option<LookKeys> {
    let focus = view.state.focus;
    if focus.area == crate::focus::Area::Bar {
        return None;
    }
    let (shown, rows) = focus_facts(view);
    if focus.area == crate::focus::Area::Pages {
        let filled_by_app = shown.current.is_some_and(SettingsFeature::is_filled_by_app);
        return (rows.is_empty() && !filled_by_app).then_some(LookKeys::NoRows {
            pages_found: shown.current.is_some(),
        });
    }
    // A list that got shorter leaves the keyboard on its last row, as the step takes it.
    let at = focus.row.min(rows.len().saturating_sub(1));
    let row = rows.get(at)?;
    let on_look = shown.current == Some(SettingsFeature::Look);
    let fallback = || {
        look_page::focused_color_role(view).map_or_else(
            || look_page::scheme_name(view),
            |role| look_page::fallback_name(role, view),
        )
    };
    Some(match row {
        RowKey::Dropdown { .. } if on_look || focus.open.is_some() => LookKeys::Dropdown {
            open: focus.open.is_some(),
        },
        RowKey::Choice { .. } if on_look => LookKeys::Scheme,
        RowKey::Fold { .. } | RowKey::Buttons(_) if on_look => LookKeys::Bar,
        RowKey::Color { press, reset } => LookKeys::Color {
            back: fallback(),
            own: reset.is_some(),
            rescue: reset.as_ref() == Some(press),
        },
        RowKey::Tones { .. } => LookKeys::Picker {
            back: at
                .checked_sub(1)
                .and_then(|above| rows.get(above))
                .is_some_and(|key| matches!(key, RowKey::Color { reset: Some(_), .. }))
                .then(fallback),
        },
        _ if on_look => LookKeys::Row,
        _ if focus.field => LookKeys::Page {
            sideways: None,
            enter: Msg::SettingsLookKeyApply,
        },
        RowKey::Dropdown { .. } | RowKey::Choice { .. } => LookKeys::Page {
            sideways: Some(Msg::SettingsLookKeyDropdownChange),
            enter: Msg::SettingsConfigKeyChangeOpen,
        },
        RowKey::Buttons(buttons) | RowKey::Removable { buttons, .. } => LookKeys::Page {
            sideways: (buttons.len() > 1).then_some(Msg::SpaceKeyNextButton),
            enter: Msg::SpaceKeyFocusedButton,
        },
        _ => LookKeys::Page {
            sideways: None,
            enter: Msg::SettingsConfigKeyChangeOpen,
        },
    })
}

/// What the status bar shows while the tab is open.
#[derive(Debug)]
pub struct StatusBar<'a> {
    pub state: &'a SettingsState,
    /// The keys of the row that has the focus.
    pub look_keys: Option<LookKeys>,
    /// A failed write, which takes the place of the hint.
    pub failure: Option<&'a str>,
    pub notice: Option<&'a str>,
    /// The keys of a page the app fills, named by that page.
    pub page_hints: Option<Vec<KeyHint>>,
    /// The Accounts page is open: how many mailboxes and servers it holds; the line shows its keys.
    pub accounts_count: Option<(usize, usize)>,
    /// The Index setup or the dialog of a report is up: the line shows its keys.
    pub page_keys: Option<PageKeys>,
    /// The read errors page is open: how many documents the index holds, at the right end.
    pub read_errors_documents: Option<u64>,
    /// The free space of the home drive, dim at the right end.
    pub space_free: Option<String>,
    /// "Abgleich 14:19 · Privat · Gmail", the state of the mail accounts, dim at the right end.
    pub mail_sync: Option<String>,
    /// "Firma: Passwort abgelehnt", the first mail account out of reach, in red at the right end.
    pub mail_trouble: Option<String>,
    /// config.toml cannot be read: nothing is saved, which the hint says.
    pub config_broken: bool,
    /// The used share of the drive, once it is past the warn level.
    pub disk_warning: Option<u8>,
    /// The key that opens the Platz tab, resolved; empty when it has none.
    pub space_key: &'a str,
    pub lang: Language,
    pub palette: &'a Palette,
}

/// "Dokumente › Index": the group and the page.
fn place_of(feature: SettingsFeature, lang: Language) -> String {
    format!(
        "{} \u{203a} {}",
        lang.text(group_label(feature.group())),
        lang.text(feature_label(feature))
    )
}

/// "Hermes › Aktivität" for a page of the Hermes group and "Dokumente › Lesefehler" for the read
/// errors; the other pages keep the plain hint.
fn hermes_place(feature: SettingsFeature, lang: Language) -> Option<String> {
    (feature.group() == SettingsGroup::Hermes || feature == SettingsFeature::ReadErrors)
        .then(|| place_of(feature, lang))
}

/// "Accounts · 1 mailbox · 2 servers": each noun in its singular or plural form.
fn accounts_summary(mailboxes: usize, servers: usize, lang: Language) -> String {
    let counted = |count: usize, one: Msg, other: Msg| {
        if count == 1 {
            lang.text(one).to_owned()
        } else {
            fill_template(lang.text(other), &[("{count}", &count.to_string())])
        }
    };
    fill_template(
        lang.text(Msg::SettingsAccountsStatusSummary),
        &[
            (
                "{mailboxes}",
                &counted(
                    mailboxes,
                    Msg::SettingsAccountsStatusMailboxesOne,
                    Msg::SettingsAccountsStatusMailboxesOther,
                ),
            ),
            (
                "{servers}",
                &counted(
                    servers,
                    Msg::SettingsAccountsStatusServersOne,
                    Msg::SettingsAccountsStatusServersOther,
                ),
            ),
        ],
    )
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
#[cfg(test)]
mod accounts_snapshots;
#[cfg(test)]
mod ai_snapshots;
#[cfg(test)]
mod tests;
