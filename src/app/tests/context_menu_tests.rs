use crate::app::*;
use crate::context_menu::{MenuEntry, SubEntry, SubmenuKind};
use crate::messages::GitFileView;

const LEFT: PanelSide = PanelSide::Left;
// Rows of the fixed left panel: `..`, a directory, two files.
const PARENT: usize = 0;
const DIRECTORY: usize = 1;
const FILE: usize = 2;

fn open_at(app: &mut App, side: PanelSide, index: usize) {
    drop(app.update(Message::Files(MenuMessage::ContextMenuAt { side, index })));
}

fn loaded(app: &App, side: PanelSide) -> Message {
    Message::Panel(PanelMessage::DirectoryLoaded {
        side,
        request_id: app.panel(side).request_id,
        path: app.panel(side).path.clone(),
        entries: Vec::new(),
        error: None,
        sorted_by: fs::SortKey::default(),
        select: None,
        archive: None,
    })
}

#[test]
fn a_reload_of_the_active_panel_closes_the_menu_and_the_other_ones_does_not() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    assert!(app.context_menu_for_test().is_some());

    let other = loaded(&app, PanelSide::Right);
    drop(app.update(other));
    assert!(
        app.context_menu_for_test().is_some(),
        "the other side loaded"
    );

    let active = loaded(&app, LEFT);
    drop(app.update(active));
    assert!(app.context_menu_for_test().is_none(), "its rows are gone");
}

#[test]
fn right_and_enter_open_the_submenu_more_from_the_keyboard() {
    for key in [Named::ArrowRight, Named::Enter] {
        let mut app = App::with_fixed_panels();
        open_at(&mut app, LEFT, DIRECTORY);
        // The real key path, as a press in the window takes it.
        let keys = |state: &App, named| {
            route_key(
                &state.prompt_key_state(),
                Key::Named(named),
                Modifiers::default(),
            )
        };
        // Permanent delete is last, then the trash, then More.
        for walk in [Named::End, Named::ArrowUp, Named::ArrowUp, key] {
            let pressed = keys(&app, walk).expect("the key reaches the menu");
            drop(app.update(pressed));
        }
        // The pointer rests on the first row; the submenu appearing under it
        // makes that row report a hover.
        drop(app.update(Message::Files(MenuMessage::ContextMenuHover(0))));
        assert_eq!(
            app.context_menu_for_test()
                .and_then(|menu| menu.open_submenu_kind()),
            Some(SubmenuKind::More),
            "{key:?}"
        );

        app.input.lock().pointer = Point::new(5.0, 5.0);
        drop(app.update(Message::Files(MenuMessage::ContextMenuHover(0))));
        assert_eq!(
            app.context_menu_for_test()
                .and_then(|menu| menu.open_submenu_kind()),
            None,
            "a moved pointer still picks its row"
        );
    }
}

#[test]
fn a_change_on_disk_that_keeps_the_file_leaves_the_menu_open() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let mut same_rows = loaded(&app, LEFT);
    if let Message::Panel(PanelMessage::DirectoryLoaded { entries, .. }) = &mut same_rows {
        entries.clone_from(&app.panel(LEFT).entries);
    }
    drop(app.update(same_rows));
    assert!(app.context_menu_for_test().is_some());
}

fn loaded_without(app: &App, gone: usize) -> Message {
    let mut rows = loaded(app, LEFT);
    if let Message::Panel(PanelMessage::DirectoryLoaded { entries, .. }) = &mut rows {
        entries.clone_from(&app.panel(LEFT).entries);
        entries.remove(gone);
    }
    rows
}

#[test]
fn a_reload_of_the_same_folder_without_the_cursor_file_closes_the_menu() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let reload = loaded_without(&app, FILE);
    drop(app.update(reload));
    assert!(app.context_menu_for_test().is_none());
}

