//! Generator for the README screenshots. Not a test: it asserts nothing about
//! the app and is ignored by default, so the normal suite never touches
//! `docs/screenshots/`. Regenerate with
//! `cargo test -p ncrs --features media-tools readme_screenshots -- --ignored`.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::SystemTime;

use chrono::{Local, TimeZone as _};
use ncrs_i18n::Language;

use crate::app::{fixed_result_entry, App};
use crate::fs::{FileEntry, Volume};
use crate::messages::{
    BatchRenameMessage, FavouritesBarMessage, MenuMessage, Message, PanelMessage, PanelSide,
    SettingField, SettingsFeature, SettingsMessage,
};
use crate::repos_scene::repos_tab;
use crate::screenshot_mail::{at as mail_at, DemoClock, DemoMail, ACCOUNTS as MAIL_ACCOUNTS};
use crate::screenshot_scenes::{
    dense_document_search, filing_tab, monitor, space_tab, store_space_tab, Scenes,
};
use crate::screenshot_words::german_name;
use crate::shot_file::write_screenshot_to;
use crate::trailer_data::dense_showcase_app;
use ncrs_core::CompareMark;
use ncrs_search::engine::LineMatch;
use ncrs_settings::AiCheckResult;

const OUTPUT_DIRECTORY: &str = "docs/screenshots";
const WINDOW_SIZE: iced::Size = iced::Size::new(1280.0, 640.0);
const VISIBLE_ROWS: usize = 17;
/// Taller than the panel shots, so the review form fits without scrolling.
const FILING_WINDOW_SIZE: iced::Size = iced::Size::new(1280.0, 800.0);
const STORE_DIRECTORY: &str = "docs/store-screenshots";
/// 16:10 as the Mac App Store requires; rendered at 2x it is 2560×1600.
const STORE_WINDOW_SIZE: iced::Size = iced::Size::new(1280.0, 800.0);

struct Row {
    name: &'static str,
    is_dir: bool,
    size: u64,
    modified: (i32, u32, u32, u32, u32),
}

const fn dir(name: &'static str, modified: (i32, u32, u32, u32, u32)) -> Row {
    Row {
        name,
        is_dir: true,
        size: 0,
        modified,
    }
}

const fn file(name: &'static str, size: u64, modified: (i32, u32, u32, u32, u32)) -> Row {
    Row {
        name,
        is_dir: false,
        size,
        modified,
    }
}

const PROJECT_DIRECTORY: &str = "/Users/alex/Projects/ncrs";
const DOWNLOADS_DIRECTORY: &str = "/Users/alex/Downloads";

const PROJECT_ROWS: &[Row] = &[
    dir("assets", (2026, 9, 14, 18, 2)),
    dir("docs", (2026, 10, 1, 9, 41)),
    dir("src", (2026, 10, 2, 8, 17)),
    dir("target", (2026, 10, 2, 8, 20)),
    dir(".github", (2026, 8, 30, 21, 5)),
    file(".gitignore", 41, (2026, 7, 3, 12, 30)),
    file("build.rs", 3_212, (2026, 9, 2, 10, 12)),
    file("Cargo.lock", 98_304, (2026, 10, 1, 17, 48)),
    file("Cargo.toml", 1_873, (2026, 10, 1, 17, 46)),
    file("CHANGELOG.md", 7_410, (2026, 9, 28, 20, 15)),
    file("deny.toml", 936, (2026, 8, 11, 14, 3)),
    file("LICENSE", 1_068, (2026, 7, 3, 12, 30)),
    file("README.md", 14_562, (2026, 10, 2, 8, 5)),
    file("rust-toolchain.toml", 64, (2026, 7, 21, 9, 9)),
    file("strings.json", 52_980, (2026, 9, 30, 19, 33)),
];

