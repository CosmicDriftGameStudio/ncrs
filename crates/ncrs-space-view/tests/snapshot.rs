//! The Platz tab at the window size Marc works in, rendered headless: 70 rows, the
//! dialog, the result with a skipped row, the decide pane and the store build.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

// The CI runs `ui_tests` only on macOS, where the reference images were made.
mod ui_tests {
    use std::path::Path;

    use iced::Size;
    use iced_test::Simulator;
    use ncrs_i18n::Language;
    use ncrs_space::decide::{DownloadGroups, DownloadItem, DuplicateSet, Matched};
    use ncrs_space::{InstalledApp, VersionRelation};
    use ncrs_space_view::{
        view, Ctx, DecideKey, Done, Message, SavedPanes, SpaceKeys, SpaceStop, State, Ui, ViewCtx,
    };
    use ncrs_ui_kit::page::list_page::PageMessage;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use crate::common::{
        board_run_rows, board_scan, click, crowded_scan, ctx, item as download_named,
        load_downloads, log_lines, log_of, now, path, press, result_tab, send, tab, GB, HOME,
    };

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    fn with_simulator<R>(
        state: &State,
        app: &Ctx,
        ask: impl FnOnce(&mut Simulator<'_, Message>) -> R,
    ) -> R {
        with_simulator_sized(state, app, WINDOW, |mut simulator| ask(&mut simulator))
    }

    fn with_simulator_sized<R>(
        state: &State,
        app: &Ctx,
        window: Size,
        ask: impl FnOnce(Simulator<'_, Message>) -> R,
    ) -> R {
        let palette = ThemePreset::Cosmic.palette();
        let keys = SpaceKeys::defaults_for(true);
        let ctx = ViewCtx {
            panes: app.panes,
            lang: Language::German,
            palette: &palette,
            window,
            keys: &keys,
            home: Path::new(HOME),
            now: now(),
            store_build: app.store_build,
            processes_known: app.processes_known,
            trash_can_purge: app.trash_can_purge,
            can_undo_trash: app.can_undo_trash,
            failure: None,
            warn_from_percent: 90,
            open_key: Some(if cfg!(target_os = "macos") {
                "\u{2318}\u{2325}P"
            } else {
                "Ctrl+Alt+P"
            }),
        };
        let simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            window,
            view(state, ctx).map(|message: Message| message),
        );
        ask(simulator)
    }

    /// What the view sends when the row under the cursor is clicked twice.
    fn double_clicked(state: &State, app: &Ctx) -> Vec<Message> {
        with_simulator_sized(state, app, WINDOW, |mut simulator| {
            for _ in 0..2 {
                let row = iced::widget::Id::new(ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID);
                simulator.click(row).unwrap();
            }
            simulator.into_messages().collect()
        })
    }

    #[test]
    fn a_double_click_on_a_row_of_the_overview_opens_it() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, click("/Users/marc/.cargo-target/ncrs"), &app);

        let sent = double_clicked(&state, &app);