#[test]
fn a_reload_that_drops_a_marked_file_closes_the_menu() {
    let mut app = App::with_fixed_panels();
    app.toggle_tag_for_test(DIRECTORY);
    app.toggle_tag_for_test(FILE);
    open_at(&mut app, LEFT, DIRECTORY);
    // The cursor row stays where it is; a marked file below it is gone.
    let reload = loaded_without(&app, FILE);
    drop(app.update(reload));
    assert!(app.context_menu_for_test().is_none());
}

#[test]
fn a_new_file_above_the_cursor_file_leaves_the_menu_open() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let mut shifted = loaded(&app, LEFT);
    if let Message::Panel(PanelMessage::DirectoryLoaded { entries, .. }) = &mut shifted {
        entries.clone_from(&app.panel(LEFT).entries);
        let extra = entries[DIRECTORY].clone();
        entries.insert(DIRECTORY, extra);
    }
    let name_before = app.panel(LEFT).selected_entry().unwrap().name.clone();
    drop(app.update(shifted));
    assert_eq!(app.panel(LEFT).selected_entry().unwrap().name, name_before);
    assert!(app.context_menu_for_test().is_some());
}

#[cfg(target_os = "macos")]
#[test]
fn a_control_click_on_another_row_replaces_the_menu() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let first = enabled_actions(&app);
    app.set_modifiers_for_test(Modifiers::CTRL);
    drop(app.update(Message::Panel(PanelMessage::RowClicked {
        side: LEFT,
        index: DIRECTORY,
        on_tag: false,
    })));
    assert!(app.context_menu_for_test().is_some(), "a new menu");
    let second = enabled_actions(&app);
    assert_ne!(first, second, "the directory's menu, not the file's");
}

#[test]
fn a_stale_reload_leaves_the_menu_open() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let mut stale = loaded(&app, LEFT);
    if let Message::Panel(PanelMessage::DirectoryLoaded { request_id, .. }) = &mut stale {
        *request_id = request_id.wrapping_add(1);
    }
    drop(app.update(stale));
    assert!(app.context_menu_for_test().is_some());
}

fn enabled_actions(app: &App) -> Vec<ContextAction> {
    app.context_menu_for_test()
        .unwrap()
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item {
                action,
                enabled: true,
            } => Some(*action),
            _ => None,
        })
        .collect()
}

/// The enabled commands of the file menu that sit in the submenu `kind`.
fn submenu_actions(app: &App, kind: SubmenuKind) -> Vec<ContextAction> {
    let mut menu = app.context_menu_for_test().unwrap().clone();
    if !menu.select_submenu(kind) || !menu.open_submenu() {
        return Vec::new();
    }
    menu.sub_entries()
        .iter()
        .filter_map(|entry| match entry {
            SubEntry::File {
                action,
                enabled: true,
            } => Some(*action),
            _ => None,
        })
        .collect()
}

fn index_of(app: &App, wanted: ContextAction) -> usize {
    app.context_menu_for_test()
        .unwrap()
        .entries()
        .iter()
        .position(|entry| matches!(entry, MenuEntry::Item { action, .. } if *action == wanted))
        .unwrap()
}

fn route(menu_open: bool, named: Named, modifiers: Modifiers) -> Option<Message> {
    let state = PromptKeyState {
        context_menu: menu_open,
        ..PromptKeyState::default()
    };
    route_key(&state, Key::Named(named), modifiers)
}

#[test]
fn a_right_click_on_an_untagged_row_moves_the_cursor_and_the_pointer_places_the_menu() {
    let mut app = App::with_fixed_panels();
    app.set_pointer_for_test(Point::new(100.0, 120.0));
    app.panels.active = PanelSide::Right;
    open_at(&mut app, LEFT, FILE);

    assert!(app.context_menu_is_open());
    assert_eq!(app.active_panel_side_for_test(), LEFT);
    assert_eq!(app.panel(LEFT).selected, FILE);
    assert_eq!(
        app.context_menu_for_test().unwrap().origin(),
        Point::new(100.0, 120.0)
    );
}

