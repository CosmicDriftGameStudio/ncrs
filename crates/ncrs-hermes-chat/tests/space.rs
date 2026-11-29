//! The Platz answer in the chat: a sentence about the full drive leads to a
//! measure, the card with its buttons, and runs that go through the Platz tab.

mod common;

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    use crate::common::{say, Talk, LANG};
    use iced::keyboard::{key::Named, Key, Modifiers};
    use ncrs_core::FolderSize;
    use ncrs_hermes_chat::{
        card_key_message, chat_key, Action, ChatKey, ChipReply, Entry, Message, Part,
        SpaceDecideTarget, SpaceRunKind,
    };
    use ncrs_i18n::Msg;
    use ncrs_space::decide::DecideKind;
    use ncrs_space::{
        CatalogId, Entry as SpaceEntry, EntryKind, Group, LogRow, RunLog, Scan, Skip, VolumeSpace,
        WorktreeSpace,
    };
    use ncrs_ui_kit::format;

    const GB: u64 = 1_000_000_000;

    fn talk() -> Talk {
        Talk::in_dir(tempfile::tempdir().unwrap(), &["archive"], &["inbox"])
    }

    fn gb(bytes: u64) -> String {
        format::size_compact(bytes * GB, LANG)
    }

    fn scan(talk: &Talk) -> Arc<Scan> {
        let home = &talk.ctx.home;
        let size = |gigabytes: u64| FolderSize {
            bytes: gigabytes * GB,
            partial: false,
        };
        let entry = |name: &str, group, kind, gigabytes| SpaceEntry {
            path: home.join(name),
            group,
            kind,
            size: size(gigabytes),
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            device: None,
            held_by: Vec::new(),
            facts: Default::default(),
        };
        Arc::new(Scan {
            volume: VolumeSpace {
                total: 1000 * GB,
                available: 100 * GB,
            },
            entries: vec![
                entry(
                    "target",
                    Group::Safe,
                    EntryKind::Catalog(CatalogId::CargoTarget),
                    40,
                ),
                entry(
                    "wt",
                    Group::Worktrees,
                    EntryKind::Worktree(WorktreeSpace {
                        repo: home.join("repo"),
                        path: home.join("wt"),
                        branch: "feat/old".to_owned(),
                        size: size(20),
                        modified: None,
                        ignored_files: Vec::new(),
                    }),
                    20,
                ),
                entry(
                    "Backups",
                    Group::Decide,
                    EntryKind::Decide(DecideKind::BigFolder),
                    30,
                ),
            ],
            partial: false,
            processes_known: true,
            volume_name: String::new(),
            worktree_roots: Vec::new(),
            measured_at: SystemTime::UNIX_EPOCH,
            took: Duration::from_secs(9),
        })
    }

    /// The drive of the design boards: 926 GB, 78 GB free, 76 worktrees of which 35 merged.
    fn board_scan() -> Arc<Scan> {
        let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let mut scan = (*ncrs_space::test_support::board_scan(
            modified + Duration::from_secs(5 * 86_400),
            true,
        ))
        .clone();
        scan.measured_at = SystemTime::UNIX_EPOCH;
        for root in &mut scan.worktree_roots {
            root.kept.count = 41;
        }
        for entry in &mut scan.entries {
            if let EntryKind::Worktree(space) = &mut entry.kind {
                space.modified = None;
            }
        }
        Arc::new(scan)
    }

    /// The sentences of the model on the board: one for each folder the user decides about.
    #[cfg(target_os = "macos")]
    fn board_notes() -> Vec<String> {
        [
            "alte Sicherungen; nur du weißt, ob du sie noch brauchst",
            "Claude-Session-Logs; alte Sitzungen brauchst du selten",
        ]
        .map(str::to_owned)
        .into()
    }

    /// Downloads (when `downloads`) and session logs to decide on, no worktrees.
    fn scan_without_worktrees(talk: &Talk, downloads: bool) -> Arc<Scan> {
        let home = &talk.ctx.home;
        let entry = |name: &str, kind| SpaceEntry {
            path: home.join(name),
            group: Group::Decide,
            kind: EntryKind::Decide(kind),
            size: FolderSize {
                bytes: 20 * GB,
                partial: false,
            },
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            device: None,
            held_by: Vec::new(),
            facts: Default::default(),
        };
        let mut entries = vec![entry(".claude/projects", DecideKind::SessionLogs)];
        if downloads {
            entries.push(entry("Downloads/old.dmg", DecideKind::BigFolder));
        }
        Arc::new(Scan {
            volume: VolumeSpace {
                total: 1000 * GB,
                available: 100 * GB,
            },
            entries,
            partial: false,
            processes_known: true,
            volume_name: String::new(),
            worktree_roots: Vec::new(),
            measured_at: SystemTime::UNIX_EPOCH,
            took: Duration::from_secs(9),
        })
    }

    fn empty_run() -> Message {
        Message::SpaceRunDone(Arc::new(RunLog {
            started: SystemTime::UNIX_EPOCH,
            finished: SystemTime::UNIX_EPOCH,
            rows: Vec::new(),
        }))
    }

    #[test]
    fn after_a_run_the_untouched_folders_are_listed_and_downloads_opens_its_decision() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        let measured = scan_without_worktrees(&talk, true);
        talk.send(Message::SpaceMeasured(measured));
        talk.send(empty_run());

        let texts = talk.last_texts();
        assert!(texts.contains(&say(Msg::HermesChatSpaceNoWorktrees, &[])));
        assert!(texts.contains(&say(Msg::HermesChatSpaceUntouched, &[])));
        let list = texts.last().unwrap();
        assert!(list.contains("Downloads"), "{list}");
        assert!(
            list.contains(&say(Msg::SpaceDecideSessionLogs, &[])),
            "{list}"
        );
        assert!(talk
            .labels()
            .contains(&say(Msg::HermesChatSpaceShowOldLogs, &[])));
        talk.press(&ChipReply::SpaceShowDownloads);
        assert_eq!(
            talk.actions.last(),
            Some(&Action::SpaceDecide(SpaceDecideTarget::Downloads))
        );
    }

    #[test]
    fn without_downloads_in_the_scan_there_is_no_downloads_button() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        let measured = scan_without_worktrees(&talk, false);
        talk.send(Message::SpaceMeasured(measured));
        talk.send(empty_run());

        let labels = talk.labels();
        assert!(!labels.contains(&say(Msg::HermesChatSpaceShowDownloads, &[])));
        assert!(labels.contains(&say(Msg::HermesChatSpaceShowOldLogs, &[])));
    }

    fn asks_to_measure(sentence: &str, reply: &str) -> Talk {
        let mut talk = talk();
        talk.open();
        talk.type_text_understood(sentence, reply);
        assert!(
            talk.actions.contains(&Action::MeasureSpace),
            "{:?}",
            talk.actions
        );
        talk
    }

    fn the_card(talk: &Talk) -> &ncrs_hermes_chat::SpaceCard {
        talk.last_parts()
            .iter()
            .find_map(|part| match part {
                Part::Space(card) => Some(card),
                _ => None,
            })
            .expect("a card")
    }

    #[test]
    fn why_is_the_drive_full_measures_and_then_shows_the_card_with_the_sums() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        talk.model
            .push_notes(Ok(vec!["Vermutlich alte Sicherungen.".to_owned()]));
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));

        let card = the_card(&talk);
        assert_eq!(card.rows.len(), 3);
        assert_eq!(card.rows[0].size, gb(40));
        let decide = card.rows.iter().find(|row| row.described).unwrap();
        assert_eq!(decide.hint, "Vermutlich alte Sicherungen.");
        assert!(card
            .after
            .as_deref()
            .is_some_and(|after| after.contains(&gb(140))));
        assert_eq!(
            talk.labels(),
            [
                say(Msg::SpaceDeleteAllSafe, &[("size", &gb(40))]),
                say(Msg::SpaceRemoveWorktrees, &[("size", &gb(20))]),
                say(Msg::SpaceOpenOverview, &[]),
            ]
        );
        let asked = talk.model.noted();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0][0].size_bytes, 30 * GB);
    }

    #[test]
    fn a_failed_description_keeps_the_reason_of_the_code_and_says_so() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));

        let decide = the_card(&talk)
            .rows
            .iter()
            .find(|row| row.described)
            .unwrap()
            .clone();
        assert_eq!(decide.hint, say(Msg::SpaceDecideOtherCheck, &[]));
        assert!(talk
            .last_texts()
            .contains(&say(Msg::HermesChatSpaceDescribeFailed, &[])));
    }

    #[test]
    fn the_card_speaks_in_hermes_hints_and_names_the_last_use_of_a_build() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        let used = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let mut measured = (*board_scan()).clone();
        for entry in measured
            .entries
            .iter_mut()
            .filter(|entry| entry.group == Group::Safe)
        {
            entry.facts.use_check = ncrs_space::UseCheck::Free;
            entry.facts.last_used = Some(used);
        }
        talk.send(Message::SpaceMeasured(Arc::new(measured)));

        let card = the_card(&talk);
        let hint_of = |key: Msg| {
            let name = say(key, &[]);
            card.rows
                .iter()
                .find(|row| row.name == name)
                .map(|row| row.hint.clone())
        };
        assert_eq!(
            hint_of(Msg::SpaceDecideBackups),
            Some(say(Msg::HermesChatSpaceHintBackups, &[]))
        );
        assert!(
            card.rows.iter().any(|row| row.hint.contains('\u{2713}')),
            "{:?}",
            card.rows.iter().map(|row| &row.hint).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_store_build_offers_no_worktree_button() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        talk.ctx.store_build = true;
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));

        assert!(talk
            .state
            .chips()
            .iter()
            .all(|chip| chip.reply != ChipReply::SpaceRemoveWorktrees));
        assert_eq!(talk.labels().len(), 2);
    }

    #[test]
    fn deleting_the_safe_ones_by_sentence_measures_and_never_runs() {
        let mut talk = asks_to_measure(
            "mach platz frei",
            r#"{"intent":"space","ask":"delete_safe"}"#,
        );
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));

        assert!(!talk
            .actions
            .iter()
            .any(|action| matches!(action, Action::SpaceRun(_))));
        talk.press(&ChipReply::SpaceDeleteSafe);
        assert_eq!(
            talk.actions.last(),
            Some(&Action::SpaceRun(SpaceRunKind::DeleteSafe))
        );
    }

    #[test]
    fn removing_worktrees_by_sentence_leads_to_the_card_and_its_button() {
        let mut talk = asks_to_measure(
            "räum die worktrees weg",
            r#"{"intent":"space","ask":"remove_worktrees"}"#,
        );
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));
        talk.press(&ChipReply::SpaceRemoveWorktrees);
        assert_eq!(
            talk.actions.last(),
            Some(&Action::SpaceRun(SpaceRunKind::RemoveWorktrees))
        );
    }

    #[test]
    fn the_overview_sentence_opens_the_platz_tab() {
        let mut talk = talk();
        talk.open();
        talk.type_text_understood(
            "zeig die platzübersicht",
            r#"{"intent":"space","ask":"overview"}"#,
        );
        assert_eq!(talk.actions.last(), Some(&Action::OpenSpace));
    }

    #[test]
    fn cmd_enter_on_the_card_is_the_delete_button_and_not_a_submit() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));

        let key = chat_key(&Key::Named(Named::Enter), Modifiers::COMMAND);
        assert_eq!(key, ChatKey::SpaceDeleteSafe);
        let message = card_key_message(&talk.state, key).expect("the button is shown");
        assert!(matches!(
            &message,
            Message::ChipPressed {
                reply: ChipReply::SpaceDeleteSafe,
                ..
            }
        ));
        talk.send(message);
        assert_eq!(
            talk.actions.last(),
            Some(&Action::SpaceRun(SpaceRunKind::DeleteSafe))
        );
    }

    #[test]
    fn asking_about_the_drive_in_a_new_chat_starts_with_the_question_not_the_greeting() {
        let mut talk = talk();
        talk.open();
        assert_eq!(talk.state.thread().len(), 1, "the greeting");
        talk.send(Message::SpaceAsked);
        assert!(matches!(talk.state.thread().first(), Some(Entry::User(_))));
        assert!(!talk
            .state
            .thread()
            .iter()
            .any(|entry| matches!(entry, Entry::Hermes { .. })));
    }

    #[test]
    fn a_card_key_without_its_button_does_nothing() {
        let mut talk = talk();
        talk.open();
        assert_eq!(
            card_key_message(&talk.state, ChatKey::SpaceDeleteSafe),
            None
        );
    }

    #[test]
    fn the_result_of_a_run_is_told_with_what_was_left_standing() {
        let mut talk = asks_to_measure(
            "warum ist die platte voll",
            r#"{"intent":"space","ask":"why"}"#,
        );
        let measured = scan(&talk);
        talk.send(Message::SpaceMeasured(measured));
        let log = RunLog {
            started: SystemTime::UNIX_EPOCH,
            finished: SystemTime::UNIX_EPOCH,
            rows: vec![
                LogRow {
                    path: talk.ctx.home.join("target"),
                    size: 40 * GB,
                    outcome: Ok(40 * GB),
                    last_used: None,
                    use_checked: false,
                },
                LogRow {
                    path: talk.ctx.home.join("wt"),
                    size: 20 * GB,
                    outcome: Err(Skip::Changed),
                    last_used: None,
                    use_checked: false,
                },
            ],
        };
        talk.send(Message::SpaceRunDone(Arc::new(log)));

        let texts = talk.last_texts();
        assert_eq!(texts[0], say(Msg::SpaceResultFreed, &[("size", &gb(40))]));
        assert_eq!(
            texts[1],
            say(
                Msg::HermesChatSpaceLeftStanding,
                &[("name", "wt"), ("reason", &say(Msg::SpaceSkipChanged, &[]))]
            )
        );
        assert!(matches!(
            talk.state.thread().last(),
            Some(Entry::Hermes { .. })
        ));
    }

    // The reference image is made on macOS, where the CI runs the picture tests.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_space_card_with_its_three_buttons() {
        use chrono::{Local, TimeZone as _};
        use iced_test::Simulator;
        use ncrs_hermes_chat::{view, ViewCtx};
        use ncrs_ui_kit::palette::ThemePreset;
        use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

        let mut talk = talk();
        talk.open();
        talk.send(Message::SpaceAsked);
        assert!(talk.actions.contains(&Action::MeasureSpace));
        talk.model.push_notes(Ok(board_notes()));
        // The picture shows the folder of the worktrees, so home must not be a temp path.
        talk.ctx.home = std::path::PathBuf::from("/Users/marc");
        let measured = board_scan();
        talk.send(Message::SpaceMeasured(measured));
        assert_eq!(talk.labels().len(), 3);
        assert_eq!(
            talk.model.noted()[0].len(),
            board_notes().len(),
            "one sentence per folder asked about"
        );
        assert!(!talk
            .last_texts()
            .contains(&say(Msg::HermesChatSpaceDescribeFailed, &[])));

        let palette = ThemePreset::Cosmic.palette();
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: LANG,
            palette: &palette,
            now: Local.with_ymd_and_hms(2031, 1, 1, 12, 0, 0).unwrap(),
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            iced::Size::new(1740.0, 1130.0),
            view(&talk.state, ctx).map(|message: Message| message),
        );
        assert!(simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image("tests/snapshots/space-card-three-buttons")
            .unwrap());
    }
}