        let row = SpaceStop::Row(path("/Users/marc/.cargo-target/ncrs"));
        let opened = Message::Page(PageMessage::Opened(row));
        assert!(sent.contains(&opened), "{sent:?}");
    }

    #[test]
    fn a_double_click_on_an_item_of_the_decide_pane_opens_it() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, click(&format!("{HOME}/Downloads")), &app);
        press(&mut state, "enter", &app);
        let first = download_named("a.pdf", GB);
        let line = DecideKey::Item(first.path.clone());
        let groups = DownloadGroups {
            untouched_year: vec![first],
            ..DownloadGroups::default()
        };
        load_downloads(&mut state, groups, &app);
        let pressed = PageMessage::Pressed(line.clone());
        send(&mut state, Message::Pane(pressed), &app);

        let sent = double_clicked(&state, &app);

        let opened = Message::Pane(PageMessage::Opened(line));
        assert!(sent.contains(&opened), "{sent:?}");
    }

    fn matches_picture(state: &State, app: &Ctx, reference: &str) -> bool {
        with_simulator(state, app, |simulator| {
            simulator
                .snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_reference_image(reference)
                .unwrap()
        })
    }

    #[test]
    fn space_overview() {
        let app = ctx();
        let (state, _) = tab(board_scan(true), &app);
        assert!(state.rows().len() >= 12, "{} rows", state.rows().len());
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-overview"
        ));
    }

    #[test]
    fn space_overview_with_the_cursor_on_a_row() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, click("/Users/marc/.cargo-target/ncrs"), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-overview-cursor"
        ));
    }

    #[test]
    fn space_overview_with_a_filter_that_nothing_matches() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        press(&mut state, "/", &app);
        let typed = PageMessage::Typed("no such folder".to_owned());
        send(&mut state, Message::Page(typed), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-filter-no-hit"
        ));
    }

    #[test]
    fn space_overview_with_the_menu_of_a_row() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, click("/Users/marc/.cargo-target/ncrs"), &app);
        press(&mut state, "menu", &app);
        // What the page measures once the row is on the screen.
        let row = with_simulator(&state, &app, |simulator| {
            simulator
                .find(iced::widget::Id::new(
                    ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID,
                ))
                .unwrap()
                .bounds()
        });
        let measured = PageMessage::MenuMeasured(Some(row));
        send(&mut state, Message::Page(measured), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-row-menu"
        ));
    }

    #[test]
    fn space_result_while_the_bar_beside_the_list_has_the_keys() {
        let app = ctx();
        let mut state = result_tab(&app);
        press(&mut state, "tab", &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-result-bar-keys"
        ));
    }

    #[test]
    fn space_measuring_before_the_first_row() {
        let app = ctx();
        let (state, _task) = ncrs_space_view::open(&app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-measuring-empty"
        ));
    }

    #[test]
    fn space_rules_view() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, Message::Ui(Ui::ShowRules), &app);
        assert!(matches_picture(&state, &app, "tests/snapshots/space-rules"));
    }

    #[test]
    fn space_confirm() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, Message::Ui(Ui::DeleteSafe), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-confirm"
        ));
    }

    #[test]
    fn space_confirm_without_process_list_in_the_store_build() {
        let mut app = ctx();
        app.store_build = true;
        app.processes_known = false;
        let (mut state, _) = tab(board_scan(false), &app);
        send(&mut state, Message::Ui(Ui::DeleteSafe), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-confirm-store"
        ));
    }

    fn measured_after_run(free: u64) -> std::sync::Arc<ncrs_space::Scan> {
        let mut scan = (*board_scan(true)).clone();
        scan.volume.available = free;
        std::sync::Arc::new(scan)
    }

    #[test]
    fn space_result_with_a_skipped_row() {
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, Message::Ui(Ui::DeleteSafe), &app);
        send(&mut state, Message::Ui(Ui::Answered(true)), &app);
        let run = state.running().unwrap().run;
        let rows = board_run_rows();
        let freed: u64 = rows
            .iter()
            .filter_map(|row| row.outcome.as_ref().ok())
            .sum();
        let free_after = 78 * GB + freed;
        let lines = log_lines(&rows);
        send(
            &mut state,
            Message::Done(Done::RunFinished(ncrs_space_view::Finished {
                run,
                log: log_of(rows),
                free_after: Some(free_after),
                log_error: None,
            })),
            &app,
        );
        send(&mut state, Message::Done(Done::LogRead(lines)), &app);
        let again = state.scan_run();
        send(
            &mut state,
            Message::Done(Done::Scanned {
                run: again,
                scan: Some(measured_after_run(free_after)),
            }),
            &app,
        );
        send(
            &mut state,
            click("/Users/marc/Library/Caches/Homebrew"),
            &app,
        );
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-result"
        ));
    }

    /// 60 entries of a Downloads folder, in the groups the decide pane shows.
    fn downloads_groups() -> DownloadGroups {
        const MB: u64 = 1_000_000;
        let item = |name: &str, megabytes: u64, days: u64| DownloadItem {
            path: path(&format!("{HOME}/Downloads/{name}")),
            size: megabytes * MB,
            modified: Some(now() - std::time::Duration::from_secs(days * 86_400)),
            touched: None,
            last_opened: Some(now() - std::time::Duration::from_secs(days * 86_400)),
            open_count: Some(1),
            is_folder: false,
        };
        let installed_of = |name: &str,
                            megabytes: u64,
                            days: u64,
                            installed_app: &str,
                            version: Option<&str>,
                            relation: VersionRelation| {
            let at = path(&format!("/Applications/{installed_app}.app"));
            Matched {
                item: item(name, megabytes, days),
                with: at.clone(),
                installed: Some(InstalledApp {
                    path: at,
                    version: version.map(str::to_owned),
                    installer_version: None,
                    relation,
                }),
            }
        };
        let unpacked_of = |name: &str, megabytes: u64, days: u64| Matched {
            item: item(name, megabytes, days),
            with: path(&format!(
                "{HOME}/Downloads/{}",
                name.trim_end_matches(".zip")
            )),
            installed: None,
        };
        let copy_of = |name: &str, megabytes: u64, days: u64, folder: &str| {
            let mut kept = item(name, megabytes, days);
            kept.path = path(&format!("{HOME}/Documents/{folder}/{name}"));
            DuplicateSet {
                keep: kept,
                extra: vec![item(name, megabytes, days)],
            }
        };
        let hetzner_invoice = {
            let mut set = copy_of("Rechnung-Hetzner-2026-10.pdf", 0, 25, "Rechnungen/2026");
            set.keep.size = 180_000;
            for twin in &mut set.extra {
                twin.size = 180_000;
            }
            set
        };
        let groups = DownloadGroups {
            installed: vec![
                installed_of(
                    "Xcode_17.xip",
                    9_800,
                    71,
                    "Xcode",
                    Some("17.0"),
                    VersionRelation::Same,
                ),
                installed_of(
                    "Docker.dmg",
                    1_900,
                    178,
                    "Docker Desktop",
                    None,
                    VersionRelation::Same,
                ),
                installed_of(
                    "gitkraken-amd64.tar.gz",
                    260,
                    230,
                    "GitKraken",
                    None,
                    VersionRelation::Unknown,
                ),
                installed_of(
                    "ncrs-1.6.0.dmg",
                    48,
                    6,
                    "ncrs",
                    Some("1.7.1"),
                    VersionRelation::InstalledNewer,
                ),
            ],
            unpacked: [
                ("qwen2.5-7b-gguf.zip", 2_100, 89),
                ("Brother-Scans-2025-09.zip", 1_600, 421),
                ("Steuer-2024-Belege.zip", 880, 258),
                ("llama.cpp-b4521-macos-arm64.zip", 412, 142),
                ("ncrs-testbaum.zip", 230, 26),
                ("pdfium-mac-arm64.tgz", 28, 39),
                ("JetBrainsMono-2.304.zip", 6, 358),
                ("a1.zip", 400, 120),
                ("a2.zip", 300, 120),
                ("a3.zip", 200, 120),
                ("a4.zip", 100, 120),
                ("a5.zip", 100, 120),
            ]
            .map(|(name, megabytes, days)| unpacked_of(name, megabytes, days))
            .to_vec(),
            duplicates: vec![
                copy_of("IMG_4412.MOV", 1_200, 463, "Urlaub-2025"),
                copy_of("ncrs-trailer-v3.mp4", 420, 5, "ncrs/trailer"),
                copy_of("Mietvertrag-Scan.pdf", 14, 567, "Wohnung"),
                copy_of("Kontoauszug-2026-09.pdf", 2, 55, "Bank/2026"),
                hetzner_invoice,
                copy_of("b1.pdf", 115, 20, "Rechnungen/2026"),
                copy_of("b2.pdf", 115, 20, "Rechnungen/2026"),
                copy_of("b3.pdf", 115, 20, "Rechnungen/2026"),
                copy_of("b4.pdf", 115, 20, "Rechnungen/2026"),
            ],
            untouched_year: [
                ("ubuntu-24.04-desktop-arm64.iso", 3_100, 939),
                ("Win11_ARM64_Insider.vhdx", 2_400, 800),
                ("Konferenz-Talk-2024.mov", 1_300, 781),
            ]
            .into_iter()
            .map(|(name, megabytes, days)| item(name, megabytes, days))
            .chain((0..28).map(|place| item(&format!("alt-{place}.pdf"), 107, 420 + place)))
            .collect(),
            rest: (0..12)
                .map(|place| item(&format!("rest-{place}.txt"), 390, 30 + place))
                .collect(),
            ..DownloadGroups::default()
        };
        groups
    }

    #[test]
    fn space_decide_pane() {
        let mut app = ctx();
        app.trash_can_purge = true;
        let (mut state, _) = tab(board_scan(true), &app);
        send(&mut state, click(&format!("{HOME}/Downloads")), &app);
        press(&mut state, "enter", &app);
        let groups = downloads_groups();
        load_downloads(&mut state, groups, &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-decide"
        ));
    }

    #[test]
    fn space_measuring_with_rows() {
        let app = ctx();
        let (mut state, _task) = ncrs_space_view::open(&app);
        let run = state.scan_run();
        for entry in board_scan(true).entries.iter().take(8) {
            send(
                &mut state,
                Message::Done(Done::ScanFound {
                    run,
                    entry: Box::new(entry.clone()),
                }),
                &app,
            );
        }
        send(
            &mut state,
            Message::Done(Done::ScanProgress {
                run,
                progress: ncrs_space::MeasureProgress {
                    bytes: 162 * GB,
                    ..ncrs_space::MeasureProgress::default()
                },
            }),
            &app,
        );
        assert!(state.is_measuring());
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-measuring-with-rows"
        ));
    }

    #[test]
    fn space_measuring_with_progress() {
        let app = ctx();
        let (mut state, _task) = ncrs_space_view::open(&app);
        let run = state.scan_run();
        for entry in board_scan(true).entries.iter().take(8) {
            send(
                &mut state,
                Message::Done(Done::ScanFound {
                    run,
                    entry: Box::new(entry.clone()),
                }),
                &app,
            );
        }
        send(
            &mut state,
            Message::Done(Done::ScanProgress {
                run,
                progress: ncrs_space::MeasureProgress {
                    bytes: 149 * GB,
                    done: 23,
                    total: 112,
                    current: Some(path("/Users/marc/code/foo/target")),
                    ..ncrs_space::MeasureProgress::default()
                },
            }),
            &app,
        );
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-measuring-with-progress"
        ));
    }

    /// 24 entries: the small ones of the safe group and of the others fold into one line each.
    fn dense_scan() -> std::sync::Arc<ncrs_space::Scan> {
        use crate::common::{catalog, decide, in_use, scan_of, worktree};
        use ncrs_space::CatalogId;
        const MB: u64 = 1_000_000;
        let mut entries = vec![
            catalog(
                "/Users/marc/.cargo-target/ncrs",
                CatalogId::CargoTarget,
                40 * GB,
            ),
            catalog("/Users/marc/.yarn/cache", CatalogId::Yarn, 6 * GB),
            catalog(
                "/Users/marc/Library/Caches/Homebrew",
                CatalogId::AppCache("Homebrew"),
                3 * GB,
            ),
            catalog("/Users/marc/.npm/_cacache", CatalogId::Npm, 2 * GB),
        ];
        for (place, name) in [
            "go-build",
            "typescript",
            "node-gyp",
            "pypoetry",
            "Cypress",
            "uv",
        ]
        .into_iter()
        .enumerate()
        {
            entries.push(catalog(
                &format!("/Users/marc/Library/Caches/{name}"),
                CatalogId::AppCache(name),
                (place as u64 + 2) * 10 * MB,
            ));
        }
        for (place, gigabytes) in [11, 7, 5].into_iter().enumerate() {
            entries.push(worktree(
                &format!("/Users/marc/code/ncrs/.wt/old-{place}"),
                &format!("feat/old-{place}"),
                gigabytes * GB,
            ));
        }
        for place in 0..4 {
            entries.push(worktree(
                &format!("/Users/marc/code/ncrs/.wt/tiny-{place}"),
                &format!("fix/tiny-{place}"),
                (place + 1) * 12 * MB,
            ));
        }
        entries.push(decide("/Users/marc/Downloads/Setup.dmg", 3 * GB));
        entries.push(decide("/Users/marc/Movies", 30 * GB));
        entries.push(decide("/Users/marc/Documents/archive", 8 * GB));
        entries.push(in_use(
            "/Users/marc/.gradle",
            CatalogId::Gradle,
            5 * GB,
            "gradle",
        ));
        entries.push(in_use("/Users/marc/.bun", CatalogId::Bun, GB, "bun"));
        scan_of(entries, true)
    }

    #[test]
    fn space_result_with_the_hermes_pane_and_the_log_dragged_large() {
        let mut app = ctx();
        app.panes = SavedPanes {
            side: None,
            detail: Some(760),
            log: Some(420),
        };
        let state = result_tab(&app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-result-panes-large"
        ));
    }

    #[test]
    fn space_decide_with_both_side_panes_dragged_large() {
        let mut app = ctx();
        app.panes = SavedPanes {
            side: Some(520),
            detail: Some(620),
            log: None,
        };
        let (mut state, _) = tab(crowded_scan(true), &app);
        send(&mut state, click(&format!("{HOME}/Downloads")), &app);
        press(&mut state, "enter", &app);
        load_downloads(&mut state, downloads_groups(), &app);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-decide-panes-large"
        ));
    }

    #[test]
    fn space_finished_dense() {
        let app = ctx();
        let (mut state, _) = tab(dense_scan(), &app);
        assert_eq!(state.group_parts(ncrs_space::Group::Safe).small.len(), 6);
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-finished-dense"
        ));
        send(
            &mut state,
            Message::Page(PageMessage::Folded(SpaceStop::Small(
                ncrs_space::Group::Safe,
            ))),
            &app,
        );
        assert!(matches_picture(
            &state,
            &app,
            "tests/snapshots/space-finished-dense-open"
        ));
    }

    #[test]
    fn the_list_of_a_result_is_exactly_its_minimum_after_the_log_is_pulled_all_the_way_up() {
        let mut app = ctx();
        app.panes = SavedPanes {
            log: Some(u16::MAX),
            ..app.panes
        };
        let state = result_tab(&app);
        for window in [WINDOW, Size::new(1100.0, 700.0), Size::new(900.0, 560.0)] {
            let list = with_simulator_sized(&state, &app, window, |mut simulator| {
                simulator
                    .find(iced::widget::Id::new(ncrs_space_view::LIST_ID))
                    .unwrap()
                    .bounds()
                    .height
            });
            // The log took all it may: the list is at its minimum, not smaller (the room the page
            // keeps besides the list is too small) and not bigger (it is too large).
            let minimum = ncrs_ui_kit::theme::size::MIDDLE_MIN_ROWS;
            assert!(
                (minimum..minimum + 1.0).contains(&list),
                "the list is {list} px high at {window:?}, it should be {minimum}"
            );
        }
    }

    #[test]
    fn the_result_hides_the_delete_and_remove_buttons_of_the_head() {
        use ncrs_i18n::Msg;
        let app = ctx();
        let (mut state, _) = tab(board_scan(true), &app);
        let safe_bytes = state.ticked_bytes(ncrs_space::Group::Safe);
        assert!(safe_bytes > 0);
        let delete = Language::German.text(Msg::SpaceDeleteChosen).to_owned();
        assert!(with_simulator(&state, &app, |simulator| simulator
            .find(delete.as_str())
            .is_ok()));
        send(&mut state, Message::Ui(Ui::DeleteSafe), &app);
        send(&mut state, Message::Ui(Ui::Answered(true)), &app);
        let run = state.running().unwrap().run;
        send(
            &mut state,
            Message::Done(Done::RunFinished(ncrs_space_view::Finished {
                run,
                log: log_of(Vec::new()),
                free_after: None,
                log_error: None,
            })),
            &app,
        );
        assert!(state.result().is_some());
        assert!(!with_simulator(&state, &app, |simulator| simulator
            .find(delete.as_str())
            .is_ok()));
        let rescan = Language::German.text(Msg::SpaceRescan);
        assert!(with_simulator(&state, &app, |simulator| simulator
            .find(rescan)
            .is_ok()));
    }
}