#[test]
fn a_right_click_on_a_tagged_row_keeps_the_tags_and_acts_on_all_of_them() {
    let mut app = App::with_fixed_panels();
    app.toggle_tag_for_test(DIRECTORY);
    app.toggle_tag_for_test(3);
    open_at(&mut app, LEFT, 3);

    assert!(app.left_panel_selection_tagged_for_test(DIRECTORY));
    assert!(app.left_panel_selection_tagged_for_test(3));
    let trash = index_of(&app, ContextAction::Trash);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClick(trash))));

    assert!(!app.context_menu_is_open());
    assert_eq!(app.ops.delete_dialog.as_ref().unwrap().sources.len(), 2);
}

#[test]
fn the_parent_row_offers_only_what_makes_sense() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, PARENT);
    assert_eq!(
        enabled_actions(&app),
        [
            ContextAction::Open,
            ContextAction::OpenTerminal,
            ContextAction::NewFolder,
            ContextAction::CopyPath,
            ContextAction::CopyName,
            ContextAction::CompareFolders,
            ContextAction::AddFavourite
        ]
    );
    assert!(submenu_actions(&app, SubmenuKind::More).contains(&ContextAction::ComputeFolderSizes));
}

#[test]
fn a_right_click_outside_the_tags_drops_them_and_acts_on_the_clicked_row_only() {
    let mut app = App::with_fixed_panels();
    app.toggle_tag_for_test(DIRECTORY);
    app.toggle_tag_for_test(3);
    open_at(&mut app, LEFT, FILE);

    assert!(!app.left_panel_selection_tagged_for_test(DIRECTORY));
    assert!(!app.left_panel_selection_tagged_for_test(3));
    let trash = index_of(&app, ContextAction::Trash);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClick(trash))));
    assert_eq!(app.ops.delete_dialog.as_ref().unwrap().sources.len(), 1);
}

#[test]
fn the_parent_row_outside_the_tags_offers_the_parent_actions_only() {
    let mut app = App::with_fixed_panels();
    app.toggle_tag_for_test(FILE);
    open_at(&mut app, LEFT, PARENT);
    assert!(!enabled_actions(&app).contains(&ContextAction::Copy));
    assert!(!enabled_actions(&app).contains(&ContextAction::Trash));
}

#[test]
fn the_keyboard_keeps_the_tags() {
    let mut app = App::with_fixed_panels();
    app.toggle_tag_for_test(DIRECTORY);
    app.panel_mut(LEFT).selected = FILE;
    drop(app.update(Message::Files(MenuMessage::ContextMenuKey)));
    assert!(app.left_panel_selection_tagged_for_test(DIRECTORY));
}

#[test]
fn a_directory_cannot_be_viewed_or_edited_but_a_file_can() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, DIRECTORY);
    let on_directory = enabled_actions(&app);
    assert!(!on_directory.contains(&ContextAction::View));
    assert!(!on_directory.contains(&ContextAction::Edit));
    assert!(on_directory.contains(&ContextAction::Copy));

    open_at(&mut app, LEFT, FILE);
    let on_file = enabled_actions(&app);
    assert!(on_file.contains(&ContextAction::View));
    assert!(on_file.contains(&ContextAction::Edit));
}

#[test]
fn an_empty_panel_still_offers_a_new_folder() {
    let mut app = App::with_fixed_panels();
    app.panel_mut(LEFT).entries.clear();
    open_at(&mut app, LEFT, 0);
    assert_eq!(
        enabled_actions(&app),
        [
            ContextAction::OpenTerminal,
            ContextAction::NewFolder,
            ContextAction::CompareFolders,
            ContextAction::AddFavourite
        ]
    );
}

