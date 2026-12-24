//! The notes tab in its three looks, rendered headless.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

// The CI runs `ui_tests` only on macOS, where the reference images were made.
mod ui_tests {

    use std::fs;
    use std::path::Path;

    use iced::{Point, Rectangle, Size};
    use iced_test::Simulator;
    use ncrs_i18n::Language;
    use ncrs_notes::store::scan;
    use ncrs_notes::tree::RowKey;
    use ncrs_notes::{update, view, Area, Ctx, Message, Mode, State, ViewCtx};
    use ncrs_ui_kit::page::keys::PageKey;
    use ncrs_ui_kit::page::list_page::PageMessage;
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use ncrs_ui_kit::theme::size;

    const CTX: Ctx = Ctx {
        lang: Language::English,
        window_width: 1200.0,
        panes: ncrs_notes::SavedPanes {
            sidebar: None,
            preview: None,
        },
    };

    const HEATING: &str = "# Heating service\n\nService every October, Krause Haustechnik, phone 089 1234567.\n\n## Open\n\n- Book the 2026 appointment\n- Invoice 2025 filed, see [invoice-2025-10.pdf](file:///home/anna/Documents/invoice-2025-10.pdf)\n\n## Values\n\n- Pressure should be 1.5 bar, measured 1.3 bar\n- Filter last changed 10/2025\n";

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn notes_state(root: &Path) -> State {
        write(root, "House/Heating service.md", HEATING);
        write(root, "House/Groceries.md", "Bread\nMilk\n");
        write(
            root,
            "Travel.md",
            "Italy in May, check the heating of the hotel.\n",
        );
        write(root, "Ideas.md", "- something small\n");
        write(
        root,
        ".files/Offer-1a2b3c4d.md",
        "---\nfile: /home/anna/Documents/House/Offer-Vaillant.pdf\n---\nOffer valid until 31 December, heating with installation 14,800 EUR.\n",
    );
        let mut state = State::new(root.to_owned());
        let mut found = scan(root).unwrap();
        // The file time of a fresh temp file would change the picture.
        for note in &mut found.notes {
            note.modified = None;
        }
        state.open = true;
        let _ = update(&mut state, Message::Loaded(Box::new(Ok(found))), &CTX);
        state.open_folder(Path::new("House"));
        let note = root.join("House/Heating service.md");
        let _ = update(&mut state, Message::Pressed(RowKey::Note(note)), &CTX);
        state
    }

    fn picture(state: &State, home: &Path, image: &str) {
        picture_sized(state, home, image, Size::new(1100.0, 640.0));
    }