mod measuring_summary {
    use std::path::Path;

    use iced::Size;
    use iced_test::Simulator;
    use ncrs_i18n::{fill_template, Language, Msg};
    use ncrs_space_view::{open, view, Done, Message, SpaceKeys, ViewCtx};
    use ncrs_ui_kit::format::size_compact_gb;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::native_separators;

    use crate::common::{ctx, HOME};

    #[test]
    fn while_measuring_the_head_says_how_far_and_on_which_folder_and_claims_no_result() {
        let app = ctx();
        let (mut state, _task) = open(&app);
        let run = state.scan_run();
        let bytes = 3 * crate::common::GB;
        let progress = ncrs_space::MeasureProgress {
            bytes,
            done: 23,
            total: 112,
            current: Some(
                Path::new(&native_separators("/Users/marc/code/foo/target")).to_path_buf(),
            ),
            ..ncrs_space::MeasureProgress::default()
        };
        crate::common::send(
            &mut state,
            Message::Done(Done::ScanProgress { run, progress }),
            &app,
        );
        let palette = ThemePreset::Cosmic.palette();
        let keys = SpaceKeys::defaults_for(true);
        let view_ctx = ViewCtx {
            panes: ncrs_space_view::SavedPanes::default(),
            lang: Language::German,
            palette: &palette,
            window: Size::new(1740.0, 1130.0),
            keys: &keys,
            home: Path::new(HOME),
            now: crate::common::now(),
            store_build: app.store_build,
            processes_known: app.processes_known,
            trash_can_purge: app.trash_can_purge,
            can_undo_trash: app.can_undo_trash,
            failure: None,
            warn_from_percent: 90,
            open_key: None,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings::default(),
            Size::new(1740.0, 1130.0),
            view(&state, view_ctx).map(|message: Message| message),
        );
        let status = fill_template(
            Language::German.text(Msg::SpaceSummaryMeasuring),
            &[("{size}", &size_compact_gb(bytes, Language::German))],
        );
        let has_status = simulator.find(status.as_str()).is_ok();
        assert!(has_status);
        let step = fill_template(
            Language::German.text(Msg::SpaceSummaryStepAt),
            &[
                ("{done}", "23"),
                ("{total}", "112"),
                ("{path}", &native_separators("~/code/foo/target")),
            ],
        );
        let has_step = simulator.find(step.as_str()).is_ok();
        assert!(has_step);
        let claim = Language::German.text(Msg::SpacePaneTitle);
        let has_claim = simulator.find(claim).is_ok();
        assert!(!has_claim);
    }
}