#[test]
fn enter_runs_the_highlighted_entry_after_closing_the_menu() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let copy_path = index_of(&app, ContextAction::CopyPath);
    drop(app.update(Message::Files(MenuMessage::ContextMenuHover(copy_path))));
    assert_eq!(
        app.context_menu_selected_action(),
        Some(ContextAction::CopyPath)
    );
    drop(app.update(Message::Files(MenuMessage::ContextMenuActivate)));

    assert!(!app.context_menu_is_open());
    assert_eq!(app.notice.as_deref(), Some("Path copied"));
}

#[test]
fn an_entry_runs_the_same_message_as_its_key() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    let new_folder = index_of(&app, ContextAction::NewFolder);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClick(new_folder))));
    assert!(
        app.ops.prompt.is_some(),
        "F7 opens the create-directory prompt"
    );
}

#[test]
fn arrows_skip_what_cannot_be_chosen() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, PARENT);
    // Open, then the terminal, then the new folder: View, Edit, Copy
    // and Move are greyed out and the separator is not an entry.
    drop(app.update(Message::Files(MenuMessage::ContextMenuMove(1))));
    assert_eq!(
        app.context_menu_selected_action(),
        Some(ContextAction::OpenTerminal)
    );
    drop(app.update(Message::Files(MenuMessage::ContextMenuMove(1))));
    assert_eq!(
        app.context_menu_selected_action(),
        Some(ContextAction::NewFolder)
    );
    drop(app.update(Message::Files(MenuMessage::ContextMenuLast)));
    assert_eq!(
        app.context_menu_for_test().unwrap().selected_submenu(),
        Some(SubmenuKind::More),
        "the last entry is the submenu More, after the favourites"
    );
    drop(app.update(Message::Files(MenuMessage::ContextMenuFirst)));
    assert_eq!(
        app.context_menu_selected_action(),
        Some(ContextAction::Open)
    );
}

#[test]
fn the_keys_of_the_open_menu() {
    assert_eq!(
        route(true, Named::Escape, Modifiers::default()),
        Some(Message::Files(MenuMessage::ContextMenuClose))
    );
    assert_eq!(
        route(true, Named::Enter, Modifiers::default()),
        Some(Message::Files(MenuMessage::ContextMenuActivate))
    );
    assert_eq!(
        route(true, Named::ArrowDown, Modifiers::default()),
        Some(Message::Files(MenuMessage::ContextMenuMove(1)))
    );
    assert_eq!(
        route(true, Named::ArrowUp, Modifiers::default()),
        Some(Message::Files(MenuMessage::ContextMenuMove(-1)))
    );
    assert_eq!(
        route(true, Named::Home, Modifiers::default()),
        Some(Message::Files(MenuMessage::ContextMenuFirst))
    );
    assert_eq!(
        route(true, Named::End, Modifiers::default()),
        Some(Message::Files(MenuMessage::ContextMenuLast))
    );
    assert_eq!(route(true, Named::F5, Modifiers::default()), None);
    assert!(repeats(&Message::Files(MenuMessage::ContextMenuMove(1))));
    assert!(!repeats(&Message::Files(MenuMessage::ContextMenuActivate)));
}

#[test]
fn shift_f10_opens_the_menu_and_does_not_quit() {
    assert_eq!(
        route(false, Named::F10, Modifiers::SHIFT),
        Some(Message::Files(MenuMessage::ContextMenuKey))
    );
    assert_eq!(
        route(false, Named::F10, Modifiers::default()),
        Some(Message::Quit)
    );
}

#[test]
fn escape_closes_and_the_cursor_stays() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClose)));
    assert!(!app.context_menu_is_open());
    assert_eq!(app.panel(LEFT).selected, FILE);
}