const DOWNLOADS_ROWS: &[Row] = &[
    dir("Invoices", (2026, 9, 3, 16, 20)),
    dir("Wallpapers", (2026, 8, 19, 11, 47)),
    file("boarding-pass.pdf", 184_320, (2026, 9, 29, 7, 55)),
    file(
        "DaVinci_Resolve_19.dmg",
        2_516_582_400,
        (2026, 9, 12, 22, 10),
    ),
    file("holiday-001.jpg", 4_718_592, (2026, 8, 24, 13, 2)),
    file("holiday-002.jpg", 5_033_164, (2026, 8, 24, 13, 3)),
    file("holiday-003.jpg", 3_984_588, (2026, 8, 24, 13, 3)),
    file("invoice-2026-09.pdf", 96_256, (2026, 10, 1, 10, 14)),
    file("logo-final.png", 412_672, (2026, 9, 18, 15, 36)),
    file("project-backup.zip", 156_237_824, (2026, 9, 26, 23, 59)),
    file(
        "screenshot-2026-09-30.png",
        1_153_433,
        (2026, 9, 30, 12, 21),
    ),
    file("tax-return-2025.pdf", 1_468_006, (2026, 5, 6, 18, 44)),
    file("vlc-3.0.21.dmg", 63_963_136, (2026, 7, 9, 9, 28)),
];

