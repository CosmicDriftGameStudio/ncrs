// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.

use super::action::{GIT_ENTRIES, MORE_ENTRIES};
use super::menu::next_usable_index;
use super::*;
use iced::{Point, Size};
use ncrs_i18n::Msg;
use ncrs_ui_kit::layout::{MENU_SUB_WIDTH, MENU_WIDTH, MENU_WIDTH_WITH_NOTES};

const WINDOW: Size = Size::new(1200.0, 760.0);

/// The menu of an ordinary row: the bundle entry is left out and the mail entries are greyed out.
fn menu_with(disabled: &[ContextAction]) -> ContextMenu {
    ContextMenu::new(Point::new(10.0, 10.0), WINDOW, |action| {
        !matches!(
            action,
            ContextAction::ShowPackageContents
                | ContextAction::MailForFile
                | ContextAction::SendByMail
        ) && !disabled.contains(&action)
    })
}

fn selected_action(menu: &ContextMenu) -> ContextAction {
    menu.selected_action().unwrap()
}

#[test]
fn the_menu_has_the_seven_blocks_with_separators() {
    let menu = menu_with(&[]);
    let separators = menu
        .entries()
        .iter()
        .filter(|entry| **entry == MenuEntry::Separator)
        .count();
    assert_eq!(separators, 6);
    assert_eq!(menu.entries().len(), 18 + 6);
    assert_eq!(selected_action(&menu), ContextAction::Open);
}