#[test]
fn the_keyboard_opens_the_menu_at_the_cursor_row_of_the_active_panel() {
    let mut app = App::with_fixed_panels();
    app.panels.active = PanelSide::Right;
    app.panel_mut(PanelSide::Right).selected = 2;
    drop(app.update(Message::Files(MenuMessage::ContextMenuKey)));

    let menu = app.context_menu_for_test().unwrap();
    let panel_left = ncrs_files::panes::panel_left(
        &app.panels.split,
        PanelSide::Right,
        app.window_size.width,
        app.files_left_saved(),
    );
    let anchor = layout::cursor_row_anchor(panel_left, 2, layout::ROW_HEIGHT, 0.0);
    assert_eq!(menu.origin(), anchor);
    assert_eq!(app.active_panel_side_for_test(), PanelSide::Right);
    assert_eq!(app.panel(PanelSide::Right).selected, 2);
}

#[test]
fn the_keyboard_does_nothing_under_an_overlay_or_a_menu_that_is_already_up() {
    let mut prompt = App::with_prompt_open();
    drop(prompt.update(Message::Files(MenuMessage::ContextMenuKey)));
    assert!(!prompt.context_menu_is_open());

    let mut delete = App::with_fixed_panels();
    delete.open_delete_dialog_for_test(1, false);
    drop(delete.update(Message::Files(MenuMessage::ContextMenuKey)));
    assert!(!delete.context_menu_is_open());
    drop(delete.update(Message::Files(MenuMessage::ContextMenuAt {
        side: LEFT,
        index: FILE,
    })));
    assert!(!delete.context_menu_is_open());

    let mut open = App::with_fixed_panels();
    open_at(&mut open, LEFT, FILE);
    let before = open.context_menu_for_test().cloned();
    drop(open.update(Message::Files(MenuMessage::ContextMenuKey)));
    assert_eq!(open.context_menu_for_test().cloned(), before);
}

#[test]
fn a_right_click_on_another_row_reopens_the_menu_there() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, DIRECTORY);
    app.set_pointer_for_test(Point::new(300.0, 200.0));
    open_at(&mut app, PanelSide::Right, 1);

    assert!(app.context_menu_is_open());
    assert_eq!(app.active_panel_side_for_test(), PanelSide::Right);
    assert_eq!(app.panel(PanelSide::Right).selected, 1);
    assert_eq!(
        app.context_menu_for_test().unwrap().origin(),
        Point::new(300.0, 200.0)
    );
}

#[test]
fn a_left_click_on_a_row_only_closes_the_menu() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, DIRECTORY);
    drop(app.update(Message::Panel(PanelMessage::RowClicked {
        side: LEFT,
        index: FILE,
        on_tag: false,
    })));
    assert!(!app.context_menu_is_open());
    assert_eq!(app.panel(LEFT).selected, DIRECTORY);
}

#[test]
fn control_click_is_a_right_click_on_a_mac_only() {
    assert_eq!(
        ncrs_files::ctx::is_context_click(Modifiers::CTRL),
        cfg!(target_os = "macos")
    );
    assert!(!ncrs_files::ctx::is_context_click(Modifiers::default()));
    assert!(!ncrs_files::ctx::is_context_click(Modifiers::SHIFT));

    let mut app = App::with_fixed_panels();
    app.set_modifiers_for_test(Modifiers::CTRL);
    drop(app.update(Message::Panel(PanelMessage::RowClicked {
        side: LEFT,
        index: FILE,
        on_tag: false,
    })));
    assert_eq!(app.context_menu_is_open(), cfg!(target_os = "macos"));
    assert_eq!(app.panel(LEFT).selected, FILE);
}

#[test]
fn the_panels_do_not_scroll_under_the_menu() {
    let wheel = Message::Panel(PanelMessage::PanelScrolled {
        side: LEFT,
        delta: iced::mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
    });
    let mut app = App::with_fixed_panels();
    app.set_visible_rows_for_test(2);
    drop(app.update(wheel.clone()));
    assert_eq!(app.panel(LEFT).scroll_offset, 1, "the wheel scrolls");

    let mut covered = App::with_fixed_panels();
    covered.set_visible_rows_for_test(2);
    open_at(&mut covered, LEFT, 0);
    drop(covered.update(wheel));
    assert_eq!(covered.panel(LEFT).scroll_offset, 0);
}

