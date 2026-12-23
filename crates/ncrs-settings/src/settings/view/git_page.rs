//! The Git page: where the Repos tab looks for repositories, what it skips and
//! how the bulk actions behave.

use ncrs_config::git::{FetchInterval, GitSettings, PullDefault};
use ncrs_config::repos::{ReposSettings, CONCURRENCY_CHOICES, DEPTH_CHOICES};
use ncrs_ui_kit::format::{date_text, local_time, DateFormat};

use super::index_page::add_folder_row;
use super::*;
use crate::folders::AddAs;

pub fn git_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let config = view.state.config();
    let current = config.map(|known| known.repos.clone()).unwrap_or_default();
    let git = config.map(|known| known.git).unwrap_or_default();
    let pull = view.choice_row(
        Msg::SettingsGitRowPullDefault,
        Some(Msg::SettingsGitRowPullDefaultNote),
        &PullDefault::ALL,
        git.pull,
        |choice| view.own(pull_label(choice)),
        |pull| change(SettingChange::Git(GitSettings { pull, ..git })),
    );
    let fetch = view.choice_row(
        Msg::SettingsGitRowFetch,
        Some(Msg::SettingsGitRowFetchNote),
        &FetchInterval::ALL,
        git.fetch,
        |choice| view.own(fetch_label(choice)),
        |fetch| change(SettingChange::Git(GitSettings { fetch, ..git })),
    );
    vec![
        view.group(Msg::SettingsGitTitleSources, source_rows(view, &current)),
        view.group(Msg::SettingsGitTitleSearch, search_rows(view, &current)),
        view.group(Msg::SettingsGitTitleSkip, skip_rows(view, &current)),
        view.group(Msg::SettingsGitTitleBulk, bulk_rows(view, &current)),
        view.group(Msg::SettingsGitTitlePull, vec![pull]),
        view.group(Msg::SettingsGitTitleFetch, vec![fetch]),
    ]
}

fn pull_label(choice: PullDefault) -> Msg {
    match choice {
        PullDefault::Merge => Msg::SettingsGitPullMerge,
        PullDefault::Rebase => Msg::SettingsGitPullRebase,
        PullDefault::FastForwardOnly => Msg::SettingsGitPullFfOnly,
    }
}

fn fetch_label(choice: FetchInterval) -> Msg {
    match choice {
        FetchInterval::Off => Msg::SettingsGitFetchOff,
        FetchInterval::Every15Minutes => Msg::SettingsGitFetchQuarterHour,
        FetchInterval::Hourly => Msg::SettingsGitFetchHourly,
    }
}

fn changed(current: &ReposSettings, edit: impl FnOnce(&mut ReposSettings)) -> SettingChange {
    let mut next = current.clone();
    edit(&mut next);
    SettingChange::Repos(next)
}

fn removable_row<'a>(
    name: String,
    without: SettingChange,
    view: &SettingsView<'a>,
) -> SettingRow<'a> {
    let remove = RowButton::new(
        view.lang.text(Msg::SettingsRemove),
        Some(change(without)),
        Tone::Secondary,
    );
    SettingRow::listed_buttons(name, None, None, vec![remove], view.palette)
}

fn source_rows<'a>(view: &SettingsView<'a>, current: &ReposSettings) -> Vec<SettingRow<'a>> {
    let mut rows: Vec<SettingRow<'a>> = current
        .sources
        .iter()
        .map(|folder| {
            let without = changed(current, |next| next.sources.retain(|known| known != folder));
            removable_row(shown_path(folder, view.home), without, view)
        })
        .collect();
    rows.push(add_folder_row(
        AddAs::RepoSource,
        current
            .sources
            .is_empty()
            .then_some(Msg::SettingsGitSourcesEmpty),
        vec![RowButton::new(
            view.lang.text(Msg::SettingsGitScanNow),
            Some(SettingsMessage::ScanRepos),
            Tone::Secondary,
        )],
        view,
    ));
    rows.push(view.value_row(
        Msg::SettingsGitRowLastScan,
        None,
        last_scan_text(view),
        view.palette.dim_text,
    ));
    rows
}

