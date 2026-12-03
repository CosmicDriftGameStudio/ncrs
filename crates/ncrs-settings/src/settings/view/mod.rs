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
mod notes_page;
mod page;
mod space_page;
mod system_page;
mod type_rows;
mod usage_page;

use accounts_page::accounts_groups;
use ai_page::ai_groups;
use columns_page::columns_groups;
use favourites_page::favourites_groups;
use font_rows::font_rows;
use full_version_page::full_version_groups;
use git_page::git_groups;
use groups::*;
use index_page::index_groups;
use notes_page::notes_groups;
pub use page::focus_facts;
use page::*;
use space_page::space_groups;
pub use space_page::{space_list_target, space_without, ListTarget};
use system_page::system_groups;
use type_rows::by_type_group;
use usage_page::usage_sections;

use crate::settings::*;

use std::path::Path;

use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{container, row, scrollable, text, Column};
use iced::{Color, Element, Length};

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
use ncrs_ui_kit::page_status_bar::{
    page_status_bar_with_trouble, DiskWarning, PageStatusBar, PageStatusLine,
};
use ncrs_ui_kit::theme::{self, font_size, spacing};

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
    pub lang: Language,
    pub palette: &'a Palette,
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

fn feature_beta_mark(feature: SettingsFeature) -> Option<Msg> {
    match feature {
        SettingsFeature::Hermes => Some(Msg::HermesBeta),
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

fn feature_intro(feature: SettingsFeature) -> Msg {
    match feature {
        SettingsFeature::Look => Msg::SettingsFeatureLookIntro,
        SettingsFeature::Language => Msg::SettingsFeatureLanguageIntro,
        SettingsFeature::Programs => Msg::SettingsFeatureProgramsIntro,
        SettingsFeature::Keys => Msg::SettingsFeatureKeysIntro,
        SettingsFeature::Servers => Msg::SettingsFeatureServersIntro,
        SettingsFeature::Columns => Msg::SettingsFeatureColumnsIntro,
        SettingsFeature::Favourites => Msg::SettingsFeatureFavouritesIntro,
        SettingsFeature::Notes => Msg::SettingsFeatureNotesIntro,
        SettingsFeature::Git => Msg::SettingsFeatureGitIntro,
        SettingsFeature::Space => Msg::SettingsSpaceIntro,
        SettingsFeature::System => Msg::SettingsFeatureSystemIntro,
        SettingsFeature::Updates => Msg::SettingsFeatureUpdatesIntro,
        SettingsFeature::FullVersion => Msg::SettingsFeatureFullVersionIntro,
        SettingsFeature::Index => Msg::SettingsFeatureIndexIntro,
        SettingsFeature::Ai => Msg::SettingsFeatureAiIntro,
        SettingsFeature::Hermes => Msg::SortingIntro,
        SettingsFeature::Tags => Msg::SettingsFeatureTagsIntro,
        SettingsFeature::Reports => Msg::SettingsFeatureReportsIntro,
        SettingsFeature::ReadErrors => Msg::SettingsFeatureReadErrorsIntro,
        SettingsFeature::Activity => Msg::SettingsFeatureActivityIntro,
        SettingsFeature::Usage => Msg::SettingsFeatureUsageIntro,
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

fn switch<'a>(on: bool, setting: SettingChange, view: &SettingsView<'_>) -> Element<'a, Message> {
    ncrs_ui_kit::setting_rows::switch(on, change(setting), view.lang, view.palette)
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
    view_with(view, |message| message, |_| None)
}

/// Like [`view`], with the rows of the pages the app fills (see
/// `SettingsFeature::is_filled_by_app`) put in by `app_page`, whose messages
/// are the caller's own.
pub fn view_with<'a, M: 'a>(
    view: &SettingsView<'a>,
    wrap: impl Fn(Message) -> M + Copy + 'a,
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
        Some(SettingsFeature::Hermes | SettingsFeature::Servers | SettingsFeature::Space)
    ) {
        SETTINGS_WIDE_PAGE_MAX_WIDTH
    } else {
        SETTINGS_PAGE_MAX_WIDTH
    };
    let content = scrollable(container(body).max_width(max_width).padding(spacing::XXL))
        .direction(Direction::Vertical(
            Scrollbar::new()
                .width(SCROLLBAR_WIDTH)
                .scroller_width(SCROLLBAR_WIDTH)
                .margin(SCROLLBAR_MARGIN)
                .spacing(0.0),
        ))
        .id(PAGE_SCROLL_ID)
        .width(Length::Fill)
        .height(Length::Fill);
    row![
        Element::from(nav(&listed, shown, view)).map(wrap),
        theme::vertical_rule(palette.border_inactive),
        content,
    ]
    .height(Length::Fill)
    .into()
}

const PAGE_SCROLL_ID: &str = "settings-page-scroll";

/// Scrolls the page just far enough that the row the keyboard is on shows
/// whole.
pub fn scroll_to_row<T: Send + 'static>() -> iced::Task<T> {
    ncrs_ui_kit::row_scroll::focused_row_into_view(PAGE_SCROLL_ID)
}