#[tokio::test]
async fn the_menu_is_an_overlay() {
    let mut app = App::with_fixed_panels();
    assert!(!app.overlay_is_open());
    open_at(&mut app, LEFT, FILE);
    assert!(app.overlay_is_open());
    assert!(app.prompt_key_state().context_menu);
    app.settle_checks_for_test(Message::Files(MenuMessage::VolumeMenu(LEFT)))
        .await;
    assert!(!app.volume_menu_is_open());
}

#[test]
fn a_folder_row_offers_its_folder_as_a_favourite_and_then_to_remove_it() {
    let mut app = App::with_fixed_panels();
    let folder = app.panel(LEFT).entries[DIRECTORY].path.clone();
    open_at(&mut app, LEFT, DIRECTORY);
    assert!(enabled_actions(&app).contains(&ContextAction::AddFavourite));
    assert!(!enabled_actions(&app).contains(&ContextAction::RemoveFavourite));

    let add = index_of(&app, ContextAction::AddFavourite);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClick(add))));
    assert!(app.panels.favourites.contains(&folder));

    open_at(&mut app, LEFT, DIRECTORY);
    assert!(enabled_actions(&app).contains(&ContextAction::RemoveFavourite));
    assert!(!enabled_actions(&app).contains(&ContextAction::AddFavourite));
    let remove = index_of(&app, ContextAction::RemoveFavourite);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClick(remove))));
    assert!(!app.panels.favourites.contains(&folder));
}

#[test]
fn the_favourites_key_and_the_menu_entry_act_on_the_same_folder_row() {
    let mut by_menu = App::with_fixed_panels();
    let folder = by_menu.panel(LEFT).entries[DIRECTORY].path.clone();
    open_at(&mut by_menu, LEFT, DIRECTORY);
    let add = index_of(&by_menu, ContextAction::AddFavourite);
    drop(by_menu.update(Message::Files(MenuMessage::ContextMenuClick(add))));

    let mut by_key = App::with_fixed_panels();
    open_at(&mut by_key, LEFT, DIRECTORY);
    drop(by_key.update(Message::Files(MenuMessage::ContextMenuClose)));
    drop(by_key.update(Message::AddFavourite));

    assert_eq!(by_menu.panels.favourites, [folder]);
    assert_eq!(by_key.panels.favourites, by_menu.panels.favourites);
}

#[test]
fn a_file_row_offers_the_folder_it_lies_in_as_a_favourite() {
    let mut app = App::with_fixed_panels();
    let folder = app.panel(LEFT).path.clone();
    open_at(&mut app, LEFT, FILE);
    let add = index_of(&app, ContextAction::AddFavourite);
    drop(app.update(Message::Files(MenuMessage::ContextMenuClick(add))));
    assert!(app.panels.favourites.contains(&folder));
}

#[test]
fn in_an_archive_edit_is_greyed_out_and_favourites_are_left_out() {
    let mut app = App::with_fixed_panels();
    app.panel_mut(LEFT).archive = Some(PathBuf::from("/x/fotos.zip"));
    open_at(&mut app, LEFT, FILE);
    let enabled = enabled_actions(&app);
    assert!(enabled.contains(&ContextAction::View));
    assert!(!enabled.contains(&ContextAction::Edit));
    assert!(!enabled.contains(&ContextAction::Move));
    let entries = app.context_menu_for_test().unwrap().entries();
    assert!(!entries.iter().any(|entry| matches!(
        entry,
        MenuEntry::Item {
            action: ContextAction::AddFavourite | ContextAction::RemoveFavourite,
            ..
        }
    )));
}

