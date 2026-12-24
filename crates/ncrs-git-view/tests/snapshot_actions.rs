//! The screens of the Git actions (#338) in German, with a fixture repository.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::too_many_lines,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

// The CI runs `ui_tests` only on macOS, where the reference images were made.
mod ui_tests {
    use std::path::{Path, PathBuf};

    use iced::widget::text_editor;
    use iced::{Point, Size};
    use iced_test::Simulator;
    use ncrs_git::askpass::{AskRequest, PromptKind, Secret};
    use ncrs_git::ForcePushPlan;
    use ncrs_git::{
        BranchInfo, ChangeKind, ChangedFile, CommitDetail, DiffHunk, DiffRow, FileDiff, GraphRow,
        Log, LogCommit, RefKind, RefLabel, RefsOverview, RowKind, WorktreeInfo,
    };
    use ncrs_git_view::actions::{
        ChangeSide, Conflict, ConflictLine, Dialog, ForceBlock, LocalChanges, MenuTarget,
        MergeInProgress, NewBranch, Notice, Question, RenameBranch, StashEntry, SyncBar,
        Unavailable, WipFocus,
    };
    use ncrs_git_view::credentials::CredentialAsk;
    use ncrs_git_view::picker::Picker;
    use ncrs_git_view::state::{Area, Detail, Section, SideRow, Subject};
    use ncrs_git_view::sync_menu::{SyncKind, SyncMenu};
    use ncrs_git_view::{
        update, view, Ctx, Message, PickerKind, RepoEntry, SavedPanes, Split, State, ViewCtx,
    };
    use ncrs_i18n::Language;
    use ncrs_ui_kit::format::DateFormat;
    use ncrs_ui_kit::git_rows::CommitColumns;
    use ncrs_ui_kit::page::keys::{PageKey, Step};
    use ncrs_ui_kit::page::list_page::PageMessage;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use ncrs_ui_kit::splitter::SplitMessage;

    mod fixtures;
    use fixtures::*;
    mod file_views;
    mod long_changes;
    mod tree;

    #[test]
    fn local_changes_picture() {
        let mut state = repository();
        on_row(&mut state, 0);
        picture(&state, "tests/snapshots/git-local-changes-cosmic");
    }

    fn staged_diff() -> FileDiff {
        use RowKind::{Added, Context};
        FileDiff {
            path: "src/kassenbuch/abschluss.rs".to_owned(),
            hunks: vec![
                DiffHunk {
                    old_start: 10,
                    new_start: 10,
                    context: "mod abschluss {".to_owned(),
                    rows: vec![
                        row(
                            Context,
                            Some(10),
                            Some(10),
                            "pub fn monatsabschluss(monat: Monat) -> Abschluss {",
                        ),
                        row(
                            Added,
                            None,
                            Some(11),
                            "    let buchungen = buchungen_im(monat);",
                        ),
                        row(
                            Added,
                            None,
                            Some(12),
                            "    let summe = buchungen.iter().map(|b| b.betrag).sum();",
                        ),
                        row(
                            Context,
                            Some(11),
                            Some(13),
                            "    Abschluss::neu(monat, summe)",
                        ),
                    ],
                },
                DiffHunk {
                    old_start: 52,
                    new_start: 54,
                    context: String::new(),
                    rows: vec![
                        row(Context, Some(52), Some(54), "impl Abschluss {"),
                        row(
                            Added,
                            None,
                            Some(55),
                            "    pub fn ist_offen(&self) -> bool {",
                        ),
                        row(
                            Added,
                            None,
                            Some(56),
                            "        self.festgeschrieben.is_none()",
                        ),
                        row(Added, None, Some(57), "    }"),
                        row(Context, Some(53), Some(58), "}"),
                    ],
                },
            ],
            added: 6,
            removed: 0,
            binary: false,
            too_large: false,
            old_total: Some(120),
            new_total: Some(124),
            images: None,
        }
    }