fn last_scan_text(view: &SettingsView<'_>) -> String {
    let facts = view.repos_scan;
    let when = facts.last.and_then(|last| {
        Some((
            last,
            date_text(
                local_time(last.at)?,
                local_time(facts.now)?,
                DateFormat::Relative,
                view.lang,
            ),
        ))
    });
    match when {
        Some((last, text)) => fill_template(
            view.lang.text(Msg::SettingsGitLastScanValue),
            &[
                ("{when}", &text),
                ("{count}", &last.repos.to_string()),
                ("{millis}", &last.millis.to_string()),
            ],
        ),
        None => view.lang.text(Msg::SettingsGitLastScanNever).to_owned(),
    }
}

fn number_row<'a>(
    label: Msg,
    note: Msg,
    choices: &[u8],
    chosen: u8,
    edit: impl Fn(&mut ReposSettings, u8),
    current: &ReposSettings,
    view: &SettingsView<'a>,
) -> SettingRow<'a> {
    view.choice_row(
        label,
        Some(note),
        choices,
        chosen,
        |number| number.to_string(),
        |number| change(changed(current, |next| edit(next, number))),
    )
}

fn search_rows<'a>(view: &SettingsView<'a>, current: &ReposSettings) -> Vec<SettingRow<'a>> {
    vec![
        view.switch_row(
            Msg::SettingsGitRowScanHome,
            Some(Msg::SettingsGitRowScanHomeNote),
            current.scan_home,
            change(changed(current, |next| next.scan_home = !current.scan_home)),
        ),
        number_row(
            Msg::SettingsGitRowDepth,
            Msg::SettingsGitRowDepthNote,
            &DEPTH_CHOICES,
            current.depth,
            |next, number| next.depth = number,
            current,
            view,
        ),
        view.switch_row(
            Msg::SettingsGitRowLearn,
            Some(Msg::SettingsGitRowLearnNote),
            current.learn_from_panel,
            change(changed(current, |next| {
                next.learn_from_panel = !current.learn_from_panel
            })),
        ),
    ]
}

fn skip_rows<'a>(view: &SettingsView<'a>, current: &ReposSettings) -> Vec<SettingRow<'a>> {
    let mut rows = vec![
        view.switch_row(
            Msg::SettingsGitRowSearchCloud,
            Some(Msg::SettingsGitRowSearchCloudNote),
            !current.skip_cloud,
            change(changed(current, |next| {
                next.skip_cloud = !current.skip_cloud
            })),
        ),
        view.switch_row(
            Msg::SettingsGitRowSearchNetwork,
            Some(Msg::SettingsGitRowSearchNetworkNote),
            !current.skip_network,
            change(changed(current, |next| {
                next.skip_network = !current.skip_network
            })),
        ),
    ];
    rows.extend(current.skip.iter().map(|name| {
        let without = changed(current, |next| next.skip.retain(|known| known != name));
        removable_row(name.clone(), without, view)
    }));
    rows.push(add_folder_row(AddAs::RepoSkip, None, Vec::new(), view));
    rows
}

fn bulk_rows<'a>(view: &SettingsView<'a>, current: &ReposSettings) -> Vec<SettingRow<'a>> {
    let info = |label: Msg, value: Msg| {
        view.value_row(label, None, view.own(value), view.palette.dim_text)
    };
    vec![
        info(
            Msg::SettingsGitRowDefaultBranch,
            Msg::SettingsGitDefaultBranchValue,
        ),
        number_row(
            Msg::SettingsGitRowConcurrency,
            Msg::SettingsGitRowConcurrencyNote,
            &CONCURRENCY_CHOICES,
            current.concurrency,
            |next, number| next.concurrency = number,
            current,
            view,
        ),
        info(
            Msg::SettingsGitRowLocalChanges,
            Msg::SettingsGitLocalChangesValue,
        ),
    ]
}