#[test]
fn in_an_archive_the_f4_slot_is_dimmed_and_the_palette_drops_the_command() {
    let mut app = App::with_fixed_panels();
    let plain = app.function_key_dimmed();
    assert!(plain.iter().all(|dimmed| !dimmed));
    assert_eq!(
        app.commands_the_panel_refuses(),
        vec![
            ncrs_config::keymap::KeyAction::UndoRename,
            ncrs_config::keymap::KeyAction::GitView,
            ncrs_config::keymap::KeyAction::GitFileHistory,
            ncrs_config::keymap::KeyAction::GitFileBlame,
        ],
        "no batch is remembered and the folder is no repository: the undo and Git are refused"
    );

    app.panel_mut(LEFT).archive = Some(PathBuf::from("/x/fotos.zip"));
    let dimmed = app.function_key_dimmed();
    assert_eq!(dimmed.get(3), Some(&true), "F4 is slot 4");
    assert_eq!(dimmed.get(2), Some(&false), "F3 still works");
    assert!(app
        .commands_the_panel_refuses()
        .contains(&ncrs_config::keymap::KeyAction::Edit));
}

#[test]
fn extract_here_is_in_the_menu_of_an_archive_file_only_and_packing_is_not_for_archive_panels() {
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    assert!(!enabled_actions(&app).contains(&ContextAction::ExtractHere));
    assert!(enabled_actions(&app).contains(&ContextAction::Pack));

    app.panel_mut(LEFT).entries[FILE].name = "pack.zip".into();
    open_at(&mut app, LEFT, FILE);
    assert!(enabled_actions(&app).contains(&ContextAction::ExtractHere));

    app.panel_mut(LEFT).archive = Some(PathBuf::from("/x/fotos.zip"));
    open_at(&mut app, LEFT, FILE);
    assert!(!enabled_actions(&app).contains(&ContextAction::ExtractHere));
    assert!(!enabled_actions(&app).contains(&ContextAction::Pack));
}

#[test]
fn history_and_blame_are_in_the_menu_of_a_file_in_a_repository_only() {
    let git_entries = |app: &App| -> Vec<ContextAction> {
        submenu_actions(app, SubmenuKind::Git)
            .into_iter()
            .filter(|action| matches!(action, ContextAction::GitHistory | ContextAction::GitBlame))
            .collect()
    };
    let mut app = App::with_fixed_panels();
    open_at(&mut app, LEFT, FILE);
    assert!(git_entries(&app).is_empty(), "no repository");

    let repository = tempfile::tempdir().unwrap();
    std::fs::create_dir(repository.path().join(".git")).unwrap();
    app.panel_mut(LEFT).path = repository.path().to_path_buf();
    open_at(&mut app, LEFT, DIRECTORY);
    assert!(git_entries(&app).is_empty(), "a folder has no blame");
    open_at(&mut app, LEFT, FILE);
    assert_eq!(
        git_entries(&app),
        [ContextAction::GitHistory, ContextAction::GitBlame]
    );
}

#[test]
fn the_history_of_the_file_under_the_cursor_opens_in_the_git_tab() {
    let repository = tempfile::tempdir().unwrap();
    std::fs::create_dir(repository.path().join(".git")).unwrap();
    let mut app = App::with_fixed_panels();
    app.panel_mut(LEFT).path = repository.path().to_path_buf();
    app.panel_mut(LEFT).selected = PARENT;
    drop(app.update(Message::OpenGitFile(GitFileView::History)));
    assert!(app.shown_git_tab().is_none(), "no file under the cursor");

    app.panel_mut(LEFT).selected = FILE;
    let name = app.panel(LEFT).entries[FILE]
        .name
        .to_string_lossy()
        .into_owned();
    drop(app.update(Message::OpenGitFile(GitFileView::History)));
    let id = app.shown_git_tab().unwrap();
    let history = app.git_tabs.get(id).unwrap().history.as_ref().unwrap();
    assert_eq!(history.path, name);
}