    fn picture_sized(state: &State, home: &Path, image: &str, size: Size) {
        let palette = ThemePreset::Cosmic.palette();
        let ctx = ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::English,
            palette: &palette,
            home,
            date_format: ncrs_ui_kit::format::DateFormat::Iso,
            window: size,
            panes: ncrs_notes::SavedPanes::default(),
        };
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            size,
            view(state, ctx),
        );
        let matches = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(image)
            .unwrap();
        assert!(matches, "the notes picture differs from {image}");
    }

    #[tokio::test]
    async fn notes_tab_view_picture() {
        let dir = tempfile::tempdir().unwrap();
        let state = notes_state(dir.path());
        picture(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-view-cosmic",
        );
    }

    #[tokio::test]
    async fn notes_tab_edit_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = notes_state(dir.path());
        let _ = update(&mut state, Message::SetMode(Mode::Edit), &CTX);
        picture(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-edit-cosmic",
        );
    }

    #[tokio::test]
    async fn notes_tab_search_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = notes_state(dir.path());
        let _ = update(
            &mut state,
            Message::Page(PageMessage::Typed("heating".to_owned())),
            &CTX,
        );
        picture(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-search-cosmic",
        );
    }

    #[tokio::test]
    async fn notes_tab_edit_picture_wide_shows_editor_and_preview_side_by_side() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = notes_state(dir.path());
        let _ = update(&mut state, Message::SetMode(Mode::Edit), &CTX);
        picture_sized(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-edit-split-cosmic",
            Size::new(1700.0, 640.0),
        );
    }

    const FOLDERS: [&str; 10] = [
        "House", "Travel", "Garden", "Taxes", "Car", "Health", "Work", "Recipes", "Books", "Ideas",
    ];

    /// What a person who uses the tab for a while has: about 70 notes in ten
    /// folders, notes on files with long paths, and one long note open.
    fn busy_state(root: &Path) -> State {
        for (index, folder) in FOLDERS.iter().enumerate() {
            for number in 0..6 {
                write(
                    root,
                    &format!("{folder}/{folder} note {number}.md"),
                    &format!("Note {number} of {index}: a short text about {folder}.\n"),
                );
            }
        }
        for number in 0..8 {
            write(
                root,
                &format!(
                    ".files/Offer-{number:04x}abcd.md"
                ),
                &format!(
                    "---\nfile: /home/anna/Documents/Contracts/2025/Heating/Vaillant-offer-with-installation-and-maintenance-part-{number}.pdf\n---\nOffer {number}: valid until 31 December.\n"
                ),
            );
        }
        let long: String = (0..60)
            .map(|line| format!("Line {line}: the heating runs from October to April and the pressure is checked every month.\n\n"))
            .collect();
        write(
            root,
            "House/Heating service.md",
            &format!("# Heating service\n\n{long}"),
        );
        let mut state = State::new(root.to_owned());
        let mut found = scan(root).unwrap();
        for note in &mut found.notes {
            note.modified = None;
        }
        state.open = true;
        let _ = update(&mut state, Message::Loaded(Box::new(Ok(found))), &CTX);
        state.open_folder(Path::new("House"));
        state.open_folder(Path::new("Travel"));
        let note = root.join("House/Heating service.md");
        let _ = update(&mut state, Message::Pressed(RowKey::Note(note)), &CTX);
        state
    }

    const BUSY_WINDOW: Size = Size::new(1740.0, 1130.0);

    #[tokio::test]
    async fn notes_tab_busy_view_picture() {
        let dir = tempfile::tempdir().unwrap();
        let state = busy_state(dir.path());
        picture_sized(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-busy-view-cosmic",
            BUSY_WINDOW,
        );
    }

    #[tokio::test]
    async fn notes_tab_busy_edit_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = busy_state(dir.path());
        let _ = update(&mut state, Message::SetMode(Mode::Edit), &CTX);
        picture_sized(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-busy-edit-cosmic",
            BUSY_WINDOW,
        );
    }

    #[tokio::test]
    async fn notes_tab_dragged_sidebar_picture() {
        use ncrs_notes::Split;
        use ncrs_ui_kit::splitter::SplitMessage;
        let dir = tempfile::tempdir().unwrap();
        let mut state = busy_state(dir.path());
        let ctx = Ctx {
            window_width: BUSY_WINDOW.width,
            ..CTX
        };
        let grab = ncrs_ui_kit::theme::size::SIDE_PANE;
        for message in [
            SplitMessage::Pressed(Split::Sidebar),
            SplitMessage::Moved(Point::new(grab, 400.0)),
            SplitMessage::Moved(Point::new(grab + 240.0, 400.0)),
        ] {
            let _ = update(&mut state, Message::Split(message), &ctx);
        }
        picture_sized(
            &state,
            Path::new("/home/anna"),
            "tests/snapshots/notes-busy-dragged-cosmic",
            BUSY_WINDOW,
        );
    }

    /// Where the first row of the tree starts, measured from the drawn page.
    const ROWS_TOP: f32 = 75.0;

    /// Sent as from the page at the size of the pictures.
    fn send(state: &mut State, message: Message) {
        let ctx = Ctx {
            window_width: BUSY_WINDOW.width,
            ..CTX
        };
        drop(update(state, message, &ctx));
    }

    fn press(state: &mut State, key: PageKey) {
        send(state, Message::Page(PageMessage::Key(key)));
    }

    fn busy_picture(state: &State, image: &str) {
        picture_sized(state, Path::new("/home/anna"), image, BUSY_WINDOW);
    }

    #[tokio::test]
    async fn notes_menu_on_a_note_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = busy_state(dir.path());
        press(&mut state, PageKey::Menu);
        let cursor = state.cursor().unwrap();
        let at = state
            .stops()
            .iter()
            .position(|stop| stop.key == cursor)
            .unwrap();
        // The place the page measures once it is on the screen.
        let row = Rectangle::new(
            Point::new(0.0, (at as f32).mul_add(size::ROW, ROWS_TOP)),
            Size::new(size::SIDE_PANE, size::ROW),
        );
        send(
            &mut state,
            Message::Page(PageMessage::MenuMeasured(Some(row))),
        );
        busy_picture(&state, "tests/snapshots/notes-menu-cosmic");
    }

    #[tokio::test]
    async fn notes_delete_question_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = busy_state(dir.path());
        send(&mut state, Message::Delete);
        busy_picture(&state, "tests/snapshots/notes-delete-cosmic");
    }

    #[tokio::test]
    async fn notes_folder_choice_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = busy_state(dir.path());
        send(&mut state, Message::MoveTo);
        busy_picture(&state, "tests/snapshots/notes-move-cosmic");
    }

    #[tokio::test]
    async fn notes_search_without_a_hit_beside_a_locked_note_picture() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "Secret.md.enc", "not readable without the key");
        let mut state = busy_state(dir.path());
        send(
            &mut state,
            Message::Page(PageMessage::Typed("submarine".to_owned())),
        );
        assert!(state.hits.is_empty());
        busy_picture(&state, "tests/snapshots/notes-no-hit-cosmic");
    }

    #[test]
    fn notes_folder_that_cannot_be_read_picture() {
        let mut state = State::new("/home/anna/Notes".into());
        state.open = true;
        let refused = "Permission denied (os error 13)";
        send(
            &mut state,
            Message::Loaded(Box::new(Err(refused.to_owned()))),
        );
        busy_picture(&state, "tests/snapshots/notes-unreadable-cosmic");
    }

    #[tokio::test]
    async fn notes_note_with_the_keys_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = busy_state(dir.path());
        for _ in 0..2 {
            press(&mut state, PageKey::NextStop { back: false });
        }
        assert!(state.has_keys(Area::Note));
        busy_picture(&state, "tests/snapshots/notes-note-keys-cosmic");
    }
}