    #[test]
    fn local_changes_staged_picture() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        let mut local = local_changes();
        local.selected = Some((ChangeSide::Staged, 0));
        local.diff = Some(staged_diff());
        state.actions.local = Some(local);
        on_row(&mut state, 0);
        picture(&state, "tests/snapshots/git-local-changes-staged-cosmic");
    }

    #[test]
    fn toolbar_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        picture_at(
            &state,
            "tests/snapshots/git-toolbar-cosmic",
            Some(Point::new(TOOLBAR_FETCH_X, 16.0)),
        );
    }

    fn with_menu(target: MenuTarget, row_top: f32) -> State {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        open_menu(&mut state, target, 16.0, row_top);
        state
    }

    #[test]
    fn local_branch_menu_picture() {
        let state = with_menu(
            MenuTarget::LocalBranch("feature/rechnungs-export".to_owned()),
            112.0,
        );
        picture(&state, "tests/snapshots/git-branch-menu-local-cosmic");
    }

    #[test]
    fn remote_branch_menu_picture() {
        let state = with_menu(
            MenuTarget::RemoteBranch("origin/feature/rechnungs-export".to_owned()),
            393.0,
        );
        picture(&state, "tests/snapshots/git-branch-menu-remote-cosmic");
    }

    #[test]
    fn stash_menu_picture() {
        let state = with_menu(MenuTarget::Stash("stash-0".to_owned()), 598.0);
        picture(&state, "tests/snapshots/git-stash-menu-cosmic");
    }

    #[test]
    fn new_branch_dialog_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        state.actions.new_branch = Some(NewBranch {
            name: "feature/neue suche".to_owned(),
            from: "feature/rechnungs-export".to_owned(),
            checkout: true,
            problem: Some("Der Name darf keine Leerzeichen enthalten.".to_owned()),
        });
        picture(&state, "tests/snapshots/git-new-branch-dialog-cosmic");
    }

    fn with_dialog(dialog: Dialog) -> State {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        state.actions.dialog = Some(dialog);
        state
    }

    #[test]
    fn discard_file_question_picture() {
        let state = with_dialog(Dialog::ask(Question::DiscardFile {
            path: "src/rechnung/runden.rs".to_owned(),
        }));
        picture(&state, "tests/snapshots/git-ask-discard-file-cosmic");
    }

    #[test]
    fn discard_all_question_picture() {
        let state = with_dialog(Dialog::ask(Question::DiscardAll { count: 7 }));
        picture(&state, "tests/snapshots/git-ask-discard-all-cosmic");
    }

    #[test]
    fn delete_branch_question_picture() {
        let state = with_dialog(Dialog::ask(Question::DeleteBranch {
            name: "feature/mehrwertsteuer".to_owned(),
        }));
        picture(&state, "tests/snapshots/git-ask-delete-branch-cosmic");
    }

    #[test]
    fn delete_on_remote_question_picture() {
        let state = with_dialog(Dialog::ask(Question::DeleteOnRemote {
            remote: "origin".to_owned(),
            branch: "fix/rundung".to_owned(),
            tip: None,
        }));
        picture(&state, "tests/snapshots/git-ask-delete-remote-cosmic");
    }

    #[test]
    fn remove_worktree_question_with_ignored_files_picture() {
        let state = with_dialog(Dialog::ask(Question::RemoveWorktree {
            path: "/work/kassenbuch-rundung".into(),
            ignored_files: [".env", "lokal.toml", "notizen.md"]
                .map(str::to_owned)
                .to_vec(),
        }));
        picture(&state, "tests/snapshots/git-ask-remove-worktree-cosmic");
    }

    #[test]
    fn drop_stash_question_picture() {
        let state = with_dialog(Dialog::ask(Question::DropStash {
            sha: "0123456789abcdef".to_owned(),
            message: "Skonto-Experiment".to_owned(),
        }));
        picture(&state, "tests/snapshots/git-ask-drop-stash-cosmic");
    }

    #[test]
    fn rename_dialog_picture() {
        let state = with_dialog(Dialog::Rename(RenameBranch {
            from: "feature/mehrwertsteuer".to_owned(),
            name: "feature/mehrwertsteuer-satz".to_owned(),
        }));
        picture(&state, "tests/snapshots/git-rename-dialog-cosmic");
    }

    fn with_sync_menu(kind: SyncKind, force_blocked: Option<ForceBlock>) -> State {
        let mut state = repository();
        on_commit(&mut state);
        let mut bar = sync();
        bar.force_blocked = force_blocked;
        state.actions.sync = Some(bar);
        state.actions.sync_menu = Some(SyncMenu::new(kind));
        state
    }

    #[test]
    fn pull_menu_picture() {
        let state = with_sync_menu(SyncKind::Pull, None);
        picture(&state, "tests/snapshots/git-pull-menu-cosmic");
    }

    #[test]
    fn push_menu_picture() {
        let state = with_sync_menu(SyncKind::Push, Some(ForceBlock::NoUpstream));
        picture(&state, "tests/snapshots/git-push-menu-cosmic");
    }

    #[test]
    fn force_push_question_picture() {
        let state = with_dialog(Dialog::ask(Question::ForcePush {
            plan: ForcePushPlan {
                remote: "origin".to_owned(),
                branch: "feature/rechnungs-export".to_owned(),
                target: "feature/rechnungs-export".to_owned(),
                expected: "3f9c2d1".to_owned(),
                lost: 3,
                lost_titles: vec![
                    "Kassenbuch: Abschluss pro Monat".to_owned(),
                    "Fix Rundung der Mehrwertsteuer".to_owned(),
                    "Merge branch 'main' into feature".to_owned(),
                ],
            },
        }));
        picture(&state, "tests/snapshots/git-ask-force-push-cosmic");
    }

    #[test]
    fn credentials_password_picture() {
        let mut ask = CredentialAsk::of(&AskRequest {
            id: 1,
            job: 1,
            prompt: "Password for 'https://marc@git.example.test': ".to_owned(),
            kind: PromptKind::Secret,
        });
        ask.typed = Secret::new("hunter2hunter2");
        let state = with_dialog(Dialog::Credential(ask));
        picture(&state, "tests/snapshots/git-credentials-password-cosmic");
    }

    #[test]
    fn merge_conflicts_picture() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        state.actions.merge = Some(merge());
        picture(&state, "tests/snapshots/git-merge-conflicts-cosmic");
    }

    #[test]
    fn the_bar_offers_mark_resolved_only_for_an_edited_conflict() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        state.actions.merge = Some(merge());
        state.focus.go_to(Area::Files);
        let label = Language::German.text(ncrs_i18n::Msg::GitViewConflictMarkResolved);
        // The first conflict of the fixture is untouched, the third one was edited.
        for (selected, offered) in [(0, false), (2, true)] {
            state.actions.merge.as_mut().expect("a merge").selected = selected;
            let mut simulator = Simulator::with_size(
                iced::Settings {
                    default_font: ncrs_ui_kit::APP_FONT,
                    ..iced::Settings::default()
                },
                // Wide enough that the bar gives up no key.
                Size::new(2400.0, 900.0),
                long_changes::shown(&state),
            );
            assert_eq!(simulator.find(label).is_ok(), offered, "{selected}");
        }
    }

    #[test]
    fn rebase_conflicts_picture() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        state.actions.merge = Some(merge());
        state.actions.rebasing = true;
        picture(&state, "tests/snapshots/git-rebase-conflicts-cosmic");
    }

    #[test]
    fn conflict_menu_picture() {
        let mut state = repository();
        state.actions.merge = Some(merge());
        let conflict = merge().conflicts.swap_remove(2).path;
        open_menu(&mut state, MenuTarget::Conflict(conflict), 1298.0, 174.0);
        picture(&state, "tests/snapshots/git-conflict-menu-cosmic");
    }

    #[test]
    fn push_rejected_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        state.actions.notice = Some(Notice::PushRejected {
            branch: "main".to_owned(),
            behind: 2,
        });
        picture(&state, "tests/snapshots/git-push-rejected-cosmic");
    }

    #[test]
    fn auth_failed_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        state.actions.notice = Some(Notice::AuthFailed {
            remote: "origin".to_owned(),
            output: "git@git.kassenbuch.example: Permission denied (publickey).\nfatal: Could not read from remote repository.\n\nPlease make sure you have the correct access rights\nand the repository exists.".to_owned(),
            details_open: true,
        });
        picture(&state, "tests/snapshots/git-auth-failed-cosmic");
    }

    #[test]
    fn stash_list_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = Some(sync());
        on_side(&mut state, 23);
        picture(&state, "tests/snapshots/git-stash-list-cosmic");
    }

    /// A branch list and a repository list with enough rows to scroll.
    fn open_picker(kind: PickerKind, query: &str, cursor: usize) -> State {
        let mut state = repository();
        on_commit(&mut state);
        state.picker = Some(Picker {
            kind,
            query: query.to_owned(),
            cursor,
            repositories: vec![
                RepoEntry {
                    name: "kassenbuch".to_owned(),
                    path: PathBuf::from("/repo"),
                },
                RepoEntry {
                    name: "kassenbuch-rechnungs-export".to_owned(),
                    path: PathBuf::from("/work/kassenbuch-rechnungs-export"),
                },
                RepoEntry {
                    name: "buchhaltung-web".to_owned(),
                    path: PathBuf::from("/work/buchhaltung-web"),
                },
                RepoEntry {
                    name: "steuer-tabellen".to_owned(),
                    path: PathBuf::from("/work/steuer-tabellen"),
                },
            ],
        });
        state
    }

    #[test]
    fn header_behind_picture() {
        let mut state = repository();
        on_commit(&mut state);
        picture(&state, "tests/snapshots/git-header-behind-cosmic");
    }

    #[test]
    fn header_up_to_date_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.local = None;
        state.actions.sync = Some(SyncBar {
            ahead: 0,
            behind: 0,
            undo: None,
            force_blocked: None,
        });
        if let Some(overview) = state.overview.as_mut() {
            for branch in &mut overview.local {
                branch.ahead = 0;
                branch.behind = 0;
            }
            for worktree in &mut overview.worktrees {
                worktree.wip = 0;
            }
        }
        picture(&state, "tests/snapshots/git-header-up-to-date-cosmic");
    }

    #[test]
    fn header_sandbox_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.actions.sync = None;
        state.actions.local = None;
        state.actions.unavailable = Some(Unavailable::Sandbox);
        picture_at(
            &state,
            "tests/snapshots/git-header-sandbox-cosmic",
            Some(Point::new(700.0, 20.0)),
        );
    }

    #[test]
    fn branch_picker_picture() {
        let state = open_picker(PickerKind::Branch, "", 1);
        picture(&state, "tests/snapshots/git-branch-picker-cosmic");
    }

    #[test]
    fn branch_picker_filtered_picture() {
        let state = open_picker(PickerKind::Branch, "rund", 0);
        picture(&state, "tests/snapshots/git-branch-picker-filtered-cosmic");
    }

    #[test]
    fn repo_picker_picture() {
        let state = open_picker(PickerKind::Repository, "", 2);
        picture(&state, "tests/snapshots/git-repo-picker-cosmic");
    }

    #[test]
    fn splitter_resized_picture() {
        let mut state = repository();
        on_commit(&mut state);
        state.focus.go_to(Area::Sidebar);
        drop(update(
            &mut state,
            Message::Key(PageKey::NextStop { back: false }),
            &CTX,
        ));
        picture_in(
            &state,
            "tests/snapshots/git-splitter-resized-cosmic",
            None,
            SavedPanes {
                sidebar: Some(380),
                detail: Some(560),
                ..SavedPanes::NONE
            },
            ThemePreset::Cosmic,
        );
    }

    #[test]
    fn changes_with_dragged_bars_picture() {
        let mut state = repository();
        let mut local = local_changes();
        local.unstaged = (1..=70)
            .map(|number| {
                file(
                    &format!("src/kassenbuch/modul_{number:02}.rs"),
                    ncrs_git::ChangeKind::Modified,
                    number,
                    number % 5,
                )
            })
            .collect();
        local.selected = None;
        local.diff = None;
        state.actions.local = Some(local);
        on_row(&mut state, 0);
        picture_in(
            &state,
            "tests/snapshots/git-changes-dragged-cosmic",
            None,
            SavedPanes {
                unstaged: Some(520),
                commit_box: Some(400),
                ..SavedPanes::NONE
            },
            ThemePreset::Cosmic,
        );
    }

    /// The heights the bars are sized by are the ones the view draws: the first file row, the
    /// tick below the commit text and the commit button sit where `panes` computes them.
    #[test]
    fn the_changes_pane_is_as_high_as_the_bars_compute() {
        use ncrs_git_view::panes::{body_top, Layout, COMMIT_BODY_MIN, COMMIT_FORM, COMMIT_TITLE};
        use ncrs_ui_kit::theme::{size, spacing};

        let mut state = repository();
        let mut local = local_changes();
        local.unstaged = (1..=3)
            .map(|number| {
                file(
                    &format!("src/kassenbuch/modul_{number:02}.rs"),
                    ncrs_git::ChangeKind::Modified,
                    number,
                    1,
                )
            })
            .collect();
        local.selected = None;
        local.diff = None;
        local.amend = true;
        state.actions.local = Some(local);
        on_row(&mut state, 0);
        let lang = Language::German;
        let palette = ThemePreset::Cosmic.palette();
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang,
            palette: &palette,
            date_format: DateFormat::Iso,
            window: WINDOW,
            columns: CommitColumns::STANDARD,
            panes: SavedPanes::NONE,
            home: Path::new("/Users/marc"),
            keys: &ncrs_git_view::GitKeys::default(),
            keymap: &ncrs_config::keymap::Keymap::default(),
            pull_default: ncrs_git::PullStrategy::FastForwardOnly,
        };
        let layout = Layout::of(&state, (WINDOW.width, WINDOW.height), SavedPanes::NONE);
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            view(&state, ctx).map(|message: Message| message),
        );
        let center_of = |shown: &mut Simulator<'_, Message>, text: &str| {
            shown
                .find(text)
                .unwrap_or_else(|_| panic!("{text} is shown"))
                .bounds()
                .center_y()
        };
        let near = |found: f32, computed: f32, what: &str| {
            assert!(
                (found - computed).abs() <= 1.0,
                "{what}: drawn at {found}, computed {computed}"
            );
        };
        let first_row = body_top(&state) + ncrs_git_view::panes::WIP_HEAD + size::SECTION_HEAD;
        near(
            center_of(&mut simulator, "src/kassenbuch/modul_01.rs"),
            first_row + size::ROW_TALL / 2.0,
            "first file row",
        );
        let box_top = WINDOW.height - size::STATUS_BAR - COMMIT_FORM - layout.commit_growth();
        let amend = box_top
            + spacing::M
            + COMMIT_TITLE
            + spacing::M
            + COMMIT_BODY_MIN
            + layout.commit_growth()
            + spacing::M
            + size::ROW_TALL / 2.0;
        near(
            center_of(
                &mut simulator,
                lang.text(ncrs_i18n::Msg::GitViewCommitAmend),
            ),
            amend,
            "amend tick",
        );
        let button =
            box_top + COMMIT_FORM + layout.commit_growth() - spacing::M - size::BUTTON / 2.0;
        near(
            center_of(
                &mut simulator,
                &ncrs_i18n::fill_template(
                    lang.text(ncrs_i18n::Msg::GitViewCommitMany),
                    &[("{count}", "2")],
                ),
            ),
            button,
            "commit button",
        );
    }

    #[test]
    fn splitter_dragged_picture() {
        let mut state = repository();
        on_commit(&mut state);
        let ctx = Ctx::new(Language::German);
        for message in [
            SplitMessage::Pressed(Split::Sidebar),
            SplitMessage::Moved(Point::new(300.0, 300.0)),
            SplitMessage::Moved(Point::new(372.0, 300.0)),
        ] {
            drop(update(&mut state, Message::Split(message), &ctx));
        }
        picture(&state, "tests/snapshots/git-splitter-dragged-cosmic");
    }

    #[test]
    fn head_row_picture() {
        let mut state = repository();
        on_commit(&mut state);
        if let Some(log) = state.log.as_mut() {
            log.head = log.commits.get(3).map(|head| head.id.clone());
        }
        on_row(&mut state, 5);
        picture(&state, "tests/snapshots/git-head-row-cosmic");
    }

    #[test]
    fn detail_full_picture() {
        let mut state = repository();
        on_commit(&mut state);
        let second = commit(1);
        let third = commit(2);
        if let Some(info) = state
            .detail
            .as_mut()
            .and_then(|detail| detail.info.as_mut())
        {
            info.parents = vec![second.id.clone(), third.id];
            info.committer = "Tobias Engel".to_owned();
            info.committer_time += 3_600;
        }
        let shown = commit(0).id;
        state.containing = Some((
            shown,
            vec![
                label("main", RefKind::Branch),
                label("origin/main", RefKind::Remote),
                label("feature/rechnungs-export", RefKind::Branch),
                label("release/1.4", RefKind::Branch),
            ],
        ));
        state.focus.go_to(Area::Wip(WipFocus::Unstaged));
        picture(&state, "tests/snapshots/git-detail-full-cosmic");
    }

    #[test]
    fn sidebar_sections_picture() {
        let mut state = repository();
        on_commit(&mut state);
        on_side(&mut state, 7);
        state.set_head_open(SideRow::Section(Section::Tags), false);
        picture(&state, "tests/snapshots/git-sidebar-sections-cosmic");
    }

    #[test]
    fn dracula_picture() {
        let mut state = repository();
        on_commit(&mut state);
        picture_in(
            &state,
            "tests/snapshots/git-overview-dracula",
            None,
            SavedPanes::NONE,
            ThemePreset::Dracula,
        );
    }

    #[test]
    fn wip_row_picture() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        state.actions.local = Some(local_changes());
        on_row(&mut state, 0);
        state.focus.go_to(Area::Wip(WipFocus::Unstaged));
        picture(&state, "tests/snapshots/git-wip-row-cosmic");
    }

    #[test]
    fn filter_without_a_hit_picture() {
        let mut state = repository();
        state.actions.local = Some(local_changes());
        let typed = Message::Commits(PageMessage::Typed("zoidberg".to_owned()));
        drop(update(&mut state, typed, &Ctx::new(Language::German)));
        state.log.as_mut().unwrap().commits.clear();
        picture(&state, "tests/snapshots/git-filter-no-hit-cosmic");
    }

    #[test]
    fn wip_diff_picture() {
        let mut state = repository();
        let mut local = local_changes();
        local.selected = Some((ChangeSide::Unstaged, 0));
        local.diff = Some(staged_diff());
        local.diff_open = true;
        state.actions.local = Some(local);
        on_row(&mut state, 0);
        state.focus.go_to(Area::Wip(WipFocus::Unstaged));
        picture(&state, "tests/snapshots/git-wip-diff-cosmic");
    }

    #[test]
    fn commit_box_disabled_picture() {
        let mut state = repository();
        let mut local = local_changes();
        local.staged.clear();
        local.title =
            "Rundung der Mehrwertsteuer auf Cent korrigiert und den Monatsabschluss ergänzt"
                .to_owned();
        state.actions.local = Some(local);
        on_row(&mut state, 0);
        state.focus.go_to(Area::Wip(WipFocus::Title));
        picture(&state, "tests/snapshots/git-commit-box-disabled-cosmic");
    }

    #[test]
    fn ignore_dialog_picture() {
        let state = with_dialog(Dialog::ask(Question::Ignore {
            path: "target/debug/kassenbuch.log".to_owned(),
            folder: Some("target/debug".to_owned()),
            extension: Some("log".to_owned()),
            chosen: ncrs_git_view::actions::IgnoreChoice::File,
        }));
        picture(&state, "tests/snapshots/git-ignore-dialog-cosmic");
    }

    #[test]
    fn sandbox_changes_picture() {
        let mut state = repository();
        state.actions.sync = None;
        state.actions.local = None;
        state.actions.unavailable = Some(Unavailable::Sandbox);
        on_row(&mut state, 0);
        state.detail = Some(Detail {
            subject: Subject::Working,
            info: None,
            files: vec![
                file("src/steuer/mwst.rs", ChangeKind::Modified, 3, 1),
                file("README.md", ChangeKind::Modified, 2, 0),
            ],
        });
        picture(&state, "tests/snapshots/git-sandbox-changes-cosmic");
    }

    #[test]
    fn commit_menu_picture() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        state.marked_commit = Some(commit(6).id);
        let opened_on = state.commit_at(3).unwrap().id.clone();
        open_menu(&mut state, MenuTarget::Commit(opened_on), 333.0, 167.0);
        let down = Message::Key(PageKey::Move(Step::Down));
        for message in [down.clone(), down] {
            drop(update(&mut state, message, &CTX));
        }
        picture(&state, "tests/snapshots/git-commit-menu-cosmic");
    }

    #[test]
    fn reset_hard_question_picture() {
        let state = with_dialog(Dialog::ask(Question::ResetHard {
            branch: "main".to_owned(),
            sha: commit(3).id,
            commits: 3,
            changed_files: 2,
        }));
        picture(&state, "tests/snapshots/git-ask-reset-hard-cosmic");
    }

    #[test]
    fn tag_dialog_picture() {
        let state = with_dialog(Dialog::Tag(ncrs_git_view::actions::TagDraft {
            name: "v1.8.0".to_owned(),
            sha: commit(3).id,
            problem: None,
        }));
        picture(&state, "tests/snapshots/git-tag-dialog-cosmic");
    }

    #[test]
    fn compare_working_picture() {
        let mut state = repository();
        state.actions.sync = Some(sync());
        state.focus.go_to(Area::Files);
        state.diff = Some(ncrs_git_view::state::DiffState {
            subject: Subject::Compare {
                from: commit(5).id,
                to: None,
            },
            files: vec![
                file("src/kassenbuch/abschluss.rs", ChangeKind::Modified, 4, 1),
                file("src/steuer/mwst.rs", ChangeKind::Modified, 3, 1),
            ],
            file: 0,
            diff: Some(staged_diff()),
            unified: false,
            ignore_whitespace: false,
            hunk: 0,
            preview: None,
        });
        picture(&state, "tests/snapshots/git-compare-working-cosmic");
    }
}