fn local_time((year, month, day, hour, minute): (i32, u32, u32, u32, u32)) -> SystemTime {
    // Built from local civil time, because the panel prints local time: the
    // image then shows the same text whatever time zone it is made in.
    Local
        .with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .map(SystemTime::from)
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn entries_of(directory: &str, rows: &[Row]) -> Vec<FileEntry> {
    let parent = FileEntry {
        name: OsString::from(".."),
        path: PathBuf::from(directory).join(".."),
        is_dir: true,
        is_symlink: false,
        is_parent: true,
        size: 0,
        modified: None,
        folder_size: None,
        details: Default::default(),
    };
    let listed = rows.iter().map(|row| FileEntry {
        name: OsString::from(row.name),
        path: PathBuf::from(directory).join(row.name),
        is_dir: row.is_dir,
        is_symlink: false,
        is_parent: false,
        size: row.size,
        modified: Some(local_time(row.modified)),
        folder_size: None,
        details: Default::default(),
    });
    std::iter::once(parent).chain(listed).collect()
}

fn position_of(entries: &[FileEntry], name: &str) -> usize {
    entries
        .iter()
        .position(|entry| entry.name == name)
        .unwrap_or_default()
}

/// Two realistic panels. The cursor is on `README.md`, `Cargo.toml` and
/// `CHANGELOG.md` are tagged.
fn showcase_app() -> App {
    let mut app = App::with_fixed_panels().with_version_for_test(env!("CARGO_PKG_VERSION"));
    app.set_visible_rows_for_test(VISIBLE_ROWS);
    app = app.with_favourites_for_test(FAVOURITES);

    let project = app.panel_mut_for_test(PanelSide::Left);
    project.path = PathBuf::from(PROJECT_DIRECTORY);
    project.entries = entries_of(PROJECT_DIRECTORY, PROJECT_ROWS);
    project.selected = position_of(&project.entries, "README.md");
    for name in ["Cargo.toml", "CHANGELOG.md"] {
        project
            .selection
            .toggle(&PathBuf::from(PROJECT_DIRECTORY).join(name));
    }

    let downloads = app.panel_mut_for_test(PanelSide::Right);
    downloads.path = PathBuf::from(DOWNLOADS_DIRECTORY);
    downloads.entries = entries_of(DOWNLOADS_DIRECTORY, DOWNLOADS_ROWS);
    downloads.selected = position_of(&downloads.entries, "project-backup.zip");
    app
}

const BACKUP_DIRECTORY: &str = "/Volumes/Backup/ncrs";

const BACKUP_ROWS: &[Row] = &[
    dir("assets", (2026, 9, 14, 18, 2)),
    dir("docs", (2026, 9, 20, 9, 12)),
    dir("src", (2026, 9, 30, 17, 3)),
    dir(".github", (2026, 8, 30, 21, 5)),
    file(".gitignore", 41, (2026, 7, 3, 12, 30)),
    file("build.rs", 3_212, (2026, 9, 2, 10, 12)),
    file("Cargo.lock", 91_200, (2026, 9, 25, 8, 30)),
    file("Cargo.toml", 1_902, (2026, 10, 2, 7, 10)),
    file("CHANGELOG.md", 7_980, (2026, 10, 2, 7, 12)),
    file("LICENSE", 1_068, (2026, 7, 3, 12, 30)),
    file("notes.txt", 2_204, (2026, 9, 27, 20, 40)),
    file("README.md", 13_100, (2026, 9, 29, 12, 0)),
    file("strings.json", 52_980, (2026, 9, 30, 19, 33)),
    file("todo-old.md", 874, (2026, 6, 14, 10, 5)),
];

const FAVOURITES: &[&str] = &[
    "/Users/alex/Projects/ncrs",
    "/Users/alex/Downloads",
    "/Users/alex/Documents",
    "/Users/alex/Downloads/Invoices",
    "/Users/alex/Pictures",
];

/// Left rows with the mark the left side gets; the right side's marks follow.
const LEFT_MARKS: &[(&str, CompareMark)] = &[
    ("assets", CompareMark::Same),
    ("docs", CompareMark::NewerHere),
    ("src", CompareMark::NewerHere),
    ("target", CompareMark::OnlyHere),
    (".github", CompareMark::Same),
    (".gitignore", CompareMark::Same),
    ("build.rs", CompareMark::Same),
    ("Cargo.lock", CompareMark::NewerHere),
    ("Cargo.toml", CompareMark::OlderHere),
    ("CHANGELOG.md", CompareMark::OlderHere),
    ("deny.toml", CompareMark::OnlyHere),
    ("LICENSE", CompareMark::Same),
    ("README.md", CompareMark::NewerHere),
    ("rust-toolchain.toml", CompareMark::OnlyHere),
    ("strings.json", CompareMark::Same),
];
const RIGHT_ONLY: &[&str] = &["notes.txt", "todo-old.md"];

fn compared_showcase() -> ncrs_compare::Compared {
    let mut left = ncrs_core::CompareMarks::new();
    let mut right = ncrs_core::CompareMarks::new();
    for &(name, mark) in LEFT_MARKS {
        left.insert(OsString::from(name), mark);
        let right_mark = match mark {
            CompareMark::NewerHere => Some(CompareMark::OlderHere),
            CompareMark::OlderHere => Some(CompareMark::NewerHere),
            CompareMark::OnlyHere => None,
            same_or_different => Some(same_or_different),
        };
        if let Some(other) = right_mark {
            right.insert(OsString::from(name), other);
        }
    }
    for name in RIGHT_ONLY {
        right.insert(OsString::from(*name), CompareMark::OnlyHere);
    }
    let rows = |directory: &str, rows: &[Row]| {
        entries_of(directory, rows)
            .into_iter()
            .filter(|entry| !entry.is_parent)
            .collect()
    };
    ncrs_compare::Compared {
        left,
        right,
        left_rows: rows(PROJECT_DIRECTORY, PROJECT_ROWS),
        right_rows: rows(BACKUP_DIRECTORY, BACKUP_ROWS),
        ..ncrs_compare::Compared::default()
    }
}

fn compare_app() -> App {
    let mut app = showcase_app();
    let backup = app.panel_mut_for_test(PanelSide::Right);
    backup.path = PathBuf::from(BACKUP_DIRECTORY);
    backup.entries = entries_of(BACKUP_DIRECTORY, BACKUP_ROWS);
    backup.selected = 0;
    app.with_comparison_for_test(compared_showcase())
}

fn batch_rename_app(language: Language) -> App {
    let mut app = localized(showcase_app(), language).in_language(language);
    let (stem, pattern) = match language {
        Language::German => ("urlaub", "Urlaub {date modified} {counter}{extension}"),
        _ => ("holiday", "Holiday {date modified} {counter}{extension}"),
    };
    app.activate_panel_for_test(PanelSide::Right);
    let photos: Vec<String> = (1..=12)
        .map(|number| format!("{stem}-{number:03}.jpg"))
        .collect();
    let downloads = app.panel_mut_for_test(PanelSide::Right);
    let last = position_of(&downloads.entries, &format!("{stem}-003.jpg"));
    let template = downloads
        .entries
        .get(last)
        .cloned()
        .expect("the third photo in the downloads panel");
    for (offset, name) in photos.iter().skip(3).enumerate() {
        let mut photo = template.clone();
        photo.name = OsString::from(name);
        photo.path = PathBuf::from(DOWNLOADS_DIRECTORY).join(name);
        downloads.entries.insert(last + 1 + offset, photo);
    }
    for name in &photos {
        downloads
            .selection
            .toggle(&PathBuf::from(DOWNLOADS_DIRECTORY).join(name));
    }
    let _opened = app.update(Message::Panel(PanelMessage::RenameStart));
    let _typed = app.update(Message::from(ncrs_ops::OpsMessage::BatchRename(
        BatchRenameMessage::PatternInput(pattern.to_owned()),
    )));
    app
}

fn own_server_app() -> App {
    let mut app = showcase_app().showing_setting(SettingsFeature::Ai);
    drop(
        app.update(Message::Settings(SettingsMessage::ChooseProvider(
            ncrs_config::config::AiProviderName::Http,
        ))),
    );
    for (field, text) in [
        (SettingField::AiEndpoint, "https://openrouter.ai/api/v1"),
        (SettingField::AiModel, "openai/gpt-5-mini"),
    ] {
        drop(app.update(Message::Settings(SettingsMessage::Edit {
            field,
            text: text.to_owned(),
        })));
    }
    app = app.asking_ai_server();
    let models = [
        "openai/gpt-5-mini",
        "openai/gpt-5",
        "anthropic/claude-sonnet-4.5",
        "google/gemini-2.5-flash",
        "meta-llama/llama-3.3-70b-instruct",
    ];
    drop(app.update(Message::Settings(SettingsMessage::AiChecked {
        endpoint: "https://openrouter.ai/api/v1".to_owned(),
        result: AiCheckResult::Listed(models.map(str::to_owned).to_vec()),
    })));
    app
}

fn showcase_search_results() -> Vec<(FileEntry, Vec<LineMatch>)> {
    let root = PathBuf::from(PROJECT_DIRECTORY);
    let hit = |number: u64, text: &str, from: usize, to: usize| LineMatch {
        number,
        text: text.to_string(),
        ranges: std::iter::once(from..to).collect(),
    };
    let entry = |relative: &str, size: u64, date: (i32, u32, u32, u32, u32)| {
        fixed_result_entry(root.join(relative), size, date)
    };
    vec![
        (
            entry("README.md", 6_144, (2026, 10, 1, 10, 14)),
            vec![hit(12, "Say hello to a two-panel file manager.", 4, 9)],
        ),
        (
            entry("src/main.rs", 18_432, (2026, 10, 2, 11, 5)),
            vec![
                hit(8, "    println!(\"hello, world\");", 14, 19),
                hit(41, "    // hello from the main window", 7, 12),
            ],
        ),
        (
            entry("docs/guide.md", 12_288, (2026, 9, 18, 15, 36)),
            vec![hit(3, "A first hello for new users.", 8, 13)],
        ),
    ]
}

fn drives() -> Vec<Volume> {
    [
        ("Macintosh HD", "/"),
        ("Alex (Home)", "/Users/alex"),
        ("iCloud Drive", "/Users/alex/iCloud"),
        ("Backup (USB)", "/Volumes/Backup"),
        ("NAS", "/Volumes/NAS"),
    ]
    .into_iter()
    .map(|(name, path)| Volume {
        name: name.to_string(),
        path: PathBuf::from(path),
        unmounted: None,
    })
    .collect()
}

/// The mail and Free up space pictures are made at the size of a real window and scaled down to the
/// store size, so a mail list keeps its subject column.
const DENSE_STORE_SIZE: iced::Size = iced::Size::new(1740.0, 1088.0);
const DENSE_STORE_SCENES: [&str; 2] = ["03-mail", "04-space"];

fn dense_size(app: App, language: Language) -> App {
    app.in_language(language)
        .with_window_size_for_test(DENSE_STORE_SIZE)
}

/// macOS only, like the rest of the generators: `sips` is part of the system.
fn scale_to_store_size(path: &str) {
    let status = std::process::Command::new("sips")
        .args(["-z", "1600", "2560", path])
        .output();
    assert!(
        status.is_ok_and(|done| done.status.success()),
        "sips failed on {path}"
    );
}

fn demo_time(app: App) -> App {
    app.at_demo_time_for_test(
        std::sync::Arc::new(DemoClock),
        PathBuf::from(crate::screenshot_mail::HOME),
    )
}

/// The Mail tab on all inboxes, the filed invoice open in the preview.
pub fn mail_page(app: App, language: Language) -> App {
    demo_time(app).showing_mail_for_test(
        DemoMail::new(language).shared(),
        MAIL_ACCOUNTS,
        5,
        mail_at(0, 14, 19),
    )
}

pub fn space_page(app: App, space: ncrs_space_view::State) -> App {
    demo_time(app).showing_space_for_test(space)
}

fn write_screenshot(app: &App, file_name: &str) {
    write_screenshot_to(app, OUTPUT_DIRECTORY, WINDOW_SIZE, file_name);
}

/// The sample files of the panels and the favourites in German; English stays as built.
fn localized(mut app: App, language: Language) -> App {
    if language != Language::German {
        return app;
    }
    for side in [PanelSide::Left, PanelSide::Right] {
        for entry in &mut app.panel_mut_for_test(side).entries {
            if entry.is_parent {
                continue;
            }
            let name = german_name(&entry.name.to_string_lossy());
            entry.path = entry.path.with_file_name(&name);
            entry.name = OsString::from(name);
        }
    }
    let favourites: Vec<String> = FAVOURITES.iter().map(|path| german_name(path)).collect();
    let favourites: Vec<&str> = favourites.iter().map(String::as_str).collect();
    app.with_favourites_for_test(&favourites)
}

/// What the paperwork pictures show in the bar of favourites: no developer folders.
const PAPER_FAVOURITES: &[&str] = &[
    "/Users/alex/Documents",
    "/Users/alex/Downloads",
    "/Users/alex/Scans",
    "/Users/alex/Downloads/Invoices",
    "/Users/alex/Pictures",
];

fn with_favourites_in(app: App, language: Language, list: &[&str]) -> App {
    let named: Vec<String> = list
        .iter()
        .map(|path| match language {
            Language::German => german_name(path),
            _ => (*path).to_owned(),
        })
        .collect();
    let named: Vec<&str> = named.iter().map(String::as_str).collect();
    app.with_favourites_for_test(&named)
}

/// The left tab on Documents and the favourites of a person with paperwork.
pub fn paperwork(mut app: App, language: Language) -> App {
    app.panel_mut_for_test(PanelSide::Left).path = PathBuf::from("/Users/alex/Documents");
    with_favourites_in(app, language, PAPER_FAVOURITES)
}

const ARCHIVE_PATH: &str = "/Users/alex/Documents/receipts-2026.zip";
const SERVER_PATH: &str = "sftp://alex@nas.local/home/alex/Documents";

const ARCHIVE_ROWS: &[Row] = &[
    dir("Invoices", (2026, 3, 2, 9, 12)),
    dir("Taxes 2025", (2026, 3, 2, 9, 12)),
    file("bank-statement-2026-01.pdf", 212_992, (2026, 2, 1, 8, 0)),
    file("bank-statement-2026-02.pdf", 208_896, (2026, 3, 1, 8, 0)),
    file("bank-statement-2026-03.pdf", 215_040, (2026, 4, 1, 8, 0)),
    file("contract-signed.pdf", 1_048_576, (2026, 1, 14, 16, 40)),
    file("invoice-2026-01.pdf", 98_304, (2026, 1, 9, 10, 5)),
    file("invoice-2026-02.pdf", 101_376, (2026, 2, 9, 10, 5)),
    file("invoice-2026-03.pdf", 96_256, (2026, 3, 9, 10, 5)),
    file("lease-agreement.pdf", 1_572_864, (2025, 11, 3, 14, 22)),
    file("receipt-apple.pdf", 73_728, (2026, 2, 21, 19, 48)),
    file("tax-return-2025.pdf", 1_468_006, (2026, 3, 30, 18, 44)),
];

const SERVER_ROWS: &[Row] = &[
    dir("Invoices", (2026, 3, 9, 10, 5)),
    dir("Scans", (2026, 4, 2, 17, 30)),
    dir("Taxes 2025", (2026, 3, 30, 18, 44)),
    dir("Trips", (2026, 2, 12, 8, 15)),
    file("bank-statement-2026-03.pdf", 215_040, (2026, 4, 1, 8, 0)),
    file("boarding-pass.pdf", 184_320, (2026, 3, 29, 7, 55)),
    file("budget-2026.xlsx", 653_312, (2026, 3, 10, 16, 56)),
    file("manual.pdf", 4_194_304, (2025, 12, 5, 11, 2)),
    file("meeting-notes.docx", 48_128, (2026, 3, 18, 15, 10)),
    file("resume-alex.pdf", 131_072, (2026, 1, 20, 9, 30)),
];

/// The left panel inside a zip of receipts, the right one on a server: both open like folders.
pub fn archive_and_server(language: Language) -> App {
    let mut app = dense_showcase_app();
    let archive = match language {
        Language::German => german_name(ARCHIVE_PATH),
        _ => ARCHIVE_PATH.to_owned(),
    };
    let left = app.panel_mut_for_test(PanelSide::Left);
    left.path = PathBuf::from(&archive);
    left.archive = Some(PathBuf::from(&archive));
    left.entries = entries_of(&archive, ARCHIVE_ROWS);
    left.selection = Default::default();
    left.selected = 8;
    let right = app.panel_mut_for_test(PanelSide::Right);
    right.path = PathBuf::from(SERVER_PATH);
    right.entries = entries_of(SERVER_PATH, SERVER_ROWS);
    right.selection = Default::default();
    right.selected = 1;
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "writes docs/screenshots; run with `cargo test -p ncrs --features media-tools readme_screenshots -- --ignored`"]
    fn readme_screenshots() {
        let mut app = showcase_app();
        write_screenshot(&app, "main.png");

        drop(app.update(Message::SwitchLanguage));
        write_screenshot(&app, "main-de.png");
        drop(app.update(Message::SwitchLanguage));

        let mut menu = showcase_app();
        menu.open_volume_menu_for_test(PanelSide::Left, drives());
        write_screenshot(&menu, "drive-menu.png");

        let mut context = showcase_app();
        context.set_pointer_for_test(iced::Point::new(260.0, 150.0));
        drop(context.update(Message::Files(MenuMessage::ContextMenuAt {
            side: PanelSide::Left,
            index: 5,
        })));
        write_screenshot(&context, "context-menu.png");

        let mut delete = showcase_app();
        drop(delete.update(Message::Delete { permanent: false }));
        write_screenshot(&delete, "delete.png");

        let mut search = showcase_app();
        search.show_search_results_for_test("hello", showcase_search_results());
        write_screenshot(&search, "search.png");

        let search_filters = crate::ui_tests::search_filters_card::app_with_filters();
        write_screenshot(&search_filters, "search-filters.png");

        let filing = crate::ui_tests::settings_tab::filing_page_app();
        write_screenshot_to(&filing, OUTPUT_DIRECTORY, FILING_WINDOW_SIZE, "filing.png");

        let mut favourites = showcase_app();
        favourites.set_pointer_for_test(iced::Point::new(105.0, 58.0));
        drop(favourites.update(Message::FavouritesBar(FavouritesBarMessage::Menu(1))));
        write_screenshot(&favourites, "favourites.png");

        write_screenshot(&compare_app(), "compare.png");

        write_screenshot_to(
            &own_server_app(),
            OUTPUT_DIRECTORY,
            FILING_WINDOW_SIZE,
            "own-server.png",
        );

        let pages = Scenes::new(Language::English);
        let page_app = || showcase_app().with_window_size_for_test(FILING_WINDOW_SIZE);
        let page = |shown: &App, file_name: &str| {
            write_screenshot_to(shown, OUTPUT_DIRECTORY, FILING_WINDOW_SIZE, file_name);
        };
        page(
            &page_app().showing_notes_for_test(pages.notes()),
            "notes.png",
        );
        for (suffix, language) in [("", Language::English), ("-de", Language::German)] {
            let in_language = || page_app().in_language(language);
            page(
                &batch_rename_app(language),
                &format!("batch-rename{suffix}.png"),
            );
            page(
                &in_language().showing_monitor_for_test(monitor(FILING_WINDOW_SIZE, language)),
                &format!("monitor{suffix}.png"),
            );
            page(
                &in_language().showing_git_for_test(pages.git()),
                &format!("git{suffix}.png"),
            );
            page(
                &in_language().showing_filing_for_test(filing_tab(34, false, language)),
                &format!("filing-tab{suffix}.png"),
            );
            page(
                &in_language().showing_repos_for_test(repos_tab(language)),
                &format!("repos{suffix}.png"),
            );
            for (name, shown) in [
                (
                    "mail",
                    mail_page(
                        dense_size(localized(showcase_app(), language), language),
                        language,
                    ),
                ),
                (
                    "space",
                    space_page(dense_size(showcase_app(), language), space_tab(language)),
                ),
            ] {
                write_screenshot_to(
                    &shown,
                    OUTPUT_DIRECTORY,
                    DENSE_STORE_SIZE,
                    &format!("{name}{suffix}.png"),
                );
            }
        }
    }

    #[test]
    #[ignore = "writes docs/store-screenshots; run with `cargo test -p ncrs --features media-tools,sandbox store_screenshots -- --ignored`"]
    fn store_screenshots() {
        for (file_prefix, language) in [("en", Language::English), ("de", Language::German)] {
            let pages = Scenes::new(language);
            let paged = |app: App| {
                localized(app, language)
                    .in_language(language)
                    .with_window_size_for_test(STORE_WINDOW_SIZE)
            };

            type Scene<'a> = (&'static str, Box<dyn Fn() -> App + 'a>);
            let dense = || paged(dense_showcase_app());
            let scenes: [Scene<'_>; 10] = [
                (
                    "01-filing",
                    Box::new(|| {
                        paperwork(paged(showcase_app()), language)
                            .showing_filing_for_test(filing_tab(34, false, language))
                    }),
                ),
                (
                    "02-search",
                    Box::new(|| {
                        let base = paperwork(localized(showcase_app(), language), language);
                        dense_document_search(base, language).in_language(language)
                    }),
                ),
                (
                    "03-mail",
                    Box::new(|| {
                        let base = paperwork(localized(showcase_app(), language), language);
                        mail_page(dense_size(base, language), language)
                    }),
                ),
                (
                    "04-space",
                    Box::new(|| {
                        space_page(
                            dense_size(localized(showcase_app(), language), language),
                            store_space_tab(language),
                        )
                    }),
                ),
                (
                    "08-git",
                    Box::new(|| {
                        paged(showcase_app()).showing_git_for_test(pages.git_read_only_with_diff())
                    }),
                ),
                (
                    "09-repos",
                    Box::new(|| {
                        dense()
                            .showing_repos_for_test(repos_tab(language))
                            .in_sandbox_build_for_test()
                    }),
                ),
                (
                    "10-monitor",
                    Box::new(|| {
                        paged(showcase_app())
                            .showing_monitor_for_test(monitor(STORE_WINDOW_SIZE, language))
                    }),
                ),
                (
                    "07-compare",
                    Box::new(|| localized(compare_app(), language).in_language(language)),
                ),
                (
                    "05-notes",
                    Box::new(|| paged(showcase_app()).showing_notes_for_test(pages.notes())),
                ),
                (
                    "06-main",
                    Box::new(|| {
                        let shown = paged(archive_and_server(language));
                        with_favourites_in(shown, language, PAPER_FAVOURITES)
                    }),
                ),
            ];
            for (name, build) in scenes {
                let file_name = format!("{file_prefix}-{name}.png");
                if DENSE_STORE_SCENES.contains(&name) {
                    write_screenshot_to(&build(), STORE_DIRECTORY, DENSE_STORE_SIZE, &file_name);
                    scale_to_store_size(&format!("{STORE_DIRECTORY}/{file_name}"));
                } else {
                    write_screenshot_to(&build(), STORE_DIRECTORY, STORE_WINDOW_SIZE, &file_name);
                }
            }
        }
    }
}
