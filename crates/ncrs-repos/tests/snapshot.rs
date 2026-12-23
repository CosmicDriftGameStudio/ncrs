//! The Repos tab at the window size Marc works in, rendered headless: the
//! list with 36 repositories and the same list after a bulk run.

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
    use std::time::Duration;

    use iced::{Point, Rectangle, Size};
    use iced_test::Simulator;
    use ncrs_git::askpass::{AskRequest, PromptKind};
    use ncrs_git::{
        ActionError, CleanupBranch, CleanupList, CleanupReason, CleanupReport, CleanupRow,
        CleanupTarget, KeepReason, Kept, UndoAction, UndoRecord, UndoSummary,
    };
    use ncrs_i18n::Language;
    use ncrs_repos::{
        view, BulkAction, CleanupDone, CleanupMessage, Done, Executed, GroupKey, Line, Message,
        Offer, Outcome, Pick, Reading, RepoStop, ReposKeys, SavedPanes, Scan, SkipReason, State,
        Ui, ViewCtx,
    };
    use ncrs_ui_kit::page::list_page::PageMessage;
    use ncrs_ui_kit::page::test_support::WINDOW;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use ncrs_ui_kit::theme::{size, spacing};

    use crate::common::{
        done, fixture, now, read, repo, summary, ui, with_worktree, Fixture, HOME,
    };

    const FIRST_ROW_TOP: f32 =
        size::HEADER + spacing::HEAD_GAP + size::HEADER + size::COLUMN_HEADER + size::SECTION_HEAD;
    const NAMES: [&str; 60] = [
        "ncrs",
        "ncrs-web",
        "kumiko",
        "kumiko-studio",
        "solon",
        "infra",
        "infra-docs",
        "space-conquest",
        "cosmic-site",
        "agent-config",
        "dotfiles",
        "homebrew-tap",
        "photo-sorter",
        "invoice-parser",
        "iced-playground",
        "terraform-modules",
        "k8s-manifests",
        "runbooks",
        "blog",
        "fonts",
        "scan-archive",
        "tax-2025",
        "recipes",
        "garden-planner",
        "weather-bot",
        "mail-rules",
        "home-assistant",
        "backup-scripts",
        "notes-sync",
        "pdf-tools",
        "keyboard-layouts",
        "game-jam-2026",
        "shader-lab",
        "ledger",
        "calendar-sync",
        "budget-planner",
        "cli-toolbox",
        "docker-images",
        "email-templates",
        "font-subsetter",
        "git-hooks",
        "hugo-theme",
        "icon-set",
        "jenkins-migration",
        "kiosk-display",
        "log-shipper",
        "metrics-board",
        "nginx-configs",
        "ocr-experiments",
        "price-watch",
        "qr-labels",
        "rust-katas",
        "sensor-hub",
        "terminal-themes",
        "uptime-probe",
        "vault-notes",
        "wiki-export",
        "zig-playground",
        "old-website",
        "thesis",
    ];

    fn crowded() -> Fixture {
        let mut fixture = fixture(&NAMES, 5);
        for (index, name) in NAMES.iter().enumerate() {
            let behind = if index % 4 == 1 {
                (index % 7) as u32 + 1
            } else {
                0
            };
            let ahead = if index % 9 == 3 { 2 } else { 0 };
            let changed = if index % 5 == 2 { index % 11 + 1 } else { 0 };
            let mut base = summary(behind, ahead, changed);
            base.fetched_at = Some(now() - Duration::from_secs(60 * (index as u64 * 37 + 5)));
            if index % 6 == 0 {
                base.branch = Some("feature/rebindable-keys".to_owned());
            }
            if *name == "ncrs" {
                base = with_worktree(base, "ncrs-1-8-0", "feat/1-8-0");
            }
            fixture.reading(name, read(base));
        }
        fixture.reading("old-website", Reading::Gone);
        fixture.reading("thesis", Reading::Gone);
        fixture
    }

    fn with_simulator<R>(state: &State, ask: impl FnOnce(&mut Simulator<'_, Message>) -> R) -> R {
        with_panes(state, SavedPanes::default(), ask)
    }

    fn with_panes<R>(
        state: &State,
        panes: SavedPanes,
        ask: impl FnOnce(&mut Simulator<'_, Message>) -> R,
    ) -> R {
        let palette = ThemePreset::Cosmic.palette();
        let keys = ReposKeys::defaults_for(true);
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::English,
            palette: &palette,
            window: WINDOW,
            keys: &keys,
            home: Some(Path::new(HOME)),
            now: now(),
            actions_available: true,
            settings: &ncrs_config::repos::ReposSettings::default(),
            panes,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(state, ctx).map(|message: Message| message),
        );
        ask(&mut simulator)
    }

    fn matches_picture(state: &State, reference: &str) -> bool {
        with_simulator(state, |simulator| {
            simulator
                .snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_reference_image(reference)
                .unwrap()
        })
    }

    fn matches_picture_in(state: &State, panes: SavedPanes, reference: &str) -> bool {
        with_panes(state, panes, |simulator| {
            simulator
                .snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_reference_image(reference)
                .unwrap()
        })
    }

    fn shows_text(state: &State, text: &str) -> bool {
        with_simulator(state, |simulator| simulator.find(text).is_ok())
    }

    #[test]
    fn repos_list_full() {
        let fixture = crowded();
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-list-full"
        ));
    }

    #[test]
    fn repos_menu_opened_from_the_keyboard() {
        let mut fixture = crowded();
        fixture.press("menu");
        // The place the page measures once it is on the screen.
        let row = Rectangle::new(
            Point::new(24.0, FIRST_ROW_TOP),
            Size::new(1692.0, size::REPO_ROW),
        );
        fixture.page(PageMessage::MenuMeasured(Some(row)));
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-menu"
        ));
    }

    #[test]
    fn repos_list_marked_with_a_folded_group() {
        let mut fixture = crowded();
        for name in ["kumiko", "solon", "infra", "dotfiles"] {
            fixture.tick(name);
        }
        fixture.page(PageMessage::Folded(RepoStop::Group(GroupKey::Favourites)));
        fixture.click("dotfiles");
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-list-marked"
        ));
    }

    #[test]
    fn repos_run_result() {
        let mut fixture = crowded();
        for name in NAMES.iter().take(22) {
            fixture.tick(name);
        }
        fixture.send(ui(Ui::Bulk(BulkAction::Both)));
        let targets = fixture.state.run().unwrap().targets().to_vec();
        for (index, path) in targets.into_iter().enumerate() {
            let outcome = match index % 6 {
                0 => Outcome::Updated { behind: 3 },
                1 => Outcome::AlreadyCurrent,
                2 => Outcome::Skipped(SkipReason::LocalChanges(4)),
                3 => Outcome::NoAccess {
                    remote: "origin".to_owned(),
                },
                4 => Outcome::Switched {
                    from: "feature/rebindable-keys".to_owned(),
                    to: "main".to_owned(),
                    behind: 2,
                    pulled: true,
                },
                _ => Outcome::Failed {
                    last_line: "fatal: unable to access the remote".to_owned(),
                },
            };
            fixture.send(done(Done::StepDone(
                path,
                Box::new(Executed {
                    outcome,
                    ran: Vec::new(),
                    after: None,
                }),
            )));
        }
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-run-result"
        ));
    }

    #[test]
    fn a_row_outside_the_run_shows_no_cleanable_number_while_a_result_is_open() {
        let mut fixture = crowded();
        fixture.send(done(Done::CleanableRead(repo("ncrs-web"), Some(4242))));
        assert!(shows_text(&fixture.state, "4242"));

        fixture.tick("ncrs");
        fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
        fixture.send(done(Done::StepDone(
            repo("ncrs"),
            Box::new(Executed {
                outcome: Outcome::AlreadyCurrent,
                ran: Vec::new(),
                after: None,
            }),
        )));
        assert!(!shows_text(&fixture.state, "4242"));

        fixture.send(ui(Ui::CloseResult));
        assert!(shows_text(&fixture.state, "4242"));
    }

    #[test]
    fn a_handle_with_the_keys_names_the_keys_that_move_it() {
        let mut fixture = crowded();
        fixture.tick("ncrs");
        fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
        fixture.press("tab");
        for text in ["⇧↑↓", "height", "default height", "to the list"] {
            assert!(shows_text(&fixture.state, text), "{text}");
        }
    }

    #[test]
    fn the_status_bar_names_only_the_keys_that_work() {
        let mut full = crowded();
        assert!(shows_text(&full.state, "favorite on/off"));
        assert!(!shows_text(&full.state, "next area"));
        assert!(shows_text(&full.state, "open"));
        full.press("home");
        assert!(full.state.cursor().is_none(), "on the head of a group");
        assert!(!shows_text(&full.state, "open"));
        full.page(PageMessage::Typed("wetter".to_owned()));
        full.press("enter");
        assert!(shows_text(&full.state, "search"));
        assert!(!shows_text(&full.state, "favorite on/off"));
        assert!(shows_text(&full.state, "back"));
        full.send(ui(Ui::Cleanup(CleanupMessage::Open)));
        assert!(!shows_text(&full.state, "back"), "Escape closes the pane");
        let job = full.state.job;
        full.send(done(Done::CredentialAsked(AskRequest {
            id: 1,
            job,
            prompt: "Trust this server?".to_owned(),
            kind: PromptKind::Confirm,
        })));
        assert!(shows_text(&full.state, "cancels"));
        assert!(!shows_text(&full.state, "next button"));
    }

    #[test]
    fn a_question_over_a_running_clone_names_its_keys() {
        let mut fixture = crowded();
        fixture.send(ui(Ui::CloneOpen));
        fixture.send(ui(Ui::CloneUrlChanged(
            "git@example.com:a/b.git".to_owned(),
        )));
        fixture.send(ui(Ui::CloneTargetPicked(std::env::temp_dir())));
        fixture.send(ui(Ui::CloneRun));
        assert!(fixture.state.clone_draft().unwrap().running);
        assert!(!shows_text(&fixture.state, "cancels"));
        let job = fixture.state.job;
        fixture.send(done(Done::CredentialAsked(AskRequest {
            id: 1,
            job,
            prompt: "Trust this server?".to_owned(),
            kind: PromptKind::Confirm,
        })));
        assert!(shows_text(&fixture.state, "cancels"));
    }

    #[test]
    fn repos_run_in_progress() {
        let mut fixture = crowded();
        fixture.ctx.settings.concurrency = 4;
        for name in NAMES.iter().take(12) {
            fixture.tick(name);
        }
        fixture.send(ui(Ui::Bulk(BulkAction::Fetch)));
        let first = fixture
            .state
            .run()
            .unwrap()
            .targets()
            .first()
            .cloned()
            .unwrap();
        fixture.send(done(Done::StepDone(
            first,
            Box::new(Executed {
                outcome: Outcome::Updated { behind: 2 },
                ran: Vec::new(),
                after: None,
            }),
        )));
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-run-progress"
        ));
    }

    const CLEANED: [&str; 6] = ["ncrs", "kumiko", "solon", "infra", "dotfiles", "blog"];

    fn branch(name: &str, reason: CleanupReason) -> CleanupBranch {
        CleanupBranch {
            name: name.to_owned(),
            sha: "abc".to_owned(),
            reason,
            upstream: Some(format!("origin/{name}")),
            tip_time: 0,
            remote_tip: (reason == CleanupReason::InDefault).then(|| "def".to_owned()),
        }
    }

    fn offered(repo_index: usize) -> Scan {
        let reasons = [CleanupReason::InDefault, CleanupReason::UpstreamGone];
        let count = 3 + repo_index * 2;
        Scan {
            list: CleanupList {
                branches: reasons
                    .into_iter()
                    .cycle()
                    .take(count)
                    .enumerate()
                    .map(|(index, reason)| {
                        branch(&format!("feature/step-{repo_index}-{index}"), reason)
                    })
                    .collect(),
                worktrees: Vec::new(),
                kept: vec![
                    Kept {
                        name: "wip/parser".to_owned(),
                        is_worktree: false,
                        why: KeepReason::Unpushed { commits: 3 },
                    },
                    Kept {
                        name: "/Users/marc/code/ncrs/.wt/parser".to_owned(),
                        is_worktree: true,
                        why: KeepReason::WorktreeChanges { count: 3 },
                    },
                    Kept {
                        name: "release/1.7".to_owned(),
                        is_worktree: false,
                        why: KeepReason::NotMerged,
                    },
                ],
            },
            default_branch: Some("main".to_owned()),
            fetch_error: None,
        }
    }

    fn cleanup_fixture() -> Fixture {
        let mut fixture = crowded();
        for name in CLEANED {
            fixture.tick(name);
        }
        fixture.send(ui(Ui::Cleanup(CleanupMessage::Open)));
        fixture
    }

    fn pane_order(fixture: &Fixture) -> Vec<std::path::PathBuf> {
        fixture.state.cleanup.as_ref().unwrap().order.clone()
    }

    /// Reads come back in the order they were started.
    fn answer_reads(fixture: &mut Fixture, up_to: usize) {
        let generation = fixture.state.cleanup_generation;
        for (index, path) in pane_order(fixture).into_iter().enumerate().take(up_to) {
            fixture.send(Message::Done(Done::Cleanup(CleanupDone::Scanned(
                generation,
                path,
                Box::new(Ok(offered(index))),
            ))));
        }
    }

    #[test]
    fn enter_in_the_pane_shows_the_question_with_its_numbers() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 6);
        fixture.press("enter");
        assert!(shows_text(&fixture.state, "Delete 48 in 6 repos?"));
        fixture.press("esc");
        assert!(!shows_text(&fixture.state, "Delete 48 in 6 repos?"));
    }

    #[test]
    fn an_empty_list_says_why() {
        let mut nothing_yet = fixture(&[], 0);
        assert!(matches_picture(
            &nothing_yet.state,
            "tests/snapshots/repos-empty-nothing-yet"
        ));
        nothing_yet.ctx.settings.sources = vec![nothing_yet.dir.path().to_path_buf()];
        nothing_yet.send(ui(Ui::ScanNow));
        assert!(matches_picture(
            &nothing_yet.state,
            "tests/snapshots/repos-empty-scanning"
        ));

        let mut filtered = crowded();
        filtered.page(PageMessage::Typed("wetter".to_owned()));
        assert!(matches_picture(
            &filtered.state,
            "tests/snapshots/repos-empty-filter"
        ));

        let mut all_done = fixture(&NAMES, 5);
        for name in NAMES {
            all_done.reading(name, read(summary(0, 0, 0)));
        }
        all_done.send(ui(Ui::OnlyNeedingActionToggled));
        assert!(matches_picture(
            &all_done.state,
            "tests/snapshots/repos-empty-no-action"
        ));
    }

    #[test]
    fn repos_filter_has_the_keys() {
        let mut fixture = crowded();
        fixture.press("/");
        fixture.page(PageMessage::Typed("in".to_owned()));
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-filter"
        ));
    }

    #[test]
    fn repos_bar_beside_the_cleanup_has_the_keys() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 6);
        fixture.press("shift+tab");
        assert!(matches_picture(&fixture.state, "tests/snapshots/repos-bar"));
    }

    #[test]
    fn repos_cleanup_question() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 6);
        fixture.send(ui(Ui::Cleanup(CleanupMessage::ToggleRemote)));
        fixture.press("enter");
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-cleanup-question"
        ));
    }

    #[test]
    fn repos_cleanup_ready_with_mixed_ticks() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 6);
        let tick = |line| Message::Pane(PageMessage::Ticked(line));
        fixture.send(tick(Line::Group(repo("kumiko"))));
        let solon = pane_order(&fixture)
            .iter()
            .position(|path| *path == repo("solon"))
            .unwrap();
        for index in [1, 3] {
            fixture.send(tick(Line::Item(Pick {
                repo: repo("solon"),
                offer: Offer::Branch(format!("feature/step-{solon}-{index}")),
            })));
        }
        let first = Line::Group(repo("blog"));
        fixture.send(Message::Pane(PageMessage::Pressed(first)));
        fixture.send(ui(Ui::Cleanup(CleanupMessage::ToggleRemote)));
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-cleanup-ready"
        ));
    }

    #[test]
    fn repos_cleanup_dragged_wide_narrows_the_list_columns() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 6);
        let panes = SavedPanes {
            cleanup: Some(1000),
            ..SavedPanes::default()
        };
        assert!(matches_picture_in(
            &fixture.state,
            panes,
            "tests/snapshots/repos-cleanup-wide"
        ));
    }

    #[test]
    fn repos_log_dragged_high_shows_the_latest_lines() {
        let mut fixture = crowded();
        for name in NAMES.iter().take(10) {
            fixture.tick(name);
        }
        fixture.send(ui(Ui::Bulk(BulkAction::Both)));
        let targets = fixture.state.run().unwrap().targets().to_vec();
        for path in targets {
            fixture.send(done(Done::StepDone(
                path,
                Box::new(Executed {
                    outcome: Outcome::AlreadyCurrent,
                    ran: Vec::new(),
                    after: None,
                }),
            )));
        }
        let panes = SavedPanes {
            log: Some(300),
            ..SavedPanes::default()
        };
        assert!(matches_picture_in(
            &fixture.state,
            panes,
            "tests/snapshots/repos-log-high"
        ));
    }

    #[test]
    fn repos_cleanup_while_fetching() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 2);
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-cleanup-fetching"
        ));
    }

    #[test]
    fn repos_cleanup_result_with_one_error() {
        let mut fixture = cleanup_fixture();
        answer_reads(&mut fixture, 6);
        fixture.send(ui(Ui::Cleanup(CleanupMessage::ToggleRemote)));
        fixture.press("enter tab enter");
        let generation = fixture.state.cleanup_generation;
        for (index, path) in pane_order(&fixture).into_iter().enumerate() {
            let mut rows: Vec<CleanupRow> = offered(index)
                .list
                .branches
                .iter()
                .enumerate()
                .map(|(row, found)| CleanupRow {
                    target: CleanupTarget::Branch(found.name.clone()),
                    result: if index == 2 && row == 1 {
                        Err(ActionError::Other {
                            git_output: "branch changed since the scan".to_owned(),
                        })
                    } else {
                        Ok(())
                    },
                })
                .collect();
            if index == 1 {
                rows.push(CleanupRow {
                    target: CleanupTarget::RemoteBranch("origin/feature/step-1-0".to_owned()),
                    result: Err(ActionError::Other {
                        git_output: "remote: you are not allowed to delete protected branches"
                            .to_owned(),
                    }),
                });
            }
            let undo = Some(UndoRecord {
                summary: UndoSummary::CleanUp { branches: 1 },
                description: String::new(),
                action: UndoAction::RecreateBranches(Vec::new()),
            });
            fixture.send(Message::Done(Done::Cleanup(CleanupDone::Deleted(
                generation,
                path,
                Box::new(Ok(CleanupReport { rows, undo })),
            ))));
        }
        assert!(matches_picture(
            &fixture.state,
            "tests/snapshots/repos-cleanup-result"
        ));
    }
}