/// What the status bar shows while the tab is open.
#[derive(Debug)]
pub struct StatusBar<'a> {
    pub changed: usize,
    /// A failed write, which takes the place of the hint.
    pub failure: Option<&'a str>,
    pub notice: Option<&'a str>,
    /// The Platz page is open: the line shows its keys.
    pub platz_keys: bool,
    /// The Accounts page is open: how many mailboxes and servers it holds; the line shows its keys.
    pub accounts_count: Option<(usize, usize)>,
    /// The free space of the home drive, dim at the right end.
    pub space_free: Option<String>,
    /// "Abgleich 14:19 · Privat · Gmail", the state of the mail accounts, dim at the right end.
    pub mail_sync: Option<String>,
    /// "Firma: Passwort abgelehnt", the first mail account out of reach, in red at the right end.
    pub mail_trouble: Option<String>,
    /// config.toml cannot be read: nothing is saved, which the hint says.
    pub config_broken: bool,
    /// The page that is open.
    pub feature: SettingsFeature,
    /// The used share of the drive, once it is past the warn level.
    pub disk_warning: Option<u8>,
    /// The key that opens the Platz tab, resolved; empty when it has none.
    pub space_key: &'a str,
    pub lang: Language,
    pub palette: &'a Palette,
}

/// "Hermes › Aktivität" for a page of the Hermes group; the other pages keep the plain hint.
fn hermes_place(feature: SettingsFeature, lang: Language) -> Option<String> {
    (feature.group() == SettingsGroup::Hermes).then(|| {
        format!(
            "{} \u{203a} {}",
            lang.text(group_label(SettingsGroup::Hermes)),
            lang.text(feature_label(feature))
        )
    })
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

pub fn status_bar<'a>(bar: &StatusBar<'a>) -> Element<'a, Message> {
    let lang = bar.lang;
    let changed = (bar.changed > 0).then(|| {
        fill_template(
            lang.text(if bar.changed == 1 {
                Msg::SettingsStatusChangedOne
            } else {
                Msg::SettingsStatusChanged
            }),
            &[("{count}", &bar.changed.to_string())],
        )
    });
    let add_key = if cfg!(target_os = "macos") {
        "\u{2318}N"
    } else {
        "Ctrl+N"
    };
    let remove_key = if cfg!(target_os = "macos") {
        "\u{232b}"
    } else {
        "Backspace"
    };
    let platz_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("Tab", lang.text(Msg::SpaceKeyNextArea)),
        (
            lang.text(Msg::SettingsAccountsKeySpace),
            lang.text(Msg::SettingsSpaceKeyToggle),
        ),
        ("Enter", lang.text(Msg::SettingsSpaceKeyButton)),
        (add_key, lang.text(Msg::SettingsSpaceKeyAdd)),
        (remove_key, lang.text(Msg::SettingsSpaceKeyRemove)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let accounts_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("Tab", lang.text(Msg::SpaceKeyNextArea)),
        (
            lang.text(Msg::SettingsAccountsKeySpace),
            lang.text(Msg::SettingsSpaceKeyToggle),
        ),
        ("\u{23ce}", lang.text(Msg::MonitorHintKeyOpen)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let summary = bar
        .accounts_count
        .map(|(mailboxes, servers)| accounts_summary(mailboxes, servers, lang));
    let hermes_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("\u{23ce}", lang.text(Msg::MonitorHintKeyOpen)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let place_text;
    let line = match (bar.failure, bar.notice) {
        (Some(failure), _) => PageStatusLine::Failure(failure),
        (None, Some(notice)) => PageStatusLine::Notice(notice),
        (None, None) if bar.config_broken => {
            PageStatusLine::Hint(lang.text(Msg::SettingsStatusNotSaved))
        }
        (None, None) if bar.platz_keys => PageStatusLine::Keys(&platz_keys),
        (None, None) if bar.accounts_count.is_some() => PageStatusLine::Keys(&accounts_keys),
        (None, None) => match hermes_place(bar.feature, lang) {
            Some(place) => {
                place_text = place;
                PageStatusLine::PlaceKeys(&place_text, &hermes_keys)
            }
            None => PageStatusLine::Hint(lang.text(Msg::SettingsStatusHint)),
        },
    };
    let right = [
        summary,
        changed,
        bar.space_free.clone(),
        bar.mail_sync.clone(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" \u{b7} ");
    page_status_bar_with_trouble(
        PageStatusBar {
            mode: lang.text(Msg::SettingsMode),
            line,
            right: (!right.is_empty()).then_some(right.as_str()),
        },
        DiskWarning::of(bar.disk_warning, lang, Message::AskWhyDiskFull)
            .map(|warning| warning.with_key(bar.space_key)),
        bar.mail_trouble.as_deref(),
        bar.palette,
    )
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
#[cfg(test)]
mod accounts_snapshots;
#[cfg(test)]
mod tests;