#[test]
fn extract_here_is_only_in_the_menu_of_an_archive_and_packing_follows_it() {
    let actions = |menu: &ContextMenu| {
        menu.entries()
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { action, .. } => Some(*action),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let on_a_plain_file = actions(&menu_with(&[ContextAction::ExtractHere]));
    assert!(!on_a_plain_file.contains(&ContextAction::ExtractHere));
    assert!(on_a_plain_file.contains(&ContextAction::Pack));

    let on_an_archive = actions(&menu_with(&[]));
    let extract = on_an_archive
        .iter()
        .position(|action| *action == ContextAction::ExtractHere)
        .unwrap();
    assert_eq!(on_an_archive[extract + 1], ContextAction::Pack);
    assert_eq!(on_an_archive[extract - 1], ContextAction::SendByMail);
}

#[test]
fn the_favourites_entry_fits_the_folder() {
    let actions_of = |is_favourite: Option<bool>| {
        ContextMenu::with_favourite(Point::new(10.0, 10.0), WINDOW, |_| true, None, is_favourite)
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { action, .. } => Some(*action),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let adds = actions_of(Some(false));
    assert!(adds.contains(&ContextAction::AddFavourite));
    assert!(!adds.contains(&ContextAction::RemoveFavourite));
    let removes = actions_of(Some(true));
    assert!(removes.contains(&ContextAction::RemoveFavourite));
    assert!(!removes.contains(&ContextAction::AddFavourite));
    let neither = actions_of(None);
    assert!(!neither.contains(&ContextAction::AddFavourite));
    assert!(!neither.contains(&ContextAction::RemoveFavourite));
}

#[test]
fn navigation_skips_separators_and_greyed_out_entries() {
    let mut menu = menu_with(&[ContextAction::View, ContextAction::Edit]);
    menu.move_by(1);
    assert_eq!(selected_action(&menu), ContextAction::OpenTerminal);
    menu.move_by(1);
    assert_eq!(selected_action(&menu), ContextAction::Copy);
    menu.move_by(-1);
    assert_eq!(selected_action(&menu), ContextAction::OpenTerminal);
    menu.move_by(-1);
    assert_eq!(selected_action(&menu), ContextAction::Open);
    menu.move_by(-1);
    assert_eq!(
        selected_action(&menu),
        ContextAction::DeletePermanently,
        "up from the top goes round to the last entry"
    );
    menu.move_by(1);
    assert_eq!(
        selected_action(&menu),
        ContextAction::Open,
        "down from the bottom goes round to the first entry"
    );
    menu.select_last();
    assert_eq!(selected_action(&menu), ContextAction::DeletePermanently);
    menu.move_by(-1);
    assert_eq!(selected_action(&menu), ContextAction::Trash);
    menu.move_by(-1);
    assert_eq!(menu.selected_submenu(), Some(SubmenuKind::More));
    menu.move_by(-1);
    assert_eq!(menu.selected_submenu(), Some(SubmenuKind::Git));
    menu.move_by(-1);
    assert_eq!(selected_action(&menu), ContextAction::CompareFolders);
    menu.move_by(-1);
    assert_eq!(selected_action(&menu), ContextAction::CopyName);
    menu.select_first();
    assert_eq!(selected_action(&menu), ContextAction::Open);
}

#[test]
fn going_round_in_the_menu_skips_greyed_out_entries_at_both_ends() {
    let mut menu = menu_with(&[ContextAction::Open, ContextAction::DeletePermanently]);
    let first = selected_action(&menu);
    assert_ne!(first, ContextAction::Open);
    menu.move_by(-1);
    assert_eq!(selected_action(&menu), ContextAction::Trash);
    menu.move_by(1);
    assert_eq!(selected_action(&menu), first);
}

#[test]
fn going_round_in_the_submenu_skips_greyed_out_entries_at_both_ends() {
    let mut menu = hermes_menu(&[HermesAction::FileOnce, HermesAction::Inspect]);
    menu.select_submenu(SubmenuKind::Hermes);
    menu.open_submenu();
    menu.select_first();
    let first = menu.selected_hermes_action();
    assert_eq!(first, Some(HermesAction::WatchSource));
    menu.move_by(-1);
    assert_eq!(menu.selected_hermes_action(), Some(HermesAction::Exclude));
    menu.move_by(1);
    assert_eq!(menu.selected_hermes_action(), first);
}

#[test]
fn going_round_skips_greyed_out_entries_at_both_ends() {
    let usable = [false, true, false, true, false];
    assert_eq!(next_usable_index(&usable, 3, 1), 1, "past the end");
    assert_eq!(next_usable_index(&usable, 1, -1), 3, "before the start");
    assert_eq!(next_usable_index(&usable, 1, 1), 3);
    assert_eq!(next_usable_index(&[true], 0, 1), 0, "alone");
    assert_eq!(next_usable_index(&[false, false], 1, -1), 1, "none usable");
    assert_eq!(next_usable_index(&[], 0, 1), 0, "empty");
}

#[test]
fn only_usable_entries_can_be_highlighted() {
    let mut menu = menu_with(&[ContextAction::View]);
    menu.select(1);
    assert_eq!(selected_action(&menu), ContextAction::Open);
    let copy = menu
        .entries()
        .iter()
        .position(|entry| {
            matches!(
                entry,
                MenuEntry::Item {
                    action: ContextAction::Copy,
                    ..
                }
            )
        })
        .unwrap();
    menu.select(copy);
    assert_eq!(selected_action(&menu), ContextAction::Copy);
    let separator = menu
        .entries()
        .iter()
        .position(|entry| *entry == MenuEntry::Separator)
        .unwrap();
    menu.select(separator);
    assert_eq!(selected_action(&menu), ContextAction::Copy);
}

#[test]
fn the_first_usable_entry_is_highlighted_when_open_is_unusable() {
    let menu = menu_with(&[ContextAction::Open, ContextAction::View]);
    assert_eq!(selected_action(&menu), ContextAction::Edit);
}

#[test]
fn the_menu_folds_back_into_the_window() {
    let corner = ContextMenu::new(
        Point::new(WINDOW.width - 5.0, WINDOW.height - 5.0),
        WINDOW,
        |action| action != ContextAction::ShowPackageContents,
    );
    let size = ContextMenu::size_of(corner.entries());
    assert_eq!(
        corner.origin(),
        Point::new(
            WINDOW.width - 5.0 - size.width,
            WINDOW.height - 5.0 - size.height
        )
    );
    let inside = ContextMenu::new(Point::new(40.0, 50.0), WINDOW, |_| true);
    assert_eq!(inside.origin(), Point::new(40.0, 50.0));
    let tiny = ContextMenu::new(Point::new(40.0, 50.0), Size::new(100.0, 100.0), |_| true);
    assert_eq!(tiny.origin(), Point::ORIGIN);
}

fn hermes_menu(disabled: &'static [HermesAction]) -> ContextMenu {
    let enabled = move |action: HermesAction| !disabled.contains(&action);
    ContextMenu::with_hermes(
        Point::new(10.0, 10.0),
        WINDOW,
        |_| true,
        Some(HermesMenu {
            excluded: false,
            is_source: false,
            is_target: false,
            is_enabled: &enabled,
            unavailable: &|_| None,
        }),
    )
}

/// The entries of the submenu on a folder with these roles.
fn hermes_entries_of(is_source: bool, is_target: bool) -> Vec<HermesAction> {
    let mut menu = ContextMenu::with_hermes(
        Point::new(10.0, 10.0),
        WINDOW,
        |_| true,
        Some(HermesMenu {
            excluded: false,
            is_source,
            is_target,
            is_enabled: &|_| true,
            unavailable: &|_| None,
        }),
    );
    assert!(menu.select_submenu(SubmenuKind::Hermes));
    assert!(menu.open_submenu());
    menu.sub_entries()
        .iter()
        .filter_map(|entry| match entry {
            SubEntry::Item { action, .. } => Some(*action),
            SubEntry::Separator | SubEntry::File { .. } => None,
        })
        .collect()
}

#[test]
fn a_plain_folder_can_be_filed_watched_and_made_a_target() {
    assert_eq!(
        hermes_entries_of(false, false),
        [
            HermesAction::FileOnce,
            HermesAction::WatchSource,
            HermesAction::AddTarget,
            HermesAction::ProcessAgain,
            HermesAction::Exclude,
            HermesAction::Inspect,
        ]
    );
}

#[test]
fn a_source_and_a_target_offer_to_be_changed_instead() {
    let source = hermes_entries_of(true, false);
    assert!(source.contains(&HermesAction::ChangeSource));
    assert!(!source.contains(&HermesAction::WatchSource));
    assert!(source.contains(&HermesAction::AddTarget));
    let target = hermes_entries_of(false, true);
    assert!(target.contains(&HermesAction::ChangeTarget));
    assert!(!target.contains(&HermesAction::AddTarget));
    assert!(target.contains(&HermesAction::WatchSource));
    let both = hermes_entries_of(true, true);
    assert!(both.contains(&HermesAction::ChangeSource));
    assert!(both.contains(&HermesAction::ChangeTarget));
}

#[test]
fn the_hermes_entry_sits_before_the_trash_and_only_there_with_the_column() {
    let menu = hermes_menu(&[]);
    let hermes = menu
        .entries()
        .iter()
        .position(|entry| *entry == MenuEntry::Submenu(SubmenuKind::Hermes))
        .unwrap();
    assert_eq!(
        menu.entries()[hermes + 1],
        MenuEntry::Submenu(SubmenuKind::More)
    );
    assert_eq!(menu.entries()[hermes + 2], MenuEntry::Separator);
    assert!(matches!(
        menu.entries()[hermes + 3],
        MenuEntry::Item {
            action: ContextAction::Trash,
            ..
        }
    ));
    assert!(!menu_with(&[])
        .entries()
        .contains(&MenuEntry::Submenu(SubmenuKind::Hermes)));
}

fn submenu_kinds(menu: &ContextMenu) -> Vec<SubmenuKind> {
    menu.entries()
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Submenu(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

#[test]
fn git_and_more_hold_the_rare_commands_and_are_left_out_where_nothing_is_left() {
    let point = Point::new(10.0, 10.0);
    let everything = ContextMenu::with_hermes(point, WINDOW, |_| true, None);
    assert_eq!(
        submenu_kinds(&everything),
        [SubmenuKind::Git, SubmenuKind::More]
    );
    let outside_git =
        ContextMenu::with_hermes(point, WINDOW, |action| !GIT_ENTRIES.contains(&action), None);
    assert_eq!(submenu_kinds(&outside_git), [SubmenuKind::More]);
    let locked = ContextMenu::with_hermes(
        point,
        WINDOW,
        |action| !GIT_ENTRIES.contains(&action) && !MORE_ENTRIES.contains(&action),
        None,
    );
    assert!(
        submenu_kinds(&locked).is_empty(),
        "left out, not greyed out"
    );
    assert_eq!(locked.width(), MENU_WIDTH);
    assert_eq!(everything.width(), MENU_WIDTH_WITH_NOTES);
}

#[test]
fn no_command_is_lost_and_the_name_stays_in_the_menu() {
    let mut menu = ContextMenu::with_hermes(Point::new(10.0, 10.0), WINDOW, |_| true, None);
    let mut found = actions_of(&menu);
    for kind in [SubmenuKind::Git, SubmenuKind::More] {
        assert!(menu.select_submenu(kind));
        assert!(menu.open_submenu());
        found.extend(menu.sub_entries().iter().filter_map(|entry| match entry {
            SubEntry::File { action, .. } => Some(*action),
            _ => None,
        }));
        assert!(menu.close_submenu());
    }
    for action in [
        ContextAction::CopyName,
        ContextAction::Permissions,
        ContextAction::NoteOnFile,
        ContextAction::ComputeFolderSizes,
        ContextAction::GitView,
        ContextAction::GitHistory,
        ContextAction::GitBlame,
    ] {
        assert!(found.contains(&action), "{action:?} is gone");
    }
    let main = actions_of(&menu);
    assert!(main.contains(&ContextAction::CopyName));
    assert!(!main.contains(&ContextAction::Permissions));
}

#[test]
fn a_submenu_entry_runs_through_the_choice_and_hovering_swaps_the_open_submenu() {
    let mut menu = ContextMenu::with_hermes(Point::new(10.0, 10.0), WINDOW, |_| true, None);
    assert!(menu.select_submenu(SubmenuKind::More));
    assert!(menu.open_submenu());
    assert_eq!(
        menu.selected_sub_choice(),
        Some(SubChoice::File(ContextAction::Permissions))
    );
    let git = menu
        .entries()
        .iter()
        .position(|entry| *entry == MenuEntry::Submenu(SubmenuKind::Git))
        .unwrap();
    menu.hover(git);
    assert_eq!(menu.open_submenu_kind(), Some(SubmenuKind::Git));
    assert_eq!(
        menu.selected_sub_choice(),
        Some(SubChoice::File(ContextAction::GitView))
    );
}

#[test]
fn right_opens_the_submenu_on_the_hermes_entry_and_left_closes_it() {
    let mut menu = hermes_menu(&[]);
    assert!(!menu.open_submenu(), "the highlight is on Open");
    menu.select_submenu(SubmenuKind::Hermes);
    assert_eq!(menu.selected_submenu(), Some(SubmenuKind::Hermes));
    assert!(menu.open_submenu());
    assert_eq!(menu.selected_hermes_action(), Some(HermesAction::FileOnce));
    assert!(menu.close_submenu());
    assert!(!menu.submenu_is_open());
    assert!(!menu.close_submenu());
}

#[test]
fn the_submenu_skips_separators_and_greyed_entries() {
    let mut menu = hermes_menu(&[HermesAction::WatchSource, HermesAction::ProcessAgain]);
    menu.select_submenu(SubmenuKind::Hermes);
    menu.open_submenu();
    menu.move_by(1);
    assert_eq!(menu.selected_hermes_action(), Some(HermesAction::AddTarget));
    menu.move_by(1);
    assert_eq!(menu.selected_hermes_action(), Some(HermesAction::Exclude));
    menu.select_last();
    assert_eq!(menu.selected_hermes_action(), Some(HermesAction::Inspect));
    menu.move_by(1);
    assert_eq!(
        menu.selected_hermes_action(),
        Some(HermesAction::FileOnce),
        "down from the last entry goes round to the first"
    );
    menu.move_by(-1);
    assert_eq!(
        menu.selected_hermes_action(),
        Some(HermesAction::Inspect),
        "up from the first entry goes round to the last"
    );
    menu.select_first();
    assert_eq!(menu.selected_hermes_action(), Some(HermesAction::FileOnce));
    assert_eq!(
        menu.selected_submenu(),
        Some(SubmenuKind::Hermes),
        "the parent keeps its highlight"
    );
}

#[test]
fn hovering_the_entry_of_the_open_submenu_again_keeps_its_choice() {
    let mut menu = ContextMenu::with_hermes(Point::new(10.0, 10.0), WINDOW, |_| true, None);
    assert!(menu.select_submenu(SubmenuKind::More));
    let more = menu.selected();
    assert!(menu.open_submenu());
    menu.move_by(1);
    let chosen = menu.selected_sub_choice();
    assert_ne!(chosen, Some(SubChoice::File(ContextAction::Permissions)));
    menu.hover(more);
    assert_eq!(menu.open_submenu_kind(), Some(SubmenuKind::More));
    assert_eq!(menu.selected_sub_choice(), chosen);
}

#[test]
fn hovering_another_entry_closes_the_submenu() {
    let mut menu = hermes_menu(&[]);
    menu.select_submenu(SubmenuKind::Hermes);
    let hermes = menu.selected();
    menu.hover(hermes);
    assert!(menu.submenu_is_open());
    menu.hover(0);
    assert!(!menu.submenu_is_open());
}

#[test]
fn the_submenu_folds_to_the_left_where_there_is_no_room() {
    let mut menu = hermes_menu(&[]);
    menu.select_submenu(SubmenuKind::Hermes);
    menu.open_submenu();
    let origin = menu.submenu_origin().unwrap();
    assert_eq!(origin.x, menu.origin().x + menu.width());

    let mut right = ContextMenu::with_hermes(
        Point::new(WINDOW.width, 10.0),
        WINDOW,
        |_| true,
        Some(HermesMenu {
            excluded: true,
            is_source: false,
            is_target: false,
            is_enabled: &|_| true,
            unavailable: &|_| None,
        }),
    );
    right.select_submenu(SubmenuKind::Hermes);
    right.open_submenu();
    assert_eq!(
        right.submenu_origin().unwrap().x,
        right.origin().x - MENU_SUB_WIDTH
    );
    assert!(right.sub_entries().iter().any(|entry| matches!(
        entry,
        SubEntry::Item {
            action: HermesAction::Include,
            ..
        }
    )));
}

fn actions_of(menu: &ContextMenu) -> Vec<ContextAction> {
    menu.entries()
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item { action, .. } => Some(*action),
            MenuEntry::Separator | MenuEntry::Submenu(_) => None,
        })
        .collect()
}

#[test]
fn permissions_sit_in_the_more_submenu_not_in_the_menu() {
    let actions = actions_of(&menu_with(&[]));
    let rename = actions
        .iter()
        .position(|action| *action == ContextAction::Rename)
        .unwrap();
    assert_eq!(actions[rename + 1], ContextAction::NewFolder);
}

#[test]
fn hit_lists_and_search_results_do_not_offer_permissions() {
    let point = Point::new(10.0, 10.0);
    let hits = ContextMenu::for_hit_list(point, WINDOW, |_| true, None);
    let results = ContextMenu::for_search_results(point, WINDOW, |_| true);
    assert!(!actions_of(&hits).contains(&ContextAction::Permissions));
    assert!(!actions_of(&results).contains(&ContextAction::Permissions));
}

#[test]
fn archives_and_servers_do_not_run_permissions() {
    assert!(!ContextAction::Permissions.allowed_in_archive());
    assert!(!ContextAction::Permissions.allowed_on_server());
    assert_eq!(ContextAction::Permissions.label(), Msg::ActionPermissions);
}

#[test]
fn show_package_contents_follows_open_only_where_it_applies() {
    let entries_where = |applies: bool| {
        ContextMenu::new(Point::new(10.0, 10.0), WINDOW, |action| {
            action != ContextAction::ShowPackageContents || applies
        })
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item { action, .. } => Some(*action),
            _ => None,
        })
        .take(2)
        .collect::<Vec<_>>()
    };
    assert_eq!(
        entries_where(true),
        [ContextAction::Open, ContextAction::ShowPackageContents]
    );
    assert_eq!(
        entries_where(false),
        [ContextAction::Open, ContextAction::View]
    );
}

#[test]
fn the_mail_entry_is_left_out_for_a_file_that_came_from_no_mail() {
    let state_where = |from_mail: bool| {
        ContextMenu::new(Point::new(10.0, 10.0), WINDOW, |action| {
            action != ContextAction::MailForFile || from_mail
        })
        .entries()
        .iter()
        .find_map(|entry| match entry {
            MenuEntry::Item {
                action: ContextAction::MailForFile,
                enabled,
            } => Some(*enabled),
            _ => None,
        })
    };
    assert_eq!(state_where(true), Some(true));
    assert_eq!(state_where(false), None);
    assert!(!ContextAction::MailForFile.allowed_on_server());
    assert!(!ContextAction::MailForFile.allowed_in_archive());
}
